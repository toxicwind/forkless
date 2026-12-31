//! Tern Surface Protocol (TSP) wire codec — Layer 1 of the control-plane
//! seed (see `C:\dev\control-plane\TERN-FORKLESS-DECISION.md`).
//!
//! Every message is one APC string, `ESC _ tsp;<verb>[;k=v]*;<body> ESC \`.
//! A body over the negotiated `apc` limit is cut by [`chunks`] exactly as
//! Tern's own `tsp_chunks` cuts it, and each piece is sent with `c=<id>`
//! (and `m=1` on all but the last). Bodies are compact JSON, except blobs,
//! whose body is standard base64.
//!
//! This slice is deliberately the wire only: framing/chunking, the `hello`
//! query and reply, the `blobs` query/reply, blob ids, and the credit
//! defaults (`CREDITS = 2` unacked frames). The session daemon, node tree,
//! and event routing grow on top of these primitives in later slices.
//!
//! Wire semantics are cloned from the vendored `tern-sdk`
//! (`vendor/tern-sdk/rust/src/wire.rs`, MIT, Stencil Labs) and pinned byte
//! for byte by `tests/wire_parity.rs` against tern-sdk fixtures. Outside a
//! TSP terminal the same program prints plain text (graceful degradation).

use std::fmt;

use base64::Engine as _;
use serde::{de::DeserializeOwned, ser::SerializeMap, Deserialize, Serialize, Serializer};
use serde_json::{Map, Value};
use sha2::{Digest as _, Sha256};

/// The protocol version this crate speaks.
pub const VERSION: u32 = 1;
/// The largest body sent in one message unless the `hello` reply says
/// otherwise.
pub const APC_LIMIT: usize = 65_536;
/// How many frames may be unacknowledged unless the `hello` reply says
/// otherwise.
pub const CREDITS: u32 = 2;
/// The largest blob Tern takes, in decoded bytes.
pub const MAX_BLOB: usize = 16 << 20;

/// Errors the wire codec can raise.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// A blob larger than [`MAX_BLOB`] decoded bytes.
    BlobTooLarge {
        /// The decoded size that was rejected.
        size: usize,
    },
    /// JSON serialization of a message body failed.
    Serialize(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BlobTooLarge { size } => {
                write!(f, "blob of {size} bytes exceeds MAX_BLOB ({MAX_BLOB})")
            }
            Self::Serialize(msg) => write!(f, "tsp body serialization failed: {msg}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<serde_json::Error> for Error {
    fn from(err: serde_json::Error) -> Self {
        Self::Serialize(err.to_string())
    }
}

/// A `q` query (program → terminal).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Query {
    /// `{"q":"hello","v":[1],"app"?,"ver"?,"features"?}`.
    Hello {
        /// The program's name.
        app: Option<String>,
        /// The program's version.
        ver: Option<String>,
        /// Program features (`edit`, `undo`, `send`).
        features: Vec<String>,
    },
    /// `{"q":"blobs","ids":[…]}`: which blobs the terminal still holds.
    Blobs {
        /// Blob ids (lowercase SHA-256 hex).
        ids: Vec<String>,
    },
}

impl Serialize for Query {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Hello { app, ver, features } => {
                let mut m = s.serialize_map(None)?;
                m.serialize_entry("q", "hello")?;
                m.serialize_entry("v", &[VERSION])?;
                if let Some(app) = app {
                    m.serialize_entry("app", app)?;
                }
                if let Some(ver) = ver {
                    m.serialize_entry("ver", ver)?;
                }
                if !features.is_empty() {
                    m.serialize_entry("features", features)?;
                }
                m.end()
            }
            Self::Blobs { ids } => {
                let mut m = s.serialize_map(Some(2))?;
                m.serialize_entry("q", "blobs")?;
                m.serialize_entry("ids", ids)?;
                m.end()
            }
        }
    }
}

/// A blob: raw bytes plus an optional mime type. The id is the lowercase
/// SHA-256 hex of the data (see [`blob_id`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Blob {
    /// The decoded bytes.
    pub data: Vec<u8>,
    /// The mime type, sent as the `mime` parameter when present.
    pub mime: Option<String>,
}

impl Blob {
    /// A blob over `data`; errors when it exceeds [`MAX_BLOB`].
    pub fn new(data: Vec<u8>, mime: Option<String>) -> Result<Self, Error> {
        if data.len() > MAX_BLOB {
            return Err(Error::BlobTooLarge { size: data.len() });
        }
        Ok(Self { data, mime })
    }

    /// The blob's id: lowercase SHA-256 hex of its bytes.
    pub fn id(&self) -> String {
        blob_id(&self.data)
    }
}

/// The lowercase SHA-256 hex id of `data`.
pub fn blob_id(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// A program → terminal message (`q`/`o`/`f`/`b`/`s`/`x` verbs).
///
/// This slice carries the two verbs the hello/credit handshake needs
/// (`q` queries and `b` blobs); `o`/`f`/`s`/`x` (open/frame/sheet/close)
/// join when the session slice lands. Bodies are compact JSON for `q`,
/// standard base64 for `b`.
#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    /// `q`.
    Query(Query),
    /// `b`.
    Blob(Blob),
}

impl Message {
    /// The one-letter verb.
    pub const fn verb(&self) -> &'static str {
        match self {
            Self::Query(_) => "q",
            Self::Blob(_) => "b",
        }
    }

    /// The parameters: a blob's `mime` when it has one, else none.
    pub fn params(&self) -> Vec<(&'static str, &str)> {
        match self {
            Self::Blob(b) => b.mime.iter().map(|mime| ("mime", mime.as_str())).collect(),
            Self::Query(_) => Vec::new(),
        }
    }

    /// The body: compact JSON, or base64 for a blob.
    ///
    /// # Errors
    /// When serialization fails (it does not for these types).
    pub fn body(&self) -> Result<String, Error> {
        Ok(match self {
            Self::Query(m) => serde_json::to_string(m)?,
            Self::Blob(b) => base64::engine::general_purpose::STANDARD.encode(&b.data),
        })
    }
}

/// A byte of a parameter key.
const fn key_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

/// A byte of a parameter value: printable ASCII other than `;`.
const fn value_byte(b: u8) -> bool {
    b >= 0x21 && b <= 0x7e && b != b';'
}

/// Whether `rest`, placed after a message's parameters, would be read as one
/// more parameter: a `key=value` segment with a `;` after it.
fn leads_with_parameter(rest: &[u8]) -> bool {
    let key = rest.iter().take_while(|&&b| key_byte(b)).count();
    if key == 0 || rest.get(key) != Some(&b'=') {
        return false;
    }
    rest[key + 1..].iter().find(|&&b| !value_byte(b)) == Some(&b';')
}

/// Where the chunk of `body` starting at `start` ends.
fn chunk_end(body: &[u8], start: usize, limit: usize) -> usize {
    let target = start.saturating_add(limit.max(1));
    if target >= body.len() {
        return body.len();
    }
    let safe = |at: usize| body[at] & 0xc0 != 0x80 && !leads_with_parameter(&body[at..]);
    (start + 1..=target)
        .rev()
        .find(|&at| safe(at))
        .or_else(|| (target + 1..body.len()).find(|&at| safe(at)))
        .unwrap_or(body.len())
}

/// Splits a body into chunk bodies exactly as Tern's `tsp_chunks` does.
///
/// Each piece is at most `limit` bytes, cut where a cut is safe: on a UTF-8
/// boundary, and never where the next piece would lead with a
/// parameter-shaped segment. A body within `limit` is one chunk; an empty
/// body has none.
pub fn chunks(body: &[u8], limit: usize) -> impl Iterator<Item = &[u8]> {
    let mut start = 0;
    std::iter::from_fn(move || {
        (start < body.len()).then(|| {
            let end = chunk_end(body, start, limit);
            let piece = &body[start..end];
            start = end;
            piece
        })
    })
}

/// Appends one APC string `ESC _ tsp;<verb>;<params…>;<body> ESC \`.
fn push_apc(out: &mut Vec<u8>, verb: &str, params: &[(&str, &str)], body: &[u8]) {
    out.extend_from_slice(b"\x1b_tsp;");
    out.extend_from_slice(verb.as_bytes());
    out.push(b';');
    for (k, v) in params {
        out.extend_from_slice(k.as_bytes());
        out.push(b'=');
        out.extend_from_slice(v.as_bytes());
        out.push(b';');
    }
    out.extend_from_slice(body);
    out.extend_from_slice(b"\x1b\\");
}

/// Encodes one message of `verb` with `params` and an already serialized
/// `body`, chunked under `limit` with chunk id `chunk` when it is longer.
///
/// ```
/// let out = forkless_surface::encode("q", &[], br#"{"q":"hello","v":[1]}"#, 65536, "1");
/// assert_eq!(out, b"\x1b_tsp;q;{\"q\":\"hello\",\"v\":[1]}\x1b\\");
/// ```
pub fn encode(
    verb: &str,
    params: &[(&str, &str)],
    body: &[u8],
    limit: usize,
    chunk: &str,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 16);
    if body.len() <= limit {
        push_apc(&mut out, verb, params, body);
        return out;
    }
    let pieces: Vec<&[u8]> = chunks(body, limit).collect();
    let last = pieces.len() - 1;
    for (i, piece) in pieces.into_iter().enumerate() {
        let mut ps: Vec<(&str, &str)> = if i == 0 { params.to_vec() } else { Vec::new() };
        ps.push(("c", chunk));
        if i < last {
            ps.push(("m", "1"));
        }
        push_apc(&mut out, verb, &ps, piece);
    }
    out
}

/// Encodes messages under the session's `apc` limit, numbering chunk
/// sequences with a base-36 counter.
#[derive(Clone, Debug)]
pub struct Encoder {
    limit: usize,
    next_chunk: u64,
}

impl Default for Encoder {
    fn default() -> Self {
        Self::new(APC_LIMIT)
    }
}

impl Encoder {
    /// An encoder chunking bodies over `limit` bytes.
    pub const fn new(limit: usize) -> Self {
        Self {
            limit,
            next_chunk: 1,
        }
    }

    /// The limit in use.
    pub const fn limit(&self) -> usize {
        self.limit
    }

    /// Changes the limit (the `hello` reply's `apc`).
    pub const fn set_limit(&mut self, limit: usize) {
        self.limit = limit;
    }

    /// The bytes of `message`, chunked when its body is over the limit.
    ///
    /// # Errors
    /// When the body can't be serialized.
    pub fn encode(&mut self, message: &Message) -> Result<Vec<u8>, Error> {
        let body = message.body()?;
        let chunk = if body.len() > self.limit {
            let id = base36(self.next_chunk);
            self.next_chunk += 1;
            id
        } else {
            String::new()
        };
        Ok(encode(
            message.verb(),
            &message.params(),
            body.as_bytes(),
            self.limit,
            &chunk,
        ))
    }
}

/// `n` in lowercase base 36.
fn base36(mut n: u64) -> String {
    const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut out = Vec::new();
    loop {
        out.push(DIGITS[(n % 36) as usize]);
        n /= 36;
        if n == 0 {
            break;
        }
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

/// A cell size in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    /// Width.
    #[serde(default)]
    pub w: f64,
    /// Height.
    #[serde(default)]
    pub h: f64,
}

/// The `hello` reply: what the terminal draws and supports.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hello {
    /// The version picked (`1`).
    #[serde(default)]
    pub v: u32,
    /// The terminal (`tern`).
    #[serde(default)]
    pub term: String,
    /// The terminal's version.
    #[serde(default)]
    pub ver: String,
    /// Every kind it draws.
    #[serde(default)]
    pub kinds: Vec<String>,
    /// Terminal features.
    #[serde(default)]
    pub features: Vec<String>,
    /// The largest body per message.
    #[serde(default = "default_apc")]
    pub apc: usize,
    /// Frames that may be unacknowledged.
    #[serde(default = "default_credits")]
    pub credits: u32,
    /// The pane's width in columns.
    #[serde(default)]
    pub cols: u32,
    /// The cell size.
    #[serde(default)]
    pub cell: Option<Cell>,
    /// Whether the terminal shows its dark appearance.
    #[serde(default)]
    pub dark: bool,
    /// Whether Reduce Motion is on.
    #[serde(default)]
    pub reduce_motion: bool,
    /// Whether the user's system reads a 12-hour clock (`3:05 PM`); false
    /// (24-hour) on terminals that don't say.
    #[serde(default)]
    pub hour12: bool,
    /// The reply as received.
    #[serde(skip)]
    pub raw: Map<String, Value>,
}

/// The default of `apc`.
const fn default_apc() -> usize {
    APC_LIMIT
}

/// The default of `credits`.
const fn default_credits() -> u32 {
    CREDITS
}

/// The `blobs` reply: which of the asked blobs the terminal holds.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct BlobsReply {
    /// The ids held, in the order asked.
    #[serde(default)]
    pub have: Vec<String>,
    /// The reply as received.
    #[serde(skip)]
    pub raw: Map<String, Value>,
}

/// An `r` message: the reply to a query.
#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    /// `hello`.
    Hello(Hello),
    /// `blobs`.
    Blobs(BlobsReply),
    /// Any other reply, kept raw.
    Unknown(Map<String, Value>),
}

/// Types decoded from a raw object that keep it.
trait Raw: DeserializeOwned {
    /// Stores the raw object.
    fn set_raw(&mut self, raw: Map<String, Value>);
}

impl Raw for Hello {
    fn set_raw(&mut self, raw: Map<String, Value>) {
        self.raw = raw;
    }
}

impl Raw for BlobsReply {
    fn set_raw(&mut self, raw: Map<String, Value>) {
        self.raw = raw;
    }
}

/// Decodes `map` as `T`, or `None` when its fields don't fit.
fn typed<T: Raw>(map: Map<String, Value>) -> Result<T, Map<String, Value>> {
    let value = Value::Object(map);
    let decoded = T::deserialize(&value);
    let Value::Object(map) = value else {
        unreachable!("built as an object")
    };
    match decoded {
        Ok(mut t) => {
            t.set_raw(map);
            Ok(t)
        }
        Err(_) => Err(map),
    }
}

impl Reply {
    /// Decodes a reply body; fields that don't fit keep it raw.
    pub fn decode(map: Map<String, Value>) -> Self {
        match map.get("r").and_then(Value::as_str) {
            Some("hello") => typed(map).map_or_else(Self::Unknown, Self::Hello),
            Some("blobs") => typed(map).map_or_else(Self::Unknown, Self::Blobs),
            _ => Self::Unknown(map),
        }
    }

    /// The reply as received.
    pub const fn raw(&self) -> &Map<String, Value> {
        match self {
            Self::Hello(r) => &r.raw,
            Self::Blobs(r) => &r.raw,
            Self::Unknown(r) => r,
        }
    }
}

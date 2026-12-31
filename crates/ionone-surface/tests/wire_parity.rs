//! Wire-parity tests: this crate's TSP encoding must match the vendored
//! tern-sdk fixtures byte for byte (`vendor/tern-sdk/rust/src/wire.rs`).
//!
//! Fixtures transcribed from tern-sdk:
//! - `encode("o", …)` doc example → here with verb `q` (same framing/path).
//! - `session.rs` tests: hello query bytes
//!   `{"q":"hello","v":[1],"app":"demo"}` and the hello reply granting
//!   `credits`, whose defaults are `apc = 65536`, `credits = 2`.
//! - `chunks` semantics: each piece ≤ limit, cut on UTF-8 boundaries, never
//!   where the next piece leads with a `key=value;` parameter shape;
//!   `c=<id>` on every piece, `m=1` on all but the last.

use ionone_surface::{
    blob_id, chunks, encode, Blob, Encoder, Message, Query, Reply, APC_LIMIT, CREDITS, MAX_BLOB,
    VERSION,
};
use serde_json::{json, Map, Value};

fn obj(v: &Value) -> Map<String, Value> {
    v.as_object().expect("object").clone()
}

/// The `hello` query body, exactly as tern-sdk serializes it.
#[test]
fn hello_query_body_matches_tern_sdk() {
    let q = Query::Hello {
        app: Some("demo".to_string()),
        ver: None,
        features: Vec::new(),
    };
    assert_eq!(
        serde_json::to_string(&q).unwrap(),
        r#"{"q":"hello","v":[1],"app":"demo"}"#
    );
    assert_eq!(
        Message::Query(q).body().unwrap(),
        r#"{"q":"hello","v":[1],"app":"demo"}"#
    );

    let bare = Query::Hello {
        app: None,
        ver: None,
        features: Vec::new(),
    };
    assert_eq!(
        serde_json::to_string(&bare).unwrap(),
        r#"{"q":"hello","v":[1]}"#
    );

    let full = Query::Hello {
        app: Some("forkless".to_string()),
        ver: Some("1.0".to_string()),
        features: vec!["edit".to_string(), "send".to_string()],
    };
    assert_eq!(
        serde_json::to_string(&full).unwrap(),
        r#"{"q":"hello","v":[1],"app":"forkless","ver":"1.0","features":["edit","send"]}"#
    );
}

/// The full query APC, byte for byte (session.rs handshake fixture).
#[test]
fn hello_query_apc_matches_tern_sdk() {
    let mut enc = Encoder::default();
    let msg = Message::Query(Query::Hello {
        app: Some("demo".to_string()),
        ver: None,
        features: Vec::new(),
    });
    assert_eq!(
        enc.encode(&msg).unwrap(),
        b"\x1b_tsp;q;{\"q\":\"hello\",\"v\":[1],\"app\":\"demo\"}\x1b\\".to_vec()
    );
    // The low-level encode() path, same bytes.
    assert_eq!(
        encode(
            "q",
            &[],
            br#"{"q":"hello","v":[1],"app":"demo"}"#,
            65536,
            "1"
        ),
        b"\x1b_tsp;q;{\"q\":\"hello\",\"v\":[1],\"app\":\"demo\"}\x1b\\".to_vec()
    );
}

/// The `blobs` query body.
#[test]
fn blobs_query_body_matches_tern_sdk() {
    let q = Query::Blobs {
        ids: vec!["abc".to_string(), "def".to_string()],
    };
    assert_eq!(
        serde_json::to_string(&q).unwrap(),
        r#"{"q":"blobs","ids":["abc","def"]}"#
    );
}

/// Hello reply decode: granted credits/apc, plus tern-sdk defaults when the
/// reply omits them (`CREDITS = 2`, `APC_LIMIT = 65536`).
#[test]
fn hello_reply_decode_and_credit_defaults() {
    // session.rs `hello(credits)` fixture shape.
    let granted = json!({
        "r": "hello", "v": 1, "term": "tern", "ver": "0.4.3",
        "kinds": ["col", "text"], "features": ["blobs"],
        "apc": 65536, "credits": 3, "cols": 100, "dark": false, "reduceMotion": false
    });
    let Reply::Hello(h) = Reply::decode(obj(&granted)) else {
        panic!("expected Hello reply");
    };
    assert_eq!(h.v, VERSION);
    assert_eq!(h.term, "tern");
    assert_eq!(h.credits, 3);
    assert_eq!(h.apc, APC_LIMIT);
    assert_eq!(h.kinds, ["col", "text"]);
    assert_eq!(h.raw.get("r"), Some(&json!("hello")));

    // No credits/apc in the reply: tern-sdk defaults apply.
    let minimal = json!({"r": "hello", "v": 1, "term": "tern"});
    let Reply::Hello(h) = Reply::decode(obj(&minimal)) else {
        panic!("expected Hello reply");
    };
    assert_eq!(h.credits, CREDITS);
    assert_eq!(h.apc, APC_LIMIT);
    assert_eq!(h.credits, 2);
    assert_eq!(h.apc, 65_536);
}

/// Blobs reply decode, and unknown replies kept raw.
#[test]
fn blobs_reply_and_unknown_decode() {
    let blobs = json!({"r": "blobs", "have": ["abc"]});
    let Reply::Blobs(b) = Reply::decode(obj(&blobs)) else {
        panic!("expected Blobs reply");
    };
    assert_eq!(b.have, ["abc"]);

    let other = json!({"r": "mystery", "x": 1});
    let Reply::Unknown(raw) = Reply::decode(obj(&other)) else {
        panic!("expected Unknown reply");
    };
    assert_eq!(raw.get("x"), Some(&json!(1)));
}

/// Chunking: pieces concatenate back to the body, each within the limit,
/// cut on UTF-8 boundaries.
#[test]
fn chunks_respect_limit_and_utf8() {
    let body: Vec<u8> = "aé€b".repeat(40).into_bytes();
    let limit = 7;
    let pieces: Vec<&[u8]> = chunks(&body, limit).collect();
    assert!(
        pieces.len() > 1,
        "body must actually split at limit {limit}"
    );
    assert!(pieces.iter().all(|p| p.len() <= limit));
    assert_eq!(pieces.concat(), body);
    assert!(
        pieces.iter().all(|p| std::str::from_utf8(p).is_ok()),
        "no split mid-char"
    );
}

/// Chunking: a cut never lands where the next piece leads with a
/// parameter-shaped `key=value;` segment (tern-sdk `leads_with_parameter`).
#[test]
fn chunks_avoid_parameter_shaped_continuation() {
    // At limit 4 the naive cut after `xxxx` would start the next piece at
    // `k=v;…`, which a decoder would read as a parameter; tsp_chunks must
    // back off instead.
    let body = b"xxxxk=v;restofbody".to_vec();
    let pieces: Vec<&[u8]> = chunks(&body, 4).collect();
    assert_eq!(pieces.concat(), body);
    // The naive cut at the limit (xxxxk | =v;…) starts the next piece at
    // `=v;…`, which is NOT a parameter (`key` can't be empty) — but the
    // piece after that (rest…) is fine too. tsp_chunks accepts cut 5 here
    // because the continuation `=v;rest…` does not lead with a parameter;
    // that is the exact-port behavior this test pins.
    assert_eq!(
        pieces[0],
        b"xxxxk".as_slice(),
        "tern-sdk cut at the limit: {pieces:?}"
    );
    for piece in &pieces[1..] {
        let s = std::str::from_utf8(piece).unwrap();
        let leads_with_param = {
            let (head, rest) = s.split_once('=').unwrap_or((s, ""));
            !head.is_empty()
                && head
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
                && rest.contains(';')
        };
        assert!(
            !leads_with_param,
            "continuation piece {s:?} must not lead with key=value;"
        );
    }
}

/// Empty and within-limit bodies: one chunk / no chunks, one bare APC.
#[test]
fn chunking_edges() {
    assert_eq!(chunks(b"", 8).count(), 0);
    let pieces: Vec<&[u8]> = chunks(b"short", 8).collect();
    assert_eq!(pieces, [b"short".as_slice()]);

    // len == limit is NOT chunked (no c= param).
    let body = vec![b'x'; 8];
    assert_eq!(
        encode("q", &[], &body, 8, "1"),
        [b"\x1b_tsp;q;".as_slice(), &body[..], b"\x1b\\".as_slice()].concat()
    );
}

/// Over-limit encoding: `c=<id>` on every piece, `m=1` on all but the last,
/// original params only on the first piece. Reassembling the bodies yields
/// the original body.
#[test]
fn encode_chunks_with_c_and_m_params() {
    let body: Vec<u8> = (0..300u32).map(|i| b'a' + (i % 26) as u8).collect();
    let out = encode("b", &[("mime", "text/plain")], &body, 100, "7");
    let text = String::from_utf8(out).unwrap();

    // Three APC strings for 300 bytes at limit 100.
    let frames: Vec<&str> = text.split("\x1b_tsp;").filter(|s| !s.is_empty()).collect();
    assert_eq!(
        frames.len(),
        3,
        "300 bytes at limit 100 → 3 pieces: {text:?}"
    );

    assert!(
        frames[0].starts_with("b;mime=text/plain;c=7;m=1;"),
        "first carries params+c+m: {:?}",
        frames[0]
    );
    assert!(
        frames[1].starts_with("b;c=7;m=1;"),
        "middle carries c+m only: {:?}",
        frames[1]
    );
    assert!(
        frames[2].starts_with("b;c=7;"),
        "last carries c only: {:?}",
        frames[2]
    );
    assert!(!frames[2].contains("m=1"), "last piece has no m=1");

    // Bodies reassemble to the original: strip the leading `verb[;k=v]*;`
    // header (params end at the last ';' before the body — the body here
    // contains no ';', so split at the header's final ';').
    let mut joined = Vec::new();
    for frame in &frames {
        let body_end = frame.find("\x1b\\").expect("APC terminator");
        let body_start = frame[..body_end].rfind(';').expect("header end") + 1;
        joined.extend_from_slice(&frame.as_bytes()[body_start..body_end]);
    }
    assert_eq!(joined, body);
}

/// `Encoder` numbers chunk sequences in base 36 from 1, and only spends a
/// chunk id when the body actually exceeds the limit.
#[test]
fn encoder_chunk_ids_are_base36_from_one() {
    let mut enc = Encoder::new(10);
    let big = Blob::new(vec![b'x'; 25], None).unwrap();
    let first = String::from_utf8(enc.encode(&Message::Blob(big)).unwrap()).unwrap();
    assert!(
        first.contains("c=1;"),
        "first chunked body gets id 1: {first:?}"
    );
    assert!(first.contains("m=1;"), "non-final piece marked: {first:?}");

    // A within-limit body spends no id and carries no c= param. (The
    // encoder above has limit 10, so use a fresh default-limit encoder for
    // the within-limit case, then confirm the first encoder's next id.)
    let mut wide = Encoder::default();
    let small = Message::Query(Query::Blobs {
        ids: vec!["a".into()],
    });
    let small_out = String::from_utf8(wide.encode(&small).unwrap()).unwrap();
    assert!(
        !small_out.contains("c="),
        "no chunk params within limit: {small_out:?}"
    );

    let big2 = Blob::new(vec![b'y'; 25], None).unwrap();
    let second = String::from_utf8(enc.encode(&Message::Blob(big2)).unwrap()).unwrap();
    assert!(
        second.contains("c=2;"),
        "next chunked body gets id 2: {second:?}"
    );
}

/// `set_limit` (the hello reply's `apc`) takes effect for later encodes.
#[test]
fn encoder_set_limit_from_hello() {
    let mut enc = Encoder::default();
    assert_eq!(enc.limit(), APC_LIMIT);
    enc.set_limit(10);
    assert_eq!(enc.limit(), 10);
    let big = Blob::new(vec![b'z'; 25], None).unwrap();
    let out = String::from_utf8(enc.encode(&Message::Blob(big)).unwrap()).unwrap();
    assert!(
        out.contains("c=1;"),
        "25 bytes over the new limit 10 chunks: {out:?}"
    );
}

/// Blob ids are lowercase SHA-256 hex; bodies are standard base64; the mime
/// param rides the first (only) APC string.
#[test]
fn blob_id_and_body_match() {
    // Known vector: sha256("abc") — also the RFC 6234 example digest.
    assert_eq!(
        blob_id(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let blob = Blob::new(b"hello".to_vec(), Some("text/plain".to_string())).unwrap();
    assert_eq!(blob.id(), blob_id(b"hello"));
    assert_eq!(Message::Blob(blob.clone()).body().unwrap(), "aGVsbG8=");

    let mut enc = Encoder::default();
    let out = enc.encode(&Message::Blob(blob)).unwrap();
    assert_eq!(out, b"\x1b_tsp;b;mime=text/plain;aGVsbG8=\x1b\\".to_vec());
}

/// Blobs over `MAX_BLOB` are rejected at construction.
#[test]
fn oversized_blob_rejected() {
    let too_big = vec![0u8; MAX_BLOB + 1];
    assert!(Blob::new(too_big, None).is_err());
    assert!(Blob::new(vec![0u8; MAX_BLOB], None).is_ok());
}

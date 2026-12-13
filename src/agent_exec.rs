//! Agent Exec Contract (AEC): structured argv carrier + provenance
//! attestation for agent-swarm execution (2026-12-13 mutation; design in
//! `docs/agent-exec-contract-20261213.md`).
//!
//! Why this exists (Nov/Dec 2026 corpus): a shell *string* is an interface
//! whose form silently redefines the task — token position becomes
//! semantics and every consumer re-derives argv from prose at exec time
//! (Mahendrakar, Zenodo 24613039: equivalent schema != equivalent task;
//! Wang, Zenodo 24132130: values delivered to a call are literal, never
//! re-resolved). AEC removes the lexer from the agent path entirely: the
//! caller hands over a JSON argv array and the kernel receives exactly
//! those bytes. GNU owns the string path it bypasses: `execute_cmd.c:6119`
//! shell_execve hands argv verbatim — AEC makes verbatim
//! unrepresentable-to-violate by never parsing.
//!
//! Attestation: every AEC exec (and, under `FORKLESS_ATTEST`, every shell
//! external spawn through `fd::spawn_whitelisted`) appends a hash-chained
//! `exec-attest` event to the governor ledger file named by
//! `FORKLESS_GOV_LEDGER` — the same append-only JSON-lines surface the
//! governor writes (`governor.rs` ledger_append), reached here without
//! importing governor internals (concurrent-lane ownership). sha256 runs
//! over length-prefixed argv fields, so position is part of the claim:
//! `curl URL -o f` and `curl -o f URL` attest differently, and a SysAudit
//! probe (arXiv:2612.12648 condition -> observable) can compare the
//! delivered-argv hash against the intended-argv hash byte for byte.
//! Presence in a transcript is not evidence of execution; the chain is.

use std::io::Read;
use std::path::Path;
use std::process::Command;

use sha2::{Digest, Sha256};

/// Ledger env shared with the governor (same file, same line format).
pub const LEDGER_ENV: &str = "FORKLESS_GOV_LEDGER";
/// Enables shell-path attestation at the fd spawn funnel.
pub const ATTEST_ENV: &str = "FORKLESS_ATTEST";
/// Chain seed handed down by the caller (one chain per swarm episode).
pub const CHAIN_ENV: &str = "FORKLESS_ATTEST_CHAIN";
const AEC_SEED: &str = "forkless-aec-v1";
const SHELL_SEED: &str = "forkless-shell-v1";

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// sha256 over length-prefixed fields (u64le length + raw bytes per
/// field). Length-prefixing makes field boundaries part of the claim, so
/// `["ab","c"]` and `["a","bc"]` cannot collide.
pub fn argv_sha256<'a>(parts: impl Iterator<Item = &'a [u8]>) -> String {
    let mut h = Sha256::new();
    for p in parts {
        h.update((p.len() as u64).to_le_bytes());
        h.update(p);
    }
    hex(&h.finalize())
}

fn chain_seed() -> String {
    std::env::var(CHAIN_ENV).unwrap_or_else(|_| AEC_SEED.to_string())
}

/// One chain step: sha256(seed_bytes ++ raw_argv_hash_bytes). Returns hex.
fn chain_step(seed: &str, argv_hash_hex: &str) -> String {
    let raw: Vec<u8> = (0..argv_hash_hex.len())
        .step_by(2)
        .filter_map(|i| u8::from_str_radix(argv_hash_hex.get(i..i + 2)?, 16).ok())
        .collect();
    let mut h = Sha256::new();
    h.update(seed.as_bytes());
    h.update(&raw);
    hex(&h.finalize())
}

fn ledger_append(line: &str) {
    if let Ok(path) = std::env::var(LEDGER_ENV) {
        if !path.is_empty() {
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
            {
                let _ = writeln!(f, "{line}");
            }
        }
    }
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

// --- Minimal JSON extraction for the fixed AEC request shape ------------
// The request schema is ours and closed: {"argv":[str...],"env":{str:str},
// "cwd":str,"capture":bool}. No serde in the tree; a 4-function extractor
// with full JSON string unescaping is smaller than a dependency edge and
// cannot drift from the writer (result JSON is built by json_escape).

fn skip_ws(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && matches!(b[i], b' ' | b'\t' | b'\n' | b'\r') {
        i += 1;
    }
    i
}

/// Parse one JSON string starting at b[i] == b'"'. Returns the unescaped
/// value and the index just past the closing quote.
fn parse_json_string(b: &[u8], mut i: usize) -> Option<(String, usize)> {
    if b.get(i) != Some(&b'"') {
        return None;
    }
    i += 1;
    let mut out = String::new();
    while i < b.len() {
        match b[i] {
            b'"' => return Some((out, i + 1)),
            b'\\' => {
                i += 1;
                match *b.get(i)? {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000c}'),
                    b'u' => {
                        let h1 = std::str::from_utf8(b.get(i + 1..i + 5)?).ok()?;
                        let mut cp = u32::from_str_radix(h1, 16).ok()?;
                        i += 4;
                        // Surrogate pair: high + "\uXXXX" low.
                        if (0xD800..0xDC00).contains(&cp)
                            && b.get(i + 1) == Some(&b'\\')
                            && b.get(i + 2) == Some(&b'u')
                        {
                            if let Some(h2) = b.get(i + 3..i + 7) {
                                if let Ok(h2s) = std::str::from_utf8(h2) {
                                    if let Ok(lo) = u32::from_str_radix(h2s, 16) {
                                        if (0xDC00..0xE000).contains(&lo) {
                                            cp = 0x10000 + ((cp - 0xD800) << 10) + (lo - 0xDC00);
                                            i += 6;
                                        }
                                    }
                                }
                            }
                        }
                        out.push(char::from_u32(cp).unwrap_or('\u{fffd}'));
                    }
                    _ => return None,
                }
                i += 1;
            }
            _ => {
                // Consume one UTF-8 char worth of bytes.
                let s = std::str::from_utf8(&b[i..]).ok()?;
                let c = s.chars().next()?;
                out.push(c);
                i += c.len_utf8();
            }
        }
    }
    None
}

fn find_key(b: &[u8], key: &str) -> Option<usize> {
    let needle = format!("\"{key}\"");
    let pos = b
        .windows(needle.len())
        .position(|w| w == needle.as_bytes())?;
    Some(skip_ws(b, pos + needle.len()))
}

fn extract_argv(input: &str) -> Option<Vec<String>> {
    let b = input.as_bytes();
    let mut i = find_key(b, "argv")?;
    if b.get(i) != Some(&b':') {
        return None;
    }
    i = skip_ws(b, i + 1);
    if b.get(i) != Some(&b'[') {
        return None;
    }
    i += 1;
    let mut out = Vec::new();
    loop {
        i = skip_ws(b, i);
        match b.get(i) {
            Some(b']') => return Some(out),
            Some(b'"') => {
                let (s, n) = parse_json_string(b, i)?;
                out.push(s);
                i = skip_ws(b, n);
                if b.get(i) == Some(&b',') {
                    i += 1;
                }
            }
            _ => return None,
        }
    }
}

fn extract_env(input: &str) -> Vec<(String, String)> {
    let b = input.as_bytes();
    let Some(mut i) = find_key(b, "env") else {
        return Vec::new();
    };
    if b.get(i) != Some(&b':') {
        return Vec::new();
    }
    i = skip_ws(b, i + 1);
    if b.get(i) != Some(&b'{') {
        return Vec::new();
    }
    i += 1;
    let mut out = Vec::new();
    loop {
        i = skip_ws(b, i);
        match b.get(i) {
            Some(b'}') => return out,
            Some(b'"') => {
                let Some((k, n)) = parse_json_string(b, i) else {
                    return out;
                };
                i = skip_ws(b, n);
                if b.get(i) != Some(&b':') {
                    return out;
                }
                i = skip_ws(b, i + 1);
                let Some((v, n)) = parse_json_string(b, i) else {
                    return out;
                };
                out.push((k, v));
                i = skip_ws(b, n);
                if b.get(i) == Some(&b',') {
                    i += 1;
                }
            }
            _ => return out,
        }
    }
}

fn extract_string(input: &str, key: &str) -> Option<String> {
    let b = input.as_bytes();
    let mut i = find_key(b, key)?;
    if b.get(i) != Some(&b':') {
        return None;
    }
    i = skip_ws(b, i + 1);
    parse_json_string(b, i).map(|(s, _)| s)
}

fn extract_bool(input: &str, key: &str) -> bool {
    let b = input.as_bytes();
    let Some(mut i) = find_key(b, key) else {
        return false;
    };
    if b.get(i) != Some(&b':') {
        return false;
    }
    i = skip_ws(b, i + 1);
    b[i..].starts_with(b"true")
}

struct AecRequest {
    argv: Vec<String>,
    env: Vec<(String, String)>,
    cwd: Option<String>,
    capture: bool,
}

fn parse_request(input: &str) -> Option<AecRequest> {
    let argv = extract_argv(input)?;
    if argv.is_empty() {
        return None;
    }
    Some(AecRequest {
        argv,
        env: extract_env(input),
        cwd: extract_string(input, "cwd"),
        capture: extract_bool(input, "capture"),
    })
}

fn attest_event(via: &str, argc: usize, hash: &str, chain: &str) {
    ledger_append(&format!(
        "{{\"event\":\"exec-attest\",\"via\":\"{via}\",\"argc\":{argc},\"argv_sha256\":\"{hash}\",\"chain\":\"{chain}\"}}"
    ));
}

/// Shell-path attestation hook for the fd spawn funnel
/// (`fd::spawn_whitelisted`, unix + windows). No-op unless
/// `FORKLESS_ATTEST` is set; never fails the spawn (attestation is
/// observability — the spawn's own error surface stays untouched).
pub fn attest_spawn(program: &Path, args: &[String]) {
    if std::env::var_os(ATTEST_ENV).is_none() {
        return;
    }
    let prog = program.to_string_lossy();
    let hash =
        argv_sha256(std::iter::once(prog.as_bytes()).chain(args.iter().map(|a| a.as_bytes())));
    let chain = chain_step(SHELL_SEED, &hash);
    attest_event("shell", args.len() + 1, &hash, &chain);
}

fn exit_code_of(status: &std::process::ExitStatus) -> i32 {
    if let Some(c) = status.code() {
        return c;
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(sig) = status.signal() {
            return 128 + sig;
        }
    }
    1
}

/// AEC multicall face: `forkless-exec <request.json|->`.
/// Exit code: child exit code; 2 = usage/parse; 127 = spawn failure.
pub fn execute_inner(rest: &[String]) -> i32 {
    let input = match rest.first().map(String::as_str) {
        Some("-") => {
            let mut s = String::new();
            if std::io::stdin().read_to_string(&mut s).is_err() {
                eprintln!("forkless-exec: failed to read request from stdin");
                return 2;
            }
            s
        }
        Some(path) => match std::fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("forkless-exec: cannot read request {path}: {e}");
                return 2;
            }
        },
        None => {
            eprintln!("usage: forkless-exec <request.json|->");
            eprintln!("request: {{\"argv\":[...],\"env\":{{}},\"cwd\":\"...\",\"capture\":bool}}");
            return 2;
        }
    };
    let Some(req) = parse_request(&input) else {
        eprintln!("forkless-exec: malformed request (need non-empty \"argv\" array)");
        return 2;
    };
    let hash = argv_sha256(req.argv.iter().map(|s| s.as_bytes()));
    let chain = chain_step(&chain_seed(), &hash);
    attest_event("aec", req.argv.len(), &hash, &chain);

    let mut cmd = Command::new(&req.argv[0]);
    cmd.args(&req.argv[1..]);
    for (k, v) in &req.env {
        cmd.env(k, v);
    }
    if let Some(cwd) = &req.cwd {
        cmd.current_dir(cwd);
    }
    // Governor admission (funnel completion, CUT-1 census): AEC exec
    // leases like any external spawn; deny/wait fails closed into
    // this entry's JSON envelope (126), attestation chain intact.
    let gov_lease = match crate::governor::admit_verdict(
        crate::governor::SpawnKind::External,
        req.argv[0].as_str(),
        &crate::governor::current_lineage(),
    ) {
        crate::governor::AdmitVerdict::Ready(lease) => Some(lease),
        crate::governor::AdmitVerdict::Waiting { .. } => {
            println!(
                "{{\"ok\":false,\"error\":\"governor waiting: pacemaker-bucket\",\"argc\":{},\"argv_sha256\":\"{hash}\",\"chain\":\"{chain}\"}}",
                req.argv.len()
            );
            return 126;
        }
        crate::governor::AdmitVerdict::Forbidden(reason) => {
            println!(
                "{{\"ok\":false,\"error\":\"governor denied spawn ({})\",\"argc\":{},\"argv_sha256\":\"{hash}\",\"chain\":\"{chain}\"}}",
                reason.as_str(),
                req.argv.len()
            );
            return 126;
        }
    };
    if let Some(lease) = &gov_lease {
        cmd.env(crate::governor::GOV_TOKEN_ENV, lease.token());
    }
    if req.capture {
        cmd.stdout(std::process::Stdio::piped());
        cmd.stderr(std::process::Stdio::piped());
        match cmd.output() {
            Ok(out) => {
                if let Some(lease) = &gov_lease {
                    crate::governor::mark_executed(lease);
                }
                let code = exit_code_of(&out.status);
                let so = String::from_utf8_lossy(&out.stdout);
                let se = String::from_utf8_lossy(&out.stderr);
                println!(
                    "{{\"ok\":true,\"exit\":{code},\"argc\":{},\"argv_sha256\":\"{hash}\",\"chain\":\"{chain}\",\"stdout\":\"{}\",\"stderr\":\"{}\"}}",
                    req.argv.len(),
                    json_escape(&so),
                    json_escape(&se)
                );
                code
            }
            Err(e) => {
                println!(
                    "{{\"ok\":false,\"error\":\"{}\",\"argc\":{},\"argv_sha256\":\"{hash}\",\"chain\":\"{chain}\"}}",
                    json_escape(&e.to_string()),
                    req.argv.len()
                );
                127
            }
        }
    } else {
        match cmd.status() {
            Ok(status) => {
                if let Some(lease) = &gov_lease {
                    crate::governor::mark_executed(lease);
                }
                let code = exit_code_of(&status);
                println!(
                    "{{\"ok\":true,\"exit\":{code},\"argc\":{},\"argv_sha256\":\"{hash}\",\"chain\":\"{chain}\"}}",
                    req.argv.len()
                );
                code
            }
            Err(e) => {
                println!(
                    "{{\"ok\":false,\"error\":\"{}\",\"argc\":{},\"argv_sha256\":\"{hash}\",\"chain\":\"{chain}\"}}",
                    json_escape(&e.to_string()),
                    req.argv.len()
                );
                127
            }
        }
    }
}

#[cfg(unix)]
/// argv0 basename for the multicall face (mirrors main.rs
/// invocation_shell_name semantics for the one face AEC owns).
pub fn is_aec_invocation(argv0: &str) -> bool {
    argv0.rsplit(['/', '\\']).next() == Some("forkless-exec")
}

#[cfg(not(unix))]
pub fn is_aec_invocation(argv0: &str) -> bool {
    argv0.rsplit(['/', '\\']).next() == Some("forkless-exec.exe")
        || argv0.rsplit(['/', '\\']).next() == Some("forkless-exec")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argv_hash_is_position_sensitive() {
        // The SysAudit claim: delivered-attention must distinguish token
        // position, because curl's semantics do.
        let a = argv_sha256(
            ["curl", "http://x/h", "-o", "/dev/null"]
                .iter()
                .map(|s| s.as_bytes()),
        );
        let b = argv_sha256(
            ["curl", "-o", "/dev/null", "http://x/h"]
                .iter()
                .map(|s| s.as_bytes()),
        );
        assert_ne!(a, b);
        assert_eq!(a.len(), 64);
    }

    #[test]
    fn argv_hash_boundaries_cannot_collide() {
        let a = argv_sha256(["ab", "c"].iter().map(|s| s.as_bytes()));
        let b = argv_sha256(["a", "bc"].iter().map(|s| s.as_bytes()));
        assert_ne!(a, b);
    }

    #[test]
    fn argv_hash_is_deterministic() {
        let parts: Vec<&[u8]> = vec![b"curl", b"-s", b"http://127.0.0.1:25820/health"];
        assert_eq!(
            argv_sha256(parts.iter().copied()),
            argv_sha256(parts.iter().copied())
        );
    }

    #[test]
    fn request_parse_extracts_all_fields() {
        let req = parse_request(
            r#"{"argv":["curl","-s","http://127.0.0.1:25820/health","-o","/dev/null"],"env":{"IMPERSONATE":"chrome120"},"cwd":"/tmp","capture":true}"#,
        )
        .expect("request parses");
        assert_eq!(req.argv.len(), 5);
        assert_eq!(req.argv[2], "http://127.0.0.1:25820/health");
        assert_eq!(
            req.env,
            vec![("IMPERSONATE".to_string(), "chrome120".to_string())]
        );
        assert_eq!(req.cwd.as_deref(), Some("/tmp"));
        assert!(req.capture);
    }

    #[test]
    fn request_parse_unescapes_json_strings() {
        let req = parse_request(r#"{"argv":["echo","a\"b","c\\d","e\nf","gé"]}"#)
            .expect("escaped request parses");
        assert_eq!(req.argv[1], "a\"b");
        assert_eq!(req.argv[2], "c\\d");
        assert_eq!(req.argv[3], "e\nf");
        assert_eq!(req.argv[4], "g\u{e9}");
        assert!(!req.capture);
    }

    #[test]
    fn request_parse_rejects_empty_argv() {
        assert!(parse_request(r#"{"argv":[]}"#).is_none());
        assert!(parse_request(r#"{}"#).is_none());
        assert!(parse_request("not json").is_none());
    }

    #[test]
    fn chain_step_differs_from_hash_and_seed() {
        let h = argv_sha256(["curl".as_bytes()].iter().copied());
        let c1 = chain_step("seed-a", &h);
        let c2 = chain_step("seed-b", &h);
        assert_ne!(c1, h);
        assert_ne!(c1, c2);
        assert_eq!(c1, chain_step("seed-a", &h));
    }

    #[test]
    fn invocation_faces() {
        assert!(is_aec_invocation("/usr/local/bin/forkless-exec"));
        assert!(!is_aec_invocation("/usr/local/bin/bash"));
        assert!(!is_aec_invocation("forkless-exec2"));
    }
}

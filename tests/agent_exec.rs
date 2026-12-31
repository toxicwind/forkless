//! AEC integration corpus (SysAudit shape: condition -> observable).
//!
//! Claims under test (docs/agent-exec-contract-20261213.md):
//!  C1 delivered argv is position-faithful through the structured carrier
//!     (the curl-shape case: positional URL before options survives).
//!  C2 every AEC exec appends an `exec-attest` event with the sha256 of
//!     the delivered argv to the governor ledger file.
//!  C3 malformed requests fail closed (rc 2, nothing spawned).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn bin_exe() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_ionone"))
}

fn copy_as(dir: &Path, name: &str) -> PathBuf {
    let ext = if cfg!(windows) { ".exe" } else { "" };
    let dst = dir.join(format!("{name}{ext}"));
    fs::copy(bin_exe(), &dst).expect("copy forkless binary");
    dst
}

fn run_aec(dir: &Path, request_json: &str, ledger: &Path) -> (i32, String) {
    let aec = copy_as(dir, "forkless-exec");
    let req = dir.join("req.json");
    fs::write(&req, request_json).expect("write request");
    let out = Command::new(&aec)
        .arg(&req)
        .env("FORKLESS_GOV_LEDGER", ledger)
        .env("FORKLESS_ATTEST_CHAIN", "corpus-seed")
        .output()
        .expect("run forkless-exec");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

fn tmpdir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("forkless-aec-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).expect("create temp dir");
    d
}

#[test]
fn aec_delivers_positional_before_options_exactly() {
    // C1: the shape that started this investigation — a positional
    // (URL-like token) BEFORE options must arrive in position, with the
    // options after it intact and in order.
    let dir = tmpdir("pos");
    let bash = copy_as(&dir, "bash");
    let ledger = dir.join("ledger.jsonl");
    let bash_s = bash.to_string_lossy().replace('\\', "/");
    let request = format!(
        r#"{{"argv":["{bash_s}","-c","printf '%s|' \"$@\"","sh","http://127.0.0.1:25820/health","-o","/dev/null"],"capture":true}}"#
    );
    let (rc, stdout) = run_aec(&dir, &request, &ledger);
    assert_eq!(rc, 0, "AEC run failed: {stdout}");
    // The child's captured stdout rides inside the result JSON; the
    // delivered sequence must read URL, -o, /dev/null back in order.
    let url_at = stdout
        .find("http://127.0.0.1:25820/health")
        .expect("URL delivered");
    let o_at = stdout.find("-o|").expect("-o delivered after URL");
    let null_at = stdout.find("/dev/null|").expect("/dev/null delivered last");
    assert!(url_at < o_at && o_at < null_at, "order broken: {stdout}");
    assert!(
        stdout.contains(r#""ok":true"#),
        "result ok missing: {stdout}"
    );
    assert!(stdout.contains(r#""argc":7"#), "argc missing: {stdout}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn aec_appends_attestation_to_ledger() {
    // C2: attestation event lands in the ledger with matching shape.
    let dir = tmpdir("ledger");
    let bash = copy_as(&dir, "bash");
    let ledger = dir.join("ledger.jsonl");
    let bash_s = bash.to_string_lossy().replace('\\', "/");
    let request = format!(r#"{{"argv":["{bash_s}","-c","true"],"capture":true}}"#);
    let (rc, stdout) = run_aec(&dir, &request, &ledger);
    assert_eq!(rc, 0, "AEC run failed: {stdout}");
    let ledger_text = fs::read_to_string(&ledger).expect("ledger written");
    assert!(
        ledger_text.contains(r#""event":"exec-attest""#),
        "no attest event: {ledger_text}"
    );
    assert!(
        ledger_text.contains(r#""via":"aec""#),
        "via missing: {ledger_text}"
    );
    assert!(
        ledger_text.contains(r#""argv_sha256":""#),
        "hash missing: {ledger_text}"
    );
    // The hash in the ledger must equal the hash in the result line.
    let hash_in_result = stdout
        .split(r#""argv_sha256":""#)
        .nth(1)
        .and_then(|s| s.split('"').next())
        .expect("result hash");
    assert_eq!(hash_in_result.len(), 64);
    assert!(
        ledger_text.contains(hash_in_result),
        "ledger/result hash mismatch"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn aec_rejects_malformed_request_closed() {
    // C3: no argv -> rc 2, no spawn, no attestation.
    let dir = tmpdir("bad");
    let ledger = dir.join("ledger.jsonl");
    let (rc, _stdout) = run_aec(&dir, r#"{"argv":[]}"#, &ledger);
    assert_eq!(rc, 2);
    assert!(!ledger.exists() || fs::read_to_string(&ledger).unwrap_or_default().is_empty());
    let _ = fs::remove_dir_all(&dir);
}

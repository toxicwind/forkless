//! O10 BOM boundary (orchestrator regression, 2026-12-13).
//!
//! Pins WHERE script text sheds a leading UTF-8 BOM (EF BB BF /
//! U+FEFF), end-to-end through the `forkless` binary. The contract:
//!
//! * Exactly ONE BOM at offset 0 of a top-level script input is
//!   stripped (Windows product tolerance; GNU `parse.y:2197
//!   read_a_line` has no BOM branch and fails rc127 — see the WSL
//!   oracle probe in the lane report). The single owner of the
//!   strip is the lexer feed (src/lexer/mod.rs, wingnu-03: first
//!   line of a fresh, non-comsub feeder), so every script-text
//!   boundary — script file operand, nested direct exec, sourced
//!   file, `-c` string, stdin script, `source /dev/stdin`, eval —
//!   sheds exactly one BOM and only one.
//! * A SECOND BOM is data: it rides into the command name and
//!   fails rc127 exactly like GNU. A mid-input BOM (line 2+) is
//!   likewise data and fails rc127.
//! * Data streams never strip: command substitution feeds the
//!   lexer with `in_comsub`, which opts out of the offset-0 strip,
//!   and `bytes_to_script_text` (the generic decode used by data
//!   captures) is untouched — both pinned at unit level in
//!   script_driver.rs.
//!
//! Why the bytes-level helper in script_driver.rs is a no-op:
//! landed first (234fd0c8 + the main.rs hunk in c26c9154) as a
//! script-file-only strip, it composed with the lexer strip to
//! shed TWO BOMs from a double-BOM file (rc0 where GNU and the
//! exactly-one contract demand rc127) — the scattered-boundary
//! failure this file exists to pin. One strip owner, at the
//! ingestion translator every script text already crosses.
//!
//! The helper-level contract (generic decode keeps a BOM as data;
//! `read_script_bytes` defers the strip to the lexer) is pinned by
//! the unit test in script_driver.rs; this file pins the same
//! boundary at process level, across the main.rs script-operand
//! driver, the external_finish script-child driver, and the
//! source builtin, each crossing it in its own code.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const BOM: &[u8] = b"\xEF\xBB\xBF";

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_forkless")
}

fn temp_dir(test_name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "forkless-o10-bom-{test_name}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn write_script(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, bytes).expect("write script fixture");
    path
}

fn run_output(args: &[&str], cwd: &Path) -> Output {
    Command::new(bin())
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .output()
        .expect("spawn forkless")
}

fn run_with_stdin(args: &[&str], cwd: &Path, input: &[u8]) -> Output {
    let mut child = Command::new(bin())
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn forkless");
    child
        .stdin
        .take()
        .expect("child stdin")
        .write_all(input)
        .expect("write child stdin");
    child.wait_with_output().expect("wait forkless")
}

fn assert_command_not_found(output: &Output) {
    assert_eq!(output.status.code(), Some(127), "output: {output:?}");
    assert!(
        output.stdout.is_empty(),
        "stdout must be empty, got {:?}",
        String::from_utf8_lossy(&output.stdout)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("command not found"),
        "stderr must name a missing command, got: {stderr}"
    );
}

/// A BOM-prefixed script FILE executes byte-identically (rc,
/// stdout, stderr) to its plain twin through the main.rs
/// script-operand boundary.
#[cfg(windows)]
#[test]
fn bom_script_file_matches_plain_twin() {
    let dir = temp_dir("matches-plain-twin");
    let plain = write_script(&dir, "plain.sh", b"echo bom-ok\n");
    let bom = write_script(&dir, "bom.sh", b"\xEF\xBB\xBFecho bom-ok\n");

    let plain_out = run_output(&[plain.to_str().expect("plain path utf8")], &dir);
    let bom_out = run_output(&[bom.to_str().expect("bom path utf8")], &dir);

    assert_eq!(bom_out.status.code(), Some(0), "bom output: {bom_out:?}");
    assert_eq!(bom_out.stdout, b"bom-ok\n");
    assert!(bom_out.stderr.is_empty(), "bom stderr: {bom_out:?}");
    assert_eq!(bom_out.status.code(), plain_out.status.code());
    assert_eq!(bom_out.stdout, plain_out.stdout);
    assert_eq!(bom_out.stderr, plain_out.stderr);
    let _ = fs::remove_dir_all(&dir);
}

/// Exactly one BOM sheds: the second BOM is retained as U+FEFF
/// data, glues to the command name, and fails rc127 like GNU
/// (`parse.y:2197 read_a_line`, no BOM branch). Platform-agnostic:
/// on Unix both BOMs are data, so the same assertions hold.
#[test]
fn double_bom_script_file_second_bom_is_data() {
    let dir = temp_dir("double-bom");
    let mut bytes = Vec::new();
    bytes.extend_from_slice(BOM);
    bytes.extend_from_slice(BOM);
    bytes.extend_from_slice(b"echo bom-ok\n");
    let path = write_script(&dir, "double.sh", &bytes);

    let out = run_output(&[path.to_str().expect("path utf8")], &dir);
    assert_command_not_found(&out);
    let _ = fs::remove_dir_all(&dir);
}

/// A BOM before a shebang line is editor bytes, not part of the
/// `#!` directive: shed once at offset 0, the shebang is a plain
/// comment and the script runs.
#[cfg(windows)]
#[test]
fn bom_shebang_script_file_executes() {
    let dir = temp_dir("bom-shebang");
    let path = write_script(
        &dir,
        "shebom.sh",
        b"\xEF\xBB\xBF#!/bin/sh\necho shebom-ok\n",
    );

    let out = run_output(&[path.to_str().expect("path utf8")], &dir);
    assert_eq!(out.status.code(), Some(0), "output: {out:?}");
    assert_eq!(out.stdout, b"shebom-ok\n");
    assert!(out.stderr.is_empty(), "stderr: {out:?}");
    let _ = fs::remove_dir_all(&dir);
}

/// The nested direct-exec boundary (external_finish.rs
/// script-child driver, `./inner.sh` from an outer script) sheds
/// exactly one BOM the same way as the operand driver.
#[cfg(windows)]
#[test]
fn nested_direct_bom_script_executes() {
    let dir = temp_dir("nested-direct");
    write_script(&dir, "inner.sh", b"\xEF\xBB\xBFecho inner-bom-ok\n");
    let outer = write_script(&dir, "outer.sh", b"./inner.sh\n");

    let out = run_output(&[outer.to_str().expect("path utf8")], &dir);
    assert_eq!(out.status.code(), Some(0), "output: {out:?}");
    assert_eq!(out.stdout, b"inner-bom-ok\n");
    assert!(out.stderr.is_empty(), "stderr: {out:?}");
    let _ = fs::remove_dir_all(&dir);
}

/// A sourced regular FILE sheds exactly one BOM, like a script
/// operand (it crosses the same lexer ingestion).
#[cfg(windows)]
#[test]
fn sourced_bom_file_executes() {
    let dir = temp_dir("sourced-file");
    write_script(&dir, "sourced.sh", b"\xEF\xBB\xBFecho bom-ok\n");

    let out = run_output(&["-c", ". ./sourced.sh; echo rc=$?"], &dir);
    assert_eq!(out.status.code(), Some(0), "output: {out:?}");
    assert_eq!(out.stdout, b"bom-ok\nrc=0\n");
    assert!(out.stderr.is_empty(), "stderr: {out:?}");
    let _ = fs::remove_dir_all(&dir);
}

/// `-c` is a script-text boundary, not a data stream: exactly one
/// leading FEFF sheds and the command runs. (GNU fails rc127;
/// documented Windows divergence, wingnu-03.)
#[test]
fn dash_c_bom_char_is_stripped_once() {
    let dir = temp_dir("dash-c-bom");
    let out = run_output(&["-c", "\u{feff}echo c-bom-ok"], &dir);
    assert_eq!(out.status.code(), Some(0), "output: {out:?}");
    assert_eq!(out.stdout, b"c-bom-ok\n");
    assert!(out.stderr.is_empty(), "stderr: {out:?}");
    let _ = fs::remove_dir_all(&dir);
}

/// A stdin script is script text read line by line: exactly one
/// leading BOM sheds. The plain twin runs identically.
#[test]
fn stdin_bom_is_stripped_once() {
    let dir = temp_dir("stdin-bom");
    let mut input = Vec::new();
    input.extend_from_slice(BOM);
    input.extend_from_slice(b"echo stdin-bom\n");

    let out = run_with_stdin(&[], &dir, &input);
    assert_eq!(out.status.code(), Some(0), "output: {out:?}");
    assert_eq!(out.stdout, b"stdin-bom\n");
    assert!(out.stderr.is_empty(), "stderr: {out:?}");
    let plain = run_with_stdin(&[], &dir, b"echo stdin-plain\n");
    assert_eq!(plain.status.code(), Some(0), "plain output: {plain:?}");
    assert_eq!(plain.stdout, b"stdin-plain\n");
    let _ = fs::remove_dir_all(&dir);
}

/// `source /dev/stdin` reads script text from a stream: exactly
/// one leading BOM sheds, like every other script boundary.
#[test]
fn source_dev_stdin_bom_is_stripped_once() {
    let dir = temp_dir("source-stdin-bom");
    let mut input = Vec::new();
    input.extend_from_slice(BOM);
    input.extend_from_slice(b"echo src-stdin-bom\n");

    let out = run_with_stdin(&["-c", ". /dev/stdin"], &dir, &input);
    assert_eq!(out.status.code(), Some(0), "output: {out:?}");
    assert_eq!(out.stdout, b"src-stdin-bom\n");
    assert!(out.stderr.is_empty(), "stderr: {out:?}");
    let _ = fs::remove_dir_all(&dir);
}

/// Offset 0 only: a BOM at the head of line 2 is data. Line 1
/// runs, the BOM-glued command on line 2 fails rc127 and nothing
/// after it runs — GNU behavior, no strip at any later offset.
#[test]
fn mid_file_bom_is_data() {
    let dir = temp_dir("mid-file-bom");
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"echo first-ok\n");
    bytes.extend_from_slice(BOM);
    bytes.extend_from_slice(b"echo second-ok\n");
    let path = write_script(&dir, "mid.sh", &bytes);

    let out = run_output(&[path.to_str().expect("path utf8")], &dir);
    assert_eq!(out.status.code(), Some(127), "output: {out:?}");
    assert_eq!(out.stdout, b"first-ok\n");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("command not found"),
        "stderr must name a missing command, got: {stderr}"
    );
    let _ = fs::remove_dir_all(&dir);
}

//! Regression tests for doctor shape probes + face contracts (2026-12-13).
//! These encode failures observed live: generated-help drift, redirect
//! probe path resolution, already-quoted argv double-wrapping, nested
//! timeout face resolution, pipeline-stage faces. Each test spawns the
//! built forkless binary via `-c` script files (never inline doubles).

use std::process::Command;

fn run(script: &str) -> (String, String, i32) {
    let exe = env!("CARGO_BIN_EXE_ionone");
    let out = Command::new(exe)
        .arg("-c")
        .arg(script)
        .output()
        .expect("spawn forkless");
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        out.status.code().unwrap_or(-1),
    )
}

#[test]
fn timeout_help_is_generated_stdout() {
    let (out, err, rc) = run("timeout --help");
    assert_eq!(rc, 0);
    assert!(out.contains("Examples:"), "stdout missing Examples: {out}");
    assert!(out.contains("timeout 5s"), "stdout missing example: {out}");
    assert!(!err.contains("Usage:"), "help leaked to stderr: {err}");
}

#[test]
fn head_help_and_version_are_faces() {
    let (out, _err, rc) = run("head --version");
    assert_eq!(rc, 0);
    assert!(
        out.contains("forkless head"),
        "head --version escaped to GNU: {out}"
    );
    let (out, _err, rc) = run("head --help");
    assert_eq!(rc, 0);
    assert!(
        out.contains("Examples:"),
        "head --help missing Examples: {out}"
    );
}

#[test]
fn quoted_space_path_not_double_wrapped() {
    // Already-quoted Program Files path must reach the child intact;
    // double-wrapping produces 'C:\Program' is not recognized.
    let (out, err, rc) = run("\"C:/Program Files/Git/usr/bin/echo.exe\" quoted-ok");
    assert_eq!(rc, 0, "quoted path failed rc={rc}: {err}");
    assert!(out.contains("quoted-ok"), "unexpected stdout: {out}");
}

#[test]
fn nested_timeout_resolves_face() {
    let (out, err, rc) = run("timeout 2 lsblk -o NAME");
    assert_eq!(rc, 0, "nested timeout rc={rc}: {err}");
    assert!(out.contains("C:"), "nested lsblk output missing: {out}");
}

#[test]
fn pipeline_tail_consumes_pipe_input() {
    let (out, _err, rc) = run("printf 'a\\nb\\nc\\n' | tail -1");
    assert_eq!(rc, 0);
    assert!(
        out.contains("[reflex: 2 of 3 lines omitted]"),
        "tail pipeline marker missing: {out}"
    );
    assert!(
        out.trim_end().ends_with('c'),
        "tail pipeline kept wrong line: {out}"
    );
}

#[test]
fn doctor_all_cells_hold() {
    let (out, _err, rc) = run("doctor");
    assert_eq!(rc, 0, "doctor failed:\n{out}");
    assert!(out.contains("all hold"), "doctor summary missing: {out}");
}

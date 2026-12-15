//! consfox O9 (NW7) console in/out boundary locks.
//!
//! Invariant: humans normalize line endings in streams; consoles need
//! the opposite discipline. LF is canonical everywhere. CR translation
//! happens ONLY at real console boundaries:
//! - IN: one-char console reads translate CR -> LF
//!   (`executor/read_helpers.rs` gate, armed only when
//!   `enter_console_onechar_mode` returns a guard, i.e. stdin is a
//!   console handle — pipes/files return `None` and CR stays data).
//!   GNU anchor: `shtty.c:115 tt_setonechar` (`ICRNL` for one-char tty
//!   reads, `builtins/read.def:570-590`); non-tty input is never
//!   translated (`lib/sh/input.c` copies bytes verbatim).
//! - OUT: no LF -> CRLF translation for pipes/files/redirects —
//!   generated line terminators are pure LF and explicit CR/CRLF
//!   *data* passes byte-exact. The only CRLF emission is the
//!   interactive display stream at prepped-tty sites (readline
//!   `rl_crlf`, `lib/readline/terminal.c:846`: term CR + '\n'; gated
//!   on `RL_STATE_TERMPREPPED` in `_rl_export_completions`,
//!   `lib/readline/complete.c:3063`).
//!
//! These tests drive the built binary over pipes/files only — the
//! live-console faces (ConPTY) are pinned in
//! `tests/interactive/read_conpty.rs`. The read *trim* pop
//! (trailing-CR strip at record end) is deliberately NOT locked
//! here: that layer belongs to the producer-class lane, and its
//! exact/CRLF cases move independently of this boundary.

use std::io::Write;
use std::process::{Command, Stdio};

/// Run a script FILE (not `-c` argv): the read scripts below carry
/// double-quoted expansions whose bytes must reach the shell
/// verbatim — argv quoting across the Windows command-line boundary
/// is exactly the layer this boundary suite must not depend on.
fn run_script_file(script: &str, stdin: &[u8]) -> (Vec<u8>, Vec<u8>, i32) {
    static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "consfox-o9-script-{}-{}.sh",
        std::process::id(),
        n
    ));
    std::fs::write(&path, script).expect("write script file");
    let mut child = Command::new(env!("CARGO_BIN_EXE_forkless"))
        .arg(&path)
        .env("LC_ALL", "C")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn forkless script");
    child
        .stdin
        .as_mut()
        .expect("stdin pipe")
        .write_all(stdin)
        .expect("write stdin");
    let out = child.wait_with_output().expect("wait forkless script");
    let _ = std::fs::remove_file(&path);
    (out.stdout, out.stderr, out.status.code().unwrap_or(-1))
}

fn run_c(script: &str, stdin: &[u8]) -> (Vec<u8>, Vec<u8>, i32) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_forkless"))
        .arg("-c")
        .arg(script)
        .env("LC_ALL", "C")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn forkless");
    child
        .stdin
        .as_mut()
        .expect("stdin pipe")
        .write_all(stdin)
        .expect("write stdin");
    let out = child.wait_with_output().expect("wait forkless");
    (
        out.stdout,
        out.stderr,
        out.status.code().unwrap_or(-1),
    )
}

#[test]
fn out_pipe_generated_terminators_are_pure_lf() {
    let (stdout, _stderr, rc) = run_c("echo hi; printf 'a\\nb\\n'; echo two", b"");
    assert_eq!(rc, 0);
    assert_eq!(stdout, b"hi\na\nb\ntwo\n");
    assert!(!stdout.contains(&b'\r'), "pipe stdout must be pure LF: {stdout:?}");
}

#[test]
fn out_pipe_explicit_cr_data_passes_byte_exact() {
    // Data is data: a translator on the pipe path would either strip
    // the CRs or double them ("\r\r\n"). Both are wrong here.
    let (stdout, _stderr, rc) = run_c(r"printf 'a\r\nb\rc\r\n'", b"");
    assert_eq!(rc, 0);
    assert_eq!(stdout, b"a\r\nb\rc\r\n");
}

#[test]
fn out_file_redirect_is_pure_lf_and_stderr_file_too() {
    let dir = std::env::temp_dir().join(format!("consfox-o9-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create tempdir");
    let out_path = dir.join("out.txt");
    let err_path = dir.join("err.txt");
    // Forward-slash the paths only — a blanket backslash replace on
    // the whole script would mangle printf's `\n` escapes.
    let out_arg = out_path.display().to_string().replace('\\', "/");
    let err_arg = err_path.display().to_string().replace('\\', "/");
    let script = format!(
        "echo hi > {out_arg}; printf 'a\\nb\\n' >> {out_arg}; printf 'oops\\n' 2>> {err_arg} >&2"
    );
    let (_stdout, _stderr, rc) = run_c(&script, b"");
    assert_eq!(rc, 0);
    let written = std::fs::read(&out_path).expect("read out file");
    assert_eq!(written, b"hi\na\nb\n");
    let err_written = std::fs::read(&err_path).expect("read err file");
    assert_eq!(err_written, b"oops\n");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn in_pipe_read_n1_cr_is_data_not_translated() {
    // The console-IN one-char CR -> LF gate must stay CLOSED on a
    // pipe: `-N1` counts the CR as one exact unit, then the LF as
    // the next. (On a console the CR would arrive as the delimiter
    // LF and the first read would complete empty — the ConPTY leg
    // `n1-enter-icrnl` pins that side.)
    let (stdout, stderr, rc) = run_script_file(
        r#"read -N1 v; printf "<%s|%d>\n" "$v" "${#v}"; read -N1 w; printf "<%s|%d>\n" "$w" "${#w}""#,
        b"\r\n",
    );
    assert_eq!(rc, 0, "stdout={stdout:?} stderr={stderr:?}");
    assert_eq!(stdout, b"<\r|1>\n<\n|1>\n");
}

#[test]
fn in_pipe_read_n3_mid_cr_is_data() {
    // Mid-record CR on a pipe is a counted unit, never a delimiter
    // translation: one -n3 read consumes a, CR, b whole.
    let (stdout, stderr, rc) = run_script_file(
        r#"read -n3 v; printf "<%s|%d>\n" "$v" "${#v}""#,
        b"a\rb\n",
    );
    assert_eq!(rc, 0, "stdout={stdout:?} stderr={stderr:?}");
    assert_eq!(stdout, b"<a\rb|3>\n");
}

#[test]
fn in_pipe_read_n2_exact_counts_cr() {
    let (stdout, stderr, rc) = run_script_file(
        r#"read -N2 v; printf "<%s|%d>\n" "$v" "${#v}""#,
        b"a\r\n",
    );
    assert_eq!(rc, 0, "stdout={stdout:?} stderr={stderr:?}");
    assert_eq!(stdout, b"<a\r|2>\n");
}

#[test]
fn out_pipe_cat_passthrough_crlf_and_veof_byte() {
    // No console discipline on a pipe: CRLF and the 0x04 byte are
    // plain data through cat (cf. issue4149, same boundary).
    let (stdout, _stderr, rc) = run_c("cat", b"a\x04b\r\nsecond\n");
    assert_eq!(rc, 0);
    assert_eq!(stdout, b"a\x04b\r\nsecond\n");
}

#[test]
fn interactive_piped_completion_display_is_lf_only_on_stderr_pipe() {
    // O9 leak lock: in `-i` piped mode the reader is NOT prepped
    // (no raw tty, no console), so the completion match list on the
    // stderr pipe must be LF-only — CRLF belongs to prepped display
    // sites (rl_crlf gated by RL_STATE_TERMPREPPED, complete.c:3063).
    // Before the fix this emitted "\r\n...\r\n" to the pipe.
    let mut child = Command::new(env!("CARGO_BIN_EXE_forkless"))
        .arg("-i")
        .env("LC_ALL", "C")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn forkless -i");
    child
        .stdin
        .as_mut()
        .expect("stdin pipe")
        .write_all(b"ec\t\texit\n")
        .expect("write stdin");
    let out = child.wait_with_output().expect("wait forkless -i");
    let stderr = out.stderr;
    assert!(
        stderr.windows(5).any(|w| w == b"echo "),
        "completion display should have been staged on stderr: {stderr:?}"
    );
    assert!(
        !stderr.contains(&b'\r'),
        "piped interactive stderr must carry no CR bytes: {stderr:?}"
    );
}

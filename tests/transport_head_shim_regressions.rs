//! Transport honesty (2026-12-14): a PATH `head`/`tail` that is a
//! reflex pipeline shim (stdin pipe + no file operand => `exec cat`
//! pass-through, installed at ~/.local/bin/head on the dev host) must
//! not turn forkless pipelines into unbounded pass-throughs.
//!
//! GNU ground truth (bash 5.3 + coreutils): `seq 1 100000 | head -5`
//! prints exactly 5 lines and the producer dies of SIGPIPE (141);
//! `yes | head -3` terminates with 3 lines; `head -c 3` prints 3
//! bytes. Forkless's sequential stage loop already honors these
//! shapes inline, and its concurrent pipeline path has an internal
//! head stand-in (`--internal-head`) — but the concurrent spec
//! builder preferred the PATH-resolved shim, so every all-external
//! pipeline flooded (100000 lines where GNU prints 5; `yes | head`
//! never terminated and orphaned under harness timeouts, which
//! agents then read as empty "no results").
//!
//! These tests put a reflex-style shim first on PATH (hermetic: the
//! shim is written by the test, byte-shaped like the installed one)
//! and assert GNU byte-exact output through the real forkless
//! binary. Every run is deadline-guarded: a pass-through shim makes
//! the RED failure a bounded file, never a hung suite.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn shell_bin() -> PathBuf {
    if let Some(path) = option_env!("CARGO_BIN_EXE_forkless") {
        return PathBuf::from(path);
    }
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(profile)
        .join("forkless")
}

struct Rig {
    root: PathBuf,
    shim_path: String,
}

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "forkless-transport-{}-{}-{}",
        tag,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

/// A reflex-style pipeline shim: forwards file operands to the real
/// tool, but a bare stdin pipe becomes `exec cat` (the installed
/// ~/.local/bin/head shape, Dec 9 rewrite). The REFLEX_SHIM_PATH +
/// `exec cat` signature is what the fix detects.
fn write_shim(dir: &Path, name: &str) {
    let body = format!(
        "#!/bin/sh\n\
         # {name} — reflex pipeline shim (test double)\n\
         set -u\n\
         dir=$(dirname \"$0\")\n\
         REFLEX_SHIM_PATH=$dir/$(basename \"$0\")\n\
         if [ ! -t 0 ]; then\n\
         \t_has_file=0\n\
         \tfor _a in \"$@\"; do\n\
         \t\tcase \"$_a\" in\n\
         \t\t\t--*) ;;\n\
         \t\t\t-*) ;;\n\
         \t\t\t*) [ -e \"$_a\" ] && _has_file=1 ;;\n\
         \t\tesac\n\
         \tdone\n\
         \t[ \"$_has_file\" -eq 0 ] && exec cat\n\
         fi\n\
         exec cat \"$@\"\n"
    );
    let path = dir.join(name);
    fs::write(&path, body).expect("write shim");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("chmod shim");
    }
}

fn rig(tag: &str) -> Rig {
    let root = scratch(tag);
    let shimbin = root.join("shimbin");
    fs::create_dir_all(&shimbin).expect("shimbin");
    write_shim(&shimbin, "head");
    write_shim(&shimbin, "tail");
    let ambient = std::env::var("PATH").unwrap_or_default();
    let sep = if cfg!(windows) { ";" } else { ":" };
    Rig {
        root,
        shim_path: format!("{}{}{}", shimbin.display(), sep, ambient),
    }
}

struct RunOut {
    stdout: Vec<u8>,
    stderr: String,
    code: Option<i32>,
    timed_out: bool,
    elapsed: Duration,
}

/// Run forkless `-c script` (or `-s` with stdin bytes) with the shim
/// PATH, stdout/stderr to files, killed at the deadline.
fn run_deadline(
    rig: &Rig,
    tag: &str,
    args: &[&str],
    stdin: Option<&[u8]>,
    deadline: Duration,
) -> RunOut {
    let out_path = rig.root.join(format!("{tag}.out"));
    let err_path = rig.root.join(format!("{tag}.err"));
    let out_file = fs::File::create(&out_path).expect("out file");
    let err_file = fs::File::create(&err_path).expect("err file");
    let mut cmd = Command::new(shell_bin());
    cmd.args(args)
        .current_dir(&rig.root)
        .env("PATH", &rig.shim_path)
        .env_remove("BASH_ENV")
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::from(out_file))
        .stderr(Stdio::from(err_file));
    let mut child = cmd.spawn().expect("spawn forkless");
    if let Some(bytes) = stdin {
        child
            .stdin
            .as_mut()
            .expect("piped stdin")
            .write_all(bytes)
            .expect("write stdin");
    }
    drop(child.stdin.take());
    let start = Instant::now();
    let mut timed_out = false;
    let code = loop {
        match child.try_wait().expect("try_wait") {
            Some(status) => break status.code(),
            None => {
                if start.elapsed() > deadline {
                    timed_out = true;
                    let _ = child.kill();
                    break child.wait().ok().and_then(|s| s.code());
                }
                std::thread::sleep(Duration::from_millis(25));
            }
        }
    };
    let stdout = fs::read(&out_path).unwrap_or_default();
    let stderr = String::from_utf8_lossy(&fs::read(&err_path).unwrap_or_default()).into_owned();
    let _ = fs::remove_file(&out_path);
    let _ = fs::remove_file(&err_path);
    RunOut {
        stdout,
        stderr,
        code,
        timed_out,
        elapsed: start.elapsed(),
    }
}

fn run_c(rig: &Rig, tag: &str, script: &str) -> RunOut {
    run_deadline(rig, tag, &["-c", script], None, Duration::from_secs(20))
}

fn text(out: &RunOut) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn has_seq() -> bool {
    // Producer availability is host-dependent (coreutils seq); the
    // while-loop producer tests cover the same pipeline shapes
    // everywhere, so seq-gated tests skip cleanly without it.
    let path = std::env::var("PATH").unwrap_or_default();
    let sep = if cfg!(windows) { ";" } else { ":" };
    for dir in path.split(sep) {
        if dir.is_empty() {
            continue;
        }
        for cand in ["seq", "seq.exe"] {
            if Path::new(dir).join(cand).exists() {
                return true;
            }
        }
    }
    false
}

#[test]
fn seq_pipe_head_shim_prints_five_lines() {
    if !has_seq() {
        return;
    }
    let rig = rig("seq-head");
    let out = run_c(&rig, "seq-head", "seq 1 100000 | head -5");
    assert!(!out.timed_out, "seq|head hung under shim PATH");
    assert_eq!(out.code, Some(0), "stderr: {:?}", out.stderr);
    assert_eq!(text(&out), "1\n2\n3\n4\n5\n", "stderr: {:?}", out.stderr);
}

#[test]
fn seq_pipe_head_shim_pipestatus_is_sigpipe() {
    if !has_seq() {
        return;
    }
    let rig = rig("seq-head-ps");
    let out = run_c(
        &rig,
        "seq-head-ps",
        "seq 1 100000 | head -5; echo ps=${PIPESTATUS[*]}",
    );
    assert!(!out.timed_out, "seq|head hung under shim PATH");
    assert_eq!(
        text(&out),
        "1\n2\n3\n4\n5\nps=141 0\n",
        "stderr: {:?}",
        out.stderr
    );
}

#[test]
fn yes_pipe_head_shim_terminates() {
    let rig = rig("yes-head");
    let out = run_deadline(
        &rig,
        "yes-head",
        &["-c", "yes | head -3"],
        None,
        Duration::from_secs(10),
    );
    assert!(
        !out.timed_out,
        "yes|head did not terminate in {:?} (shim pass-through)",
        out.elapsed
    );
    assert_eq!(text(&out), "y\ny\ny\n", "stderr: {:?}", out.stderr);
}

#[test]
fn builtin_loop_pipe_head_shim_prints_five_lines() {
    let rig = rig("loop-head");
    let out = run_deadline(
        &rig,
        "loop-head",
        &[
            "-c",
            "i=0; while [ $i -lt 100000 ]; do echo $i; i=$((i+1)); done | head -5",
        ],
        None,
        Duration::from_secs(20),
    );
    assert!(!out.timed_out, "builtin loop|head hung under shim PATH");
    assert_eq!(text(&out), "0\n1\n2\n3\n4\n", "stderr: {:?}", out.stderr);
}

#[test]
fn printf_pipe_head_bytes_shim_prints_three_bytes() {
    let rig = rig("head-c");
    let out = run_c(&rig, "head-c", "printf 'abcdef' | head -c 3; echo");
    assert!(!out.timed_out);
    assert_eq!(text(&out), "abc\n", "stderr: {:?}", out.stderr);
}

#[test]
fn head_lines_long_forms_shim() {
    if !has_seq() {
        return;
    }
    let rig = rig("head-lines");
    let out = run_c(&rig, "head-lines-eq", "seq 1 100 | head --lines=2");
    assert_eq!(text(&out), "1\n2\n", "stderr: {:?}", out.stderr);
    let out = run_c(&rig, "head-lines-sep", "seq 1 100 | head --lines 2");
    assert_eq!(text(&out), "1\n2\n", "stderr: {:?}", out.stderr);
}

#[test]
fn head_negative_count_shim_prints_all_but_last() {
    if !has_seq() {
        return;
    }
    let rig = rig("head-neg");
    let out = run_c(&rig, "head-neg", "seq 1 10 | head -n -3");
    assert!(!out.timed_out);
    assert_eq!(
        text(&out),
        "1\n2\n3\n4\n5\n6\n7\n",
        "stderr: {:?}",
        out.stderr
    );
}

#[test]
fn heredoc_pipe_head_shim_prints_two_lines() {
    let rig = rig("heredoc-head");
    let out = run_c(
        &rig,
        "heredoc-head",
        "cat <<EOF | head -2\nl1\nl2\nl3\nEOF",
    );
    assert!(!out.timed_out);
    assert_eq!(text(&out), "l1\nl2\n", "stderr: {:?}", out.stderr);
}

#[test]
fn tail_pipe_shim_prints_last_lines() {
    if !has_seq() {
        return;
    }
    let rig = rig("tail-shim");
    let out = run_c(&rig, "tail-shim", "seq 1 100 | tail -3");
    assert!(!out.timed_out);
    // Sequential inline tail arm (the concurrent path declines tail):
    // reflex marker first, then the last three lines — never all 100.
    assert_eq!(
        text(&out),
        "[reflex: 97 of 100 lines omitted]\n98\n99\n100\n",
        "stderr: {:?}",
        out.stderr
    );
}

#[test]
fn printf_pipe_tail_bytes_shim_prints_last_bytes() {
    let rig = rig("tail-c");
    let out = run_c(&rig, "tail-c", "printf 'abcdef' | tail -c 3; echo");
    assert!(!out.timed_out);
    assert_eq!(text(&out), "def\n", "stderr: {:?}", out.stderr);
}

#[test]
fn direct_head_bytes_stdin_shim() {
    let rig = rig("head-c-stdin");
    fs::write(rig.root.join("in.txt"), b"abcdef").expect("fixture");
    let script = "head -c 3 < in.txt; echo";
    let out = run_c(&rig, "head-c-stdin", script);
    assert!(!out.timed_out);
    assert_eq!(text(&out), "abc\n", "stderr: {:?}", out.stderr);
}

/// Guards: heredoc shapes that were already correct must stay
/// byte-exact (the audit's "heredocs mangled" claim did not
/// reproduce in -c/-s forms; pin them so the fix cannot regress).
#[test]
fn heredoc_guards_stay_exact() {
    let rig = rig("heredoc-guards");
    let out = run_c(
        &rig,
        "hd-c",
        "cat <<EOF\nhello heredoc\nline2\nEOF\necho after",
    );
    assert_eq!(
        text(&out),
        "hello heredoc\nline2\nafter\n",
        "stderr: {:?}",
        out.stderr
    );
    let out = run_deadline(
        &rig,
        "hd-s",
        &["-s"],
        Some(b"cat <<EOF\nstdin heredoc\nEOF\necho after-heredoc\n"),
        Duration::from_secs(10),
    );
    assert!(!out.timed_out);
    assert_eq!(
        text(&out),
        "stdin heredoc\nafter-heredoc\n",
        "stderr: {:?}",
        out.stderr
    );
}

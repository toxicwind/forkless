//! Doctor shape-matrix: 16 live cells over the face shapes (2026-12-13).
//!
//! Reconstructed from the shape-matrix-impl scout specification
//! (board_4b5a952a) over the shape-scout 16-cell matrix
//! (board_546d4ab1, runner refinement board_29052fe1). Each cell spawns
//! the built forkless binary on a probe .sh FILE in a unique tempdir
//! fixture (input.txt = a/b/c) and asserts exact stdout/stderr/rc
//! separately, full {:?} captures in every failure.
//!
//! Marker contracts (source-derived):
//! - head: kept lines first, marker LAST iff dropped
//!   (src/builtins/head.rs:131-142).
//! - tail: marker FIRST, then last N lines (src/builtins/tail.rs:100-110).
//! - timeout: stderr marker only on kill (src/builtins/timeout.rs:211-213),
//!   so instant commands keep stderr empty.
//! - userland bare: Usage to stderr, rc125 (src/builtins/userland.rs:114-116).
//! - head --version: "forkless head (Reflex labelled-cut face)"
//!   (src/builtins/face_spec.rs:61).
//! - setsid/nohup detached faces: "[forkless <face>: pid=<digits>]"
//!   on stderr (src/builtins/setsid.rs:86, src/builtins/nohup.rs:79).
//!
//! Known RED cells at reconstruction time:
//! - stderr_redirect: err.txt was not created pre-fix (redirect dropped
//!   on the face-error path); the file-exists assertion fires first.
//! - pipeline_timeout_stage_head: stdin-stream head omits the marker by
//!   design (src/builtins/head.rs stdin_stream arm): the total is
//!   unknowable without draining the producer, and draining would hang
//!   `yes | head`. The cell expects plain-a, matching GNU termination
//!   semantics; the marker contract applies to bounded file operands.

use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// head -n 1 over a/b/c: first line + reflex marker last.
const HEAD1: &str = "a\n[reflex: 2 of 3 lines omitted]\n";
/// head -n 2 over a/b/c: first two lines + marker for the one dropped.
const HEAD2: &str = "a\nb\n[reflex: 1 of 3 lines omitted]\n";
/// tail -n 1 over a/b/c: reflex marker first, then the last line.
const TAIL1: &str = "[reflex: 2 of 3 lines omitted]\nc\n";
/// Plain GNU head -n 1 output (detached faces spawn head via PATH).
const PLAIN_A: &str = "a\n";

const BOUND: Duration = Duration::from_secs(20);

struct Fixture {
    dir: PathBuf,
}

impl Fixture {
    fn new(test: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "forkless-shape16-{test}-{}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create fixture dir");
        fs::write(dir.join("input.txt"), "a\nb\nc\n").expect("write input.txt");
        Self { dir }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    fn write_file(&self, name: &str, text: &str) {
        fs::write(self.path(name), text).expect("write fixture file");
    }

    /// Write `script` to `<name>.sh` in the fixture and run it under the
    /// built forkless binary (stdin null, cwd = fixture). Stdout/stderr
    /// drain on reader threads; the child exit and both drains are
    /// bounded by BOUND (a detached grandchild holding a pipe open past
    /// the bound panics naming the cell instead of hanging the suite).
    fn run_script(&self, name: &str, script: &str) -> (String, String, i32) {
        let script_path = self.path(&format!("{name}.sh"));
        fs::write(&script_path, script).expect("write probe script");
        let mut child = Command::new(env!("CARGO_BIN_EXE_forkless"))
            .arg(&script_path)
            .current_dir(&self.dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn forkless");
        let rx_out = spawn_reader(child.stdout.take().expect("stdout piped"));
        let rx_err = spawn_reader(child.stderr.take().expect("stderr piped"));
        let deadline = Instant::now() + BOUND;
        let rc = loop {
            match child.try_wait().expect("poll forkless") {
                Some(status) => break status.code().unwrap_or(-1),
                None => {
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        panic!("{name}: forkless did not exit within {BOUND:?} bound");
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        };
        let remaining = deadline.saturating_duration_since(Instant::now());
        let out = drain(name, "stdout", remaining, rx_out, rc);
        let err = drain(name, "stderr", remaining, rx_err, rc);
        (out, err, rc)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn spawn_reader<R: Read + Send + 'static>(mut reader: R) -> mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = reader.read_to_end(&mut buf);
        let _ = tx.send(buf);
    });
    rx
}

fn drain(
    cell: &str,
    stream: &str,
    remaining: Duration,
    rx: mpsc::Receiver<Vec<u8>>,
    rc: i32,
) -> String {
    match rx.recv_timeout(remaining) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(e) => panic!(
            "{cell}: {stream} pipe not drained within {BOUND:?} bound ({e}); rc={rc}"
        ),
    }
}

/// Assert one cell's exact stdout/stderr/rc, with full captures on failure.
fn assert_run(
    fx: &Fixture,
    name: &str,
    script: &str,
    want_out: &str,
    want_err: &str,
    want_rc: i32,
) {
    let (out, err, rc) = fx.run_script(name, script);
    assert_eq!(
        rc, want_rc,
        "{name}: rc mismatch; stdout={out:?} stderr={err:?}"
    );
    assert_eq!(
        out.as_str(),
        want_out,
        "{name}: stdout mismatch (rc={rc}); stderr={err:?}"
    );
    assert_eq!(
        err.as_str(),
        want_err,
        "{name}: stderr mismatch (rc={rc}); stdout={out:?}"
    );
}

/// Assert the detached-face stderr marker exact shape:
/// `[forkless <face>: pid=<digits>]\n` and nothing else.
fn assert_pid_marker(stderr: &str, face: &str) {
    let prefix = format!("[forkless {face}: pid=");
    let digits = stderr
        .strip_prefix(&prefix)
        .and_then(|s| s.strip_suffix("]\n"))
        .unwrap_or_else(|| {
            panic!("stderr marker shape mismatch: {stderr:?} want [forkless {face}: pid=<digits>]\\n")
        });
    assert!(
        !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()),
        "pid marker not all digits: {stderr:?}"
    );
}

/// Detached-face cells (setsid/nohup spawn head via PATH): stdout is
/// exactly plain-a (GNU head) or HEAD1 (forkless face), stderr is the
/// exact-shape pid marker, rc0. Returns nothing; panics name the cell.
fn assert_run_detached_face(fx: &Fixture, name: &str, script: &str, face: &str) {
    let (out, err, rc) = fx.run_script(name, script);
    assert_eq!(
        rc, 0,
        "{name}: rc mismatch; stdout={out:?} stderr={err:?}"
    );
    assert!(
        out == PLAIN_A || out == HEAD1,
        "{name}: stdout={out:?} want plain-a {PLAIN_A:?} or HEAD1 {HEAD1:?}; stderr={err:?}"
    );
    assert_pid_marker(&err, face);
}

#[test]
fn capture_head() {
    let fx = Fixture::new("capture_head");
    assert_run(
        &fx,
        "capture_head",
        "x=$(head -n 1 input.txt); echo \"cap:$x\"\n",
        "cap:a\n[reflex: 2 of 3 lines omitted]\n",
        "",
        0,
    );
}

#[test]
fn capture_tail() {
    let fx = Fixture::new("capture_tail");
    assert_run(
        &fx,
        "capture_tail",
        "x=$(tail -n 1 input.txt); echo \"cap:$x\"\n",
        "cap:[reflex: 2 of 3 lines omitted]\nc\n",
        "",
        0,
    );
}

#[test]
fn capture_timeout() {
    let fx = Fixture::new("capture_timeout");
    assert_run(
        &fx,
        "capture_timeout",
        "x=$(timeout 2 head -n 1 input.txt); echo \"cap:$x\"\n",
        "cap:a\n[reflex: 2 of 3 lines omitted]\n",
        "",
        0,
    );
}

#[test]
fn stderr_redirect_creates_err_file() {
    let fx = Fixture::new("stderr_redirect");
    let (out, err, rc) = fx.run_script(
        "stderr_redirect",
        "head -n 1 missing.txt 2> err.txt; echo rc:$?; cat err.txt\n",
    );
    assert_eq!(
        rc, 0,
        "stderr_redirect: script rc mismatch; stdout={out:?} stderr={err:?}"
    );
    assert_eq!(err, "", "stderr_redirect: stderr={err:?}");
    let err_path = fx.path("err.txt");
    assert!(
        err_path.is_file(),
        "stderr_redirect: err.txt was not created \
         (redirect dropped on face-error path); stdout={out:?}"
    );
    let errtxt = fs::read_to_string(&err_path).expect("read err.txt");
    assert!(
        !errtxt.is_empty(),
        "stderr_redirect: err.txt is empty; stdout={out:?}"
    );
    assert_eq!(
        out,
        format!("rc:1\n{errtxt}"),
        "stderr_redirect: stdout mismatch; stderr={err:?}"
    );
}

#[test]
fn envprefix_timeout() {
    let fx = Fixture::new("envprefix_timeout");
    assert_run(
        &fx,
        "envprefix_timeout",
        "FOO=bar timeout 2 head -n 1 input.txt\n",
        HEAD1,
        "",
        0,
    );
}

#[test]
fn envprefix_head() {
    let fx = Fixture::new("envprefix_head");
    assert_run(
        &fx,
        "envprefix_head",
        "FOO=bar head -n 2 input.txt\n",
        HEAD2,
        "",
        0,
    );
}

#[test]
fn minimalpath_head() {
    let fx = Fixture::new("minimalpath_head");
    assert_run(
        &fx,
        "minimalpath_head",
        "PATH=/nonexistent head -n 1 input.txt\n",
        HEAD1,
        "",
        0,
    );
}

#[test]
fn minimalpath_timeout() {
    let fx = Fixture::new("minimalpath_timeout");
    assert_run(
        &fx,
        "minimalpath_timeout",
        "PATH=/nonexistent timeout 2 head -n 1 input.txt\n",
        HEAD1,
        "",
        0,
    );
}

#[test]
fn minimalpath_userland() {
    let fx = Fixture::new("minimalpath_userland");
    assert_run(
        &fx,
        "minimalpath_userland",
        "PATH=/nonexistent userland\n",
        "",
        "Usage: userland install [--root DIR] [--donor DIR]\n",
        125,
    );
}

#[test]
fn nested_timeout_of_head() {
    let fx = Fixture::new("nested_timeout_of_head");
    assert_run(
        &fx,
        "nested_timeout_of_head",
        "timeout 2 head -n 1 input.txt\n",
        HEAD1,
        "",
        0,
    );
}

#[test]
fn commandprefix_tail() {
    let fx = Fixture::new("commandprefix_tail");
    assert_run(
        &fx,
        "commandprefix_tail",
        "command tail -n 1 input.txt\n",
        TAIL1,
        "",
        0,
    );
}

#[test]
fn commandprefix_timeout() {
    let fx = Fixture::new("commandprefix_timeout");
    assert_run(
        &fx,
        "commandprefix_timeout",
        "command timeout 2 head -n 1 input.txt\n",
        HEAD1,
        "",
        0,
    );
}

#[test]
fn commandprefix_setsid() {
    let fx = Fixture::new("commandprefix_setsid");
    assert_run_detached_face(
        &fx,
        "commandprefix_setsid",
        "command setsid head -n 1 input.txt\n",
        "setsid",
    );
}

#[test]
fn absolute_path_head_version() {
    let fx = Fixture::new("absolute_path");
    fx.write_file("inner.sh", "head --version\n");
    let exe = env!("CARGO_BIN_EXE_forkless").replace('\\', "/");
    let script = format!("{exe} inner.sh\n");
    assert_run(
        &fx,
        "absolute_path_head_version",
        &script,
        "forkless head (Reflex labelled-cut face)\n",
        "",
        0,
    );
}

#[test]
fn pipeline_timeout_stage_head() {
    let fx = Fixture::new("pipeline_timeout_stage_head");
    assert_run(
        &fx,
        "pipeline_timeout_stage_head",
        "printf 'a\\nb\\nc\\n' | timeout 2 head -n 1\n",
        PLAIN_A,
        "",
        0,
    );
}

#[test]
fn pipeline_nohup_first_head() {
    let fx = Fixture::new("pipeline_nohup_first_head");
    assert_run_detached_face(
        &fx,
        "pipeline_nohup_first_head",
        "nohup head -n 1 input.txt | cat\n",
        "nohup",
    );
}

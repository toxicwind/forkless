//! `forkless doctor wingnu` — WinGNU census cells as live probes (TDD-1 initial).
//!
//! Runs the built forkless binary on a script FILE containing
//! `doctor wingnu` in a fresh tempdir. The doctor subcommand itself
//! spawns forkless-as-shell-under-test per census cell on script files
//! (never PATH tools, never `-c` strings) and compares exact bytes.
//!
//! Full census table (19 cells): the doctor harness encodes each
//! cell's GNU-exact repr (or deliberate emergent target for
//! 05b/05c/08/11, and GNU-exact rc127 for 03 pending the S2 BOM
//! decision) and reports PASS/DIVERGE per cell; exit = DIVERGE count.

use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const BOUND: Duration = Duration::from_secs(240);

struct Fixture {
    dir: PathBuf,
}

impl Fixture {
    fn new(test: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "forkless-doctor28-{test}-{}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create fixture dir");
        Self { dir }
    }

    fn run_doctor_wingnu(&self) -> (String, String, i32) {
        let script_path = self.dir.join("doctor_wingnu.sh");
        fs::write(&script_path, b"doctor wingnu\n").expect("write doctor script");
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
                        panic!("doctor wingnu did not exit within {BOUND:?} bound");
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        };
        let remaining = deadline.saturating_duration_since(Instant::now());
        let out = drain("stdout", remaining, rx_out, rc);
        let err = drain("stderr", remaining, rx_err, rc);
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

fn drain(stream: &str, remaining: Duration, rx: mpsc::Receiver<Vec<u8>>, rc: i32) -> String {
    match rx.recv_timeout(remaining) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(e) => panic!("doctor wingnu: {stream} not drained within bound ({e}); rc={rc}"),
    }
}

fn verdict_of<'a>(out: &'a str, cell: &str) -> Option<&'a str> {
    // Exact-token match: `wingnu-05` must not match `wingnu-05b`.
    let pass = format!("PASS wingnu-{cell}");
    let diverge = format!("DIVERGE wingnu-{cell}:");
    out.lines().find_map(|line| {
        if line == pass {
            Some("PASS")
        } else if line.starts_with(&diverge) {
            Some("DIVERGE")
        } else {
            None
        }
    })
}

/// Every census cell must be reported exactly once. Cells whose
/// GNU-exact target sibling lanes are actively flipping (01 trailing
/// CR, 03 BOM S2, 06 quoted CR, 09 trailing dot/space, 14 capture CR)
/// are asserted present-as-PASS|DIVERGE; all other cells encode stable
/// targets (GNU-exact, or the deliberate emergent targets for
/// 05b/05c/08/11 documented in doctor.rs) and must PASS. Exit code
/// must equal the DIVERGE count (doctor wingnu semantics).
#[test]
fn wingnu_all_census_cells_reported() {
    let fx = Fixture::new("all");
    let (out, err, rc) = fx.run_doctor_wingnu();
    let all = [
        "01", "02", "03", "04", "05", "05b", "05c", "05d", "06", "07", "08", "09", "10", "11",
        "12", "13a", "13b", "13c", "14",
    ];
    for cell in all {
        let pass = format!("PASS wingnu-{cell}");
        let diverge = format!("DIVERGE wingnu-{cell}:");
        let count = out
            .lines()
            .filter(|l| l == &pass || l.starts_with(&diverge))
            .count();
        assert_eq!(
            count, 1,
            "cell {cell} must be reported exactly once; rc={rc} stdout={out:?} stderr={err:?}"
        );
    }
    for cell in [
        "02", "04", "05", "05b", "05c", "05d", "07", "08", "10", "11", "12", "13a", "13b", "13c",
    ] {
        assert_eq!(
            verdict_of(&out, cell),
            Some("PASS"),
            "cell {cell} must PASS against its encoded expectation; rc={rc} stdout={out:?} stderr={err:?}"
        );
    }
    for cell in ["01", "03", "06", "09", "14"] {
        assert!(
            verdict_of(&out, cell).is_some(),
            "volatile GNU cell {cell} must be reported; rc={rc} stdout={out:?} stderr={err:?}"
        );
    }
    let diverges = out.lines().filter(|l| l.starts_with("DIVERGE ")).count();
    assert_eq!(
        rc as usize, diverges,
        "exit code must equal DIVERGE count; stdout={out:?} stderr={err:?}"
    );
    assert!(
        out.contains("doctor wingnu: 19 cells,"),
        "summary line must name 19 cells; stdout={out:?} stderr={err:?}"
    );
    assert_eq!(
        err, "",
        "doctor wingnu stderr must be empty; stdout={out:?}"
    );
}

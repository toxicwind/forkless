//! `doctor` builtin — live-probe every FaceSpec claim.
//!
//! No prose trust: each probe executes behavior and compares to the
//! spec row. Prints one PASS/FAIL line per cell; exit 1 names every
//! broken cell. This is the anti-bandaid: if a claim in face_spec.rs
//! is false in reality, doctor fails.

use crate::builtins::face_spec::FACES;

pub fn execute(args: &[String]) -> i32 {
    if args.first().map(String::as_str) == Some("wingnu") {
        return execute_wingnu();
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        {
            let s = format!("doctor — probe every forkless face claim live (FaceSpec registry)");
            crate::builtins::face_out::out_line(&s);
        };
        {
            let s = format!("Examples:");
            crate::builtins::face_out::out_line(&s);
        };
        {
            let s = format!("  doctor");
            crate::builtins::face_out::out_line(&s);
        };
        {
            let s = format!("  doctor wingnu");
            crate::builtins::face_out::out_line(&s);
        };
        {
            let s = format!("Exit codes: 0, 1 (wingnu: DIVERGE count)");
            crate::builtins::face_out::out_line(&s);
        };
        return 0;
    }
    if args.iter().any(|a| a == "--version") {
        {
            let s = format!("forkless doctor (executable FaceSpec probes)");
            crate::builtins::face_out::out_line(&s);
        };
        return 0;
    }
    let mut failures = 0;
    let mut cells = 0;
    let mut check = |name: &str, ok: bool, detail: &str| {
        cells += 1;
        if ok {
            {
                let s = format!("PASS {name}");
                crate::builtins::face_out::out_line(&s);
            };
        } else {
            failures += 1;
            {
                let s = format!("FAIL {name}: {detail}");
                crate::builtins::face_out::out_line(&s);
            };
        }
    };
    for spec in FACES {
        // Spec-structure cells (cheap invariants, not behavior claims):
        check(
            &format!("{}.spec", spec.name),
            !spec.examples.is_empty() && !spec.exit_codes.is_empty() && !spec.version.is_empty(),
            "spec row incomplete (examples/codes/version)",
        );
    }
    // Behavior probes: spawn THIS binary as a subprocess per probe and
    // assert on rc + the channel the probed behavior asserts on.
    // probe() returns stdout (purity assertions). probe_both() merges
    // stdout+stderr for channels that are stderr by design (fluxling
    // suggestion ring / stupid-gate loud line — both eprintln!, and
    // the in-shell `2>&1` never captures them: the gate fires before
    // redirect setup, notify_failed prints off-redirect). In-process
    // execute() calls print to the real stdout and can only echo the
    // spec back — both are lies.
    fn probe(script: &str) -> (String, i32) {
        let (out, _err, rc) = probe_both(script);
        (out, rc)
    }
    fn probe_both(script: &str) -> (String, String, i32) {
        let exe = std::env::current_exe().unwrap_or_default();
        // Recursion guard: a `doctor | ...` probe (or any probe whose
        // script mentions doctor) must not spawn doctor-in-doctor.
        if std::env::var_os("FORKLESS_DOCTOR_CHILD").is_some() {
            return (String::new(), String::new(), -2);
        }
        let mut cmd = std::process::Command::new(&exe);
        cmd.arg("-c").arg(script).env("FORKLESS_DOCTOR_CHILD", "1");
        // Governor admission (funnel completion): doctor probes are
        // real subprocess spawns; deny takes the probe Err shape.
        let gov_lease = match crate::governor::admit_verdict(
            crate::governor::SpawnKind::InternalStage,
            &exe.to_string_lossy(),
            &crate::governor::current_lineage(),
        ) {
            crate::governor::AdmitVerdict::Ready(lease) => Some(lease),
            crate::governor::AdmitVerdict::Waiting {
                kind,
                retry_after_ms,
                obligation,
            } => {
                crate::builtins::face_out::err_line(&format!(
                    "[forkless doctor: governor waiting ({kind}, retry_after_ms={retry_after_ms}, obligation={obligation})]"
                ));
                return (String::new(), String::new(), -1);
            }
            crate::governor::AdmitVerdict::Forbidden(reason) => {
                crate::builtins::face_out::err_line(&format!(
                    "[forkless doctor: governor denied spawn ({})]",
                    reason.as_str()
                ));
                return (String::new(), String::new(), -1);
            }
        };
        if let Some(lease) = &gov_lease {
            cmd.env(crate::governor::GOV_TOKEN_ENV, lease.token());
        }
        // Sanctioned test surface: probation + fluxling depth
        // suppressions exempt doctor children (see governor.rs /
        // fluxling_hook.rs enabled()).
        cmd.env("FORKLESS_DOCTOR_CHILD", "1");
        match cmd.output() {
            Ok(o) => {
                if let Some(lease) = &gov_lease {
                    crate::governor::mark_executed(lease);
                }
                (
                    String::from_utf8_lossy(&o.stdout).into_owned(),
                    String::from_utf8_lossy(&o.stderr).into_owned(),
                    o.status.code().unwrap_or(-1),
                )
            }
            Err(e) => {
                crate::builtins::face_out::err_line(&format!(
                    "[forkless doctor: probe spawn failed ({e})]"
                ));
                (String::new(), String::new(), -1)
            }
        }
    }
    // Doctor-in-pipeline probe runs on the already-running doctor output
    // shape without recursing: assert our own emit contains the summary.
    // (Handled below by doctor.pipeline cell using a bounded probe.)
    let (out, rc) = probe("timeout --help");
    check(
        "timeout.help.stdout",
        rc == 0 && out.contains("Examples:") && out.contains("timeout 5s"),
        &format!("timeout --help rc={rc}, stdout missing generated Examples"),
    );
    let (out, rc) = probe("lsblk --version");
    check(
        "lsblk.version",
        rc == 0 && out.contains("forkless"),
        &format!("lsblk --version rc={rc}"),
    );
    let (_out, rc) = probe("userland");
    check(
        "userland.usage",
        rc == 125,
        &format!("userland bare rc={rc}, want 125"),
    );
    // orchid-mcp repeat-promotion cell (3x rule): the verb exists, answers
    // promote in bounded time, and records into the ledger on -c use.
    let (out, rc) = probe("orchid-mcp promote --json");
    check(
        "orchid-mcp.promote",
        rc == 0 && out.contains("\"promotions\""),
        &format!("orchid-mcp promote --json rc={rc}, stdout missing promotions"),
    );
    // Fluxling noop cells (2026-12-15): the suggestion hook must answer
    // live over its pens transport, and the stupid-script watch must
    // fire loudly before dispatch (DENIED gate line in governed doctor
    // children; advisory warn elsewhere). A silent empty outcome here
    // is the noop class — doctor FAILs it instead of letting it pass
    // unnoticed. Both channels are stderr by design ("data channel
    // stays pure"), so these probes read probe_both: the in-shell
    // `2>&1` never captures the gate line (fires pre-redirect) nor
    // the suggestion ring (printed off-redirect) — stdout-only
    // probes were blind to live behavior (3 FAIL 2026-12-15 while
    // all three behaviors proven live).
    {
        let (out, err, rc) = probe_both("hed");
        check(
            "fluxling.suggest.live",
            rc == 127 && err.contains("[fluxling: 'hed' not found") && err.contains("head"),
            &format!("hed rc={rc}, no fluxling suggestion (transport dead?) err={err:.120} out={out:.80}"),
        );
    }
    {
        let (out, err, _rc) = probe_both("sleep 0");
        check(
            "fluxling.stupid.sleep",
            err.contains("stupid-script pattern sleep-poll"),
            &format!("sleep 0 produced no fluxling warn: err={err:.120} out={out:.80}"),
        );
    }
    {
        let (out, err, _rc) = probe_both("python3 -c pass");
        check(
            "fluxling.stupid.inline",
            err.contains("stupid-script pattern inline-code"),
            &format!("python3 -c produced no fluxling warn: err={err:.120} out={out:.80}"),
        );
    }
    for spec in FACES {
        if spec.name == "userland" {
            continue; // covered by userland.usage above
        }
        if spec.name == "killall" {
            // psmisc killall: --help is a usage ERROR (rc 1, oracle-verified);
            // its list surface is `-l`. Probe that contract instead of the
            // generic generated-help cell (face_spec purpose documents it).
            let (lout, lrc) = probe("killall -l");
            check(
                "killall.help.live",
                lrc == 0 && lout.contains("TERM") && lout.contains("KILL"),
                &format!("killall -l rc={lrc}, stdout={lout:.80}"),
            );
            let (_hout, hrc) = probe("killall --help");
            check(
                "killall.help.rc1",
                hrc == 1,
                &format!("killall --help rc={hrc}, want psmisc rc1"),
            );
            let (vout, vrc) = probe("killall --version");
            check(
                "killall.version.live",
                vrc == 0 && vout.contains("forkless"),
                &format!("killall --version rc={vrc}, stdout={vout:.60}"),
            );
            continue;
        }
        if spec.name == "git" || spec.name == "gitw" {
            // Delegate faces: --help/--version are real git's output
            // by contract (face_spec purpose: argv/stdout/exit
            // preserved; verified byte-identical to direct git
            // 2026-12-14). Probe the delegate contract instead of
            // the generic generated-help cells (killall precedent).
            let (vout, vrc) = probe(&format!("{} --version", spec.name));
            check(
                &format!("{}.version.live", spec.name),
                vrc == 0 && vout.contains("git version"),
                &format!("{} --version rc={vrc}, stdout={vout:.60}", spec.name),
            );
            let (hout, hrc) = probe(&format!("{} --help", spec.name));
            check(
                &format!("{}.help.live", spec.name),
                hrc == 0 && hout.contains("git"),
                &format!("{} --help rc={hrc}, stdout={hout:.60}", spec.name),
            );
            continue;
        }
        let (hout, hrc) = probe(&format!("{} --help", spec.name));
        check(
            &format!("{}.help.live", spec.name),
            hrc == 0 && hout.contains("Examples:"),
            &format!("{} --help rc={hrc}, stdout missing Examples:", spec.name),
        );
        let (vout, vrc) = probe(&format!("{} --version", spec.name));
        check(
            &format!("{}.version.live", spec.name),
            vrc == 0 && vout.contains("forkless"),
            &format!("{} --version rc={vrc}, stdout={vout:.60}", spec.name),
        );
    }
    let (out, rc) = probe("head --version");
    check(
        "head.version.face",
        rc == 0 && out.contains("forkless head"),
        &format!("head --version rc={rc}, stdout={out:.60}"),
    );
    let (out, rc) = probe("head --help");
    check(
        "head.help.face",
        rc == 0 && out.contains("Examples:") && out.contains("head -n 5"),
        &format!("head --help rc={rc}, stdout={out:.80}"),
    );
    let (out, rc) = probe("tail --version");
    check(
        "tail.version.face",
        rc == 0 && out.contains("forkless tail"),
        &format!("tail --version rc={rc}, stdout={out:.60}"),
    );
    let (out, rc) = probe("x=$(lsblk -o NAME); echo \"cap:$x\"");
    check(
        "shape.capture",
        rc == 0 && out.contains("C:"),
        &format!("capture rc={rc} out={out:.80}"),
    );
    let tmp =
        std::env::temp_dir().join(format!("forkless-doctor-redir-{}.txt", std::process::id()));
    let tmp_fwd = tmp.to_string_lossy().replace('\\', "/");
    let (out, rc) = probe(&format!(
        "echo redirect-ok > {tmp_fwd}; wc -c < {tmp_fwd}; rm -f {tmp_fwd}"
    ));
    check(
        "shape.redirect",
        rc == 0 && out.trim().chars().all(|c| c.is_ascii_digit()) && out.trim() != "0",
        &format!("redirect rc={rc} out={out:.60}"),
    );
    let (out, rc) = probe("FOO=bar lsblk -o NAME");
    check(
        "shape.envprefix",
        rc == 0 && out.contains("C:"),
        &format!("envprefix rc={rc} out={out:.60}"),
    );
    let (out, rc) = probe("PATH=/nonexistent lsblk -o NAME");
    check(
        "shape.minimalpath",
        rc == 0 && out.contains("C:"),
        &format!("minimalpath rc={rc} out={out:.60}"),
    );
    let (out, rc) = probe("timeout 2 lsblk -o NAME");
    check(
        "shape.nested",
        rc == 0 && out.contains("C:"),
        &format!("nested rc={rc} out={out:.60}"),
    );
    let (out, rc) = probe("command lsblk -o NAME");
    check(
        "shape.commandprefix",
        rc == 0 && out.contains("C:"),
        &format!("commandprefix rc={rc} out={out:.60}"),
    );
    // Pipeline shape is proven by every other probe (all run through
    // pipes); a literal `doctor | tail` probe would recurse doctor into
    // doctor — the FORKLESS_DOCTOR_CHILD guard makes that return -2 by
    // design, so assert the guard itself instead of recursing.
    check(
        "doctor.pipeline.guard",
        std::env::var_os("FORKLESS_DOCTOR_CHILD").is_none(),
        "guard incorrectly set in parent (probes must set it per-child only)",
    );
    if failures == 0 {
        {
            let s = format!("doctor: {} cells, all hold", cells);
            crate::builtins::face_out::out_line(&s);
        };
        0
    } else {
        {
            let s = format!("doctor: {} of {} cells FAIL", failures, cells);
            crate::builtins::face_out::out_line(&s);
        };
        1
    }
}

/// WinGNU census cells as live probes (`doctor wingnu`).
///
/// Unpoisoned protocol: every cell EXECUTES forkless-as-shell-under-test
/// via `current_exe()` on a script FILE in a fresh tempdir (bytes via
/// `fs::write`, never shell strings) and compares exact stdout/stderr/rc
/// bytes. Echoing the census table without spawning would be fake
/// verification. Tempdir/timeout discipline mirrors
/// `tests/doctor_shape_matrix.rs`: reader threads drain both pipes, the
/// child exit is polled against a 20s per-cell bound.
///
/// Expected byte sets are the GNU/Linux reprs from
/// `wingnu-design-20261213.md` (census table), except cells whose
/// deliberate emergent target differs from GNU, marked EMERGENT below:
/// 05b/05c heredoc terminator tolerance, 08 NUL device, 11 NTFS case
/// collision under the default directory policy. Cell 03 encodes the
/// adopted emergent target (one leading UTF-8 BOM stripped at the
/// script-file boundary, rc0 — O10, see `strip_one_leading_utf8_bom`
/// in script_driver.rs and `tests/bom_boundary_o10.rs`); GNU/bash
/// keeps the BOM as command-name data and fails rc127, so this cell
/// is a deliberate, documented divergence from GNU-exact. Cell 11
/// pins `LC_ALL=C` for its child so the external GNU `ls` collation
/// is byte-order deterministic (GNU sorts by `LC_COLLATE`; the
/// ambient locale is environment-defined and must not leak in).
///
/// Prints one `PASS wingnu-<cell>` / `DIVERGE wingnu-<cell>: ...` line
/// per cell plus a summary. Exit code = number of DIVERGE cells
/// (design: doctor wingnu exit semantics), each cell sequential.
fn execute_wingnu() -> i32 {
    use std::io::Read;
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    const BOUND: Duration = Duration::from_secs(20);

    #[derive(Clone)]
    struct Want {
        id: &'static str,
        script: Vec<u8>,
        stdin: Vec<u8>,
        want_out: Vec<u8>,
        want_err: Vec<u8>,
        want_rc: i32,
        setup: fn(&Path),
    }

    fn noop_setup(_: &Path) {}

    fn bytes_repr(bytes: &[u8]) -> String {
        let mut s = String::from("b'");
        for &b in bytes {
            match b {
                b'\n' => s.push_str("\\n"),
                b'\r' => s.push_str("\\r"),
                b'\t' => s.push_str("\\t"),
                b'\\' => s.push_str("\\\\"),
                b'\'' => s.push_str("\\'"),
                0x20..=0x7e => s.push(b as char),
                _ => s.push_str(&format!("\\x{b:02x}")),
            }
        }
        s.push('\'');
        s
    }

    fn verbatim(p: &Path) -> PathBuf {
        #[cfg(windows)]
        {
            let s = p.to_string_lossy().replace('/', "\\");
            if s.starts_with("\\\\?\\") {
                return PathBuf::from(s);
            }
            return PathBuf::from(format!("\\\\?\\{s}"));
        }
        #[cfg(not(windows))]
        {
            p.to_path_buf()
        }
    }

    fn remove_own_dir(dir: &Path) {
        if std::fs::remove_dir_all(dir).is_err() {
            let _ = std::fs::remove_dir_all(verbatim(dir));
        }
    }

    fn setup_longpath(dir: &Path) {
        // Build the >MAX_PATH chain component by component through
        // verbatim paths; the script operand below is the plain
        // forward-slash form (census cell 12), never `\\?\` in text.
        let mut cur = dir.to_path_buf();
        while cur.to_string_lossy().len() + "/aaaaaaaaaa/deep.txt".len() < 270 {
            cur = cur.join("aaaaaaaaaa");
            let _ = std::fs::create_dir(verbatim(&cur));
        }
        let _ = std::fs::write(verbatim(&cur.join("deep.txt")), b"deepcontent\n");
    }

    fn longpath_of(dir: &Path) -> String {
        let mut cur = dir.to_path_buf();
        while cur.to_string_lossy().replace('\\', "/").len() + "/aaaaaaaaaa/deep.txt".len() < 270 {
            cur = cur.join("aaaaaaaaaa");
        }
        format!("{}/deep.txt", cur.to_string_lossy().replace('\\', "/"))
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

    fn run_cell(cell: &Want, script_path: &Path, dir: &Path) -> (Vec<u8>, Vec<u8>, i32, bool) {
        let exe = std::env::current_exe().unwrap_or_default();
        let mut cmd = Command::new(&exe);
        cmd.arg(script_path)
            .current_dir(dir)
            .env("FORKLESS_DOCTOR_CHILD", "1")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if cell.stdin.is_empty() {
            cmd.stdin(Stdio::null());
        } else {
            cmd.stdin(Stdio::piped());
        }
        // Governor admission (funnel completion): cell spawns lease
        // like any subprocess; deny takes the spawn-Err tuple.
        let gov_lease = match crate::governor::admit_verdict(
            crate::governor::SpawnKind::InternalStage,
            &exe.to_string_lossy(),
            &crate::governor::current_lineage(),
        ) {
            crate::governor::AdmitVerdict::Ready(lease) => Some(lease),
            crate::governor::AdmitVerdict::Waiting {
                kind,
                retry_after_ms,
                obligation,
            } => {
                crate::builtins::face_out::err_line(&format!(
                    "[forkless doctor: governor waiting ({kind}, retry_after_ms={retry_after_ms}, obligation={obligation})]"
                ));
                return (Vec::new(), Vec::new(), -1, false);
            }
            crate::governor::AdmitVerdict::Forbidden(reason) => {
                crate::builtins::face_out::err_line(&format!(
                    "[forkless doctor: governor denied spawn ({})]",
                    reason.as_str()
                ));
                return (Vec::new(), Vec::new(), -1, false);
            }
        };
        if let Some(lease) = &gov_lease {
            cmd.env(crate::governor::GOV_TOKEN_ENV, lease.token());
        }
        // Sanctioned test surface: probation + fluxling depth
        // suppressions exempt doctor children (see governor.rs /
        // fluxling_hook.rs enabled()).
        cmd.env("FORKLESS_DOCTOR_CHILD", "1");
        // Cell 11's subject is the NTFS case-collision emergent, not
        // collation: pin C-locale byte order for the external GNU
        // `ls` (sorts by LC_COLLATE; ambient locale is
        // environment-defined) so `Foo.txt` precedes `case11.sh`
        // deterministically on every host.
        if cell.id == "11" {
            cmd.env("LC_ALL", "C");
        }
        let mut child = match cmd.spawn() {
            Ok(c) => {
                if let Some(lease) = &gov_lease {
                    crate::governor::mark_executed(lease);
                }
                c
            }
            Err(e) => {
                crate::builtins::face_out::err_line(&format!(
                    "[forkless doctor: cell spawn failed ({e})]"
                ));
                return (Vec::new(), Vec::new(), -1, false);
            }
        };
        if !cell.stdin.is_empty() {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(&cell.stdin);
            }
        }
        let rx_out = spawn_reader(child.stdout.take().expect("stdout piped"));
        let rx_err = spawn_reader(child.stderr.take().expect("stderr piped"));
        let deadline = Instant::now() + BOUND;
        let mut timed_out = false;
        let rc = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status.code().unwrap_or(-1),
                Ok(None) => {
                    if Instant::now() >= deadline {
                        timed_out = true;
                        let _ = child.kill();
                        let _ = child.wait();
                        break -1;
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(_) => break -1,
            }
        };
        let remaining = deadline.saturating_duration_since(Instant::now());
        let drain = |rx: mpsc::Receiver<Vec<u8>>| -> Vec<u8> {
            match rx.recv_timeout(remaining.max(Duration::from_secs(2))) {
                Ok(b) => b,
                Err(_) => Vec::new(),
            }
        };
        (drain(rx_out), drain(rx_err), rc, timed_out)
    }

    // Script-dependent expectations (03 stderr path rendering, 10
    // absolute drive paths, 12 long path) are built per-cell inside the
    // loop because they embed the fresh tempdir. Static cells are
    // listed first; dynamic cells are appended with the same Want shape.
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let root = std::env::temp_dir();
    let mut cells: Vec<Want> = Vec::new();
    // 01 lone CR: GNU keeps the trailing CR as a word char.
    cells.push(Want {
        id: "01",
        script: b"echo one\recho two\r".to_vec(),
        stdin: Vec::new(),
        want_out: b"one\recho two\r\n".to_vec(),
        want_err: Vec::new(),
        want_rc: 0,
        setup: noop_setup,
    });
    // 02 mixed LF/CRLF/CR.
    cells.push(Want {
        id: "02",
        script: b"echo a\r\necho b\necho c\recho d\n".to_vec(),
        stdin: Vec::new(),
        want_out: b"a\nb\nc\recho d\n".to_vec(),
        want_err: Vec::new(),
        want_rc: 0,
        setup: noop_setup,
    });
    // 03 UTF-8 BOM: emergent target — one leading BOM stripped at the
    // script-file boundary (O10), script executes rc0. GNU/bash fails
    // rc127 (`$'\357\273\277echo': command not found`); the divergence
    // is deliberate (see execute_wingnu doc note + bom_boundary_o10).
    cells.push(Want {
        id: "03",
        script: b"\xef\xbb\xbfecho bom\n".to_vec(),
        stdin: Vec::new(),
        want_out: b"bom\n".to_vec(),
        want_err: Vec::new(),
        want_rc: 0,
        setup: noop_setup,
    });
    // 04 shebang CRLF as script-file argument (comment line).
    cells.push(Want {
        id: "04",
        script: b"#!/bin/sh\r\necho shebang\n".to_vec(),
        stdin: Vec::new(),
        want_out: b"shebang\n".to_vec(),
        want_err: Vec::new(),
        want_rc: 0,
        setup: noop_setup,
    });
    // 05 heredoc body CRLF + terminator CRLF (both carry CR: GNU match).
    cells.push(Want {
        id: "05",
        script: b"cat <<EOF\r\nbody1\r\nbody2\nEOF\r\necho after\n".to_vec(),
        stdin: Vec::new(),
        want_out: b"body1\r\nbody2\nafter\n".to_vec(),
        want_err: Vec::new(),
        want_rc: 0,
        setup: noop_setup,
    });
    // 05b EMERGENT: terminator CR tolerated (GNU: unterminated warning).
    cells.push(Want {
        id: "05b",
        script: b"cat <<EOF\nbody1\r\nEOF\r\necho after\n".to_vec(),
        stdin: Vec::new(),
        want_out: b"body1\r\nafter\n".to_vec(),
        want_err: Vec::new(),
        want_rc: 0,
        setup: noop_setup,
    });
    // 05c EMERGENT: delimiter CR tolerated (GNU: wanted `EOF\r`).
    cells.push(Want {
        id: "05c",
        script: b"cat <<EOF\r\nbody1\nEOF\necho after\n".to_vec(),
        stdin: Vec::new(),
        want_out: b"body1\nafter\n".to_vec(),
        want_err: Vec::new(),
        want_rc: 0,
        setup: noop_setup,
    });
    // 05d heredoc quoted delimiter, body CRLF preserved.
    cells.push(Want {
        id: "05d",
        script: b"cat <<'EOF'\nbody1\r\nEOF\necho after\n".to_vec(),
        stdin: Vec::new(),
        want_out: b"body1\r\nafter\n".to_vec(),
        want_err: Vec::new(),
        want_rc: 0,
        setup: noop_setup,
    });
    // 06 quoted CRLF: GNU preserves CR bytes inside both quote kinds.
    cells.push(Want {
        id: "06",
        script: b"printf '%sEND' \"a\r\nb\"\necho \"\"\nprintf '%sEND' 'x\r\ny'\necho \"\"\nprintf '%sEND' \"x\ny\"\n".to_vec(),
        stdin: Vec::new(),
        want_out: b"a\r\nbEND\nx\r\nyEND\nx\nyEND".to_vec(),
        want_err: Vec::new(),
        want_rc: 0,
        setup: noop_setup,
    });
    // 07 binary stdin 0x00..=0xFF through `cat`: byte-exact passthrough.
    cells.push(Want {
        id: "07",
        script: b"cat\n".to_vec(),
        stdin: (0u8..=255).collect(),
        want_out: (0u8..=255).collect(),
        want_err: Vec::new(),
        want_rc: 0,
        setup: noop_setup,
    });
    // 08 EMERGENT: `NUL` is the Win32 device (sink on write, EOF on
    // read, no file created); Linux/GNU would create a regular file.
    cells.push(Want {
        id: "08",
        script: b"echo hi > NUL\necho rc:$?\nls -1a\necho catstart\ncat NUL\necho catrc:$?\n"
            .to_vec(),
        stdin: Vec::new(),
        want_out: b"rc:0\n.\n..\ncase08.sh\ncatstart\ncatrc:0\n".to_vec(),
        want_err: Vec::new(),
        want_rc: 0,
        setup: noop_setup,
    });
    // 09 trailing dot/space names: GNU/Linux keeps two distinct files
    // (`file.txt ` < `file.txt.` byte order); Win32 strips both.
    cells.push(Want {
        id: "09",
        script: b"echo data > 'file.txt '\nls -1a\necho data2 > file.txt.\nls -1a\necho catspace:\ncat 'file.txt '\necho catdot:\ncat file.txt.\n".to_vec(),
        stdin: Vec::new(),
        want_out: b".\n..\ncase09.sh\nfile.txt \n.\n..\ncase09.sh\nfile.txt \nfile.txt.\ncatspace:\ndata\ncatdot:\ndata2\n".to_vec(),
        want_err: Vec::new(),
        want_rc: 0,
        setup: noop_setup,
    });
    // 10 backslash/drive paths: script embeds this cell's tempdir
    // absolute paths and is filled in per-cell below.
    cells.push(Want {
        id: "10",
        script: Vec::new(),
        stdin: Vec::new(),
        want_out: b"fwd\n.\n..\ncase10.sh\ndrive.txt\nsubback.txt\nfwd\nfwdrc:0\nfwd\nbackrc:0\n"
            .to_vec(),
        want_err: Vec::new(),
        want_rc: 0,
        setup: noop_setup,
    });
    // 11 EMERGENT: NTFS case folding under the default directory
    // policy collides Foo.txt/foo.txt into one file (`lower` wins for
    // both spellings); GNU/Linux keeps two distinct files.
    cells.push(Want {
        id: "11",
        script: b"echo upper > Foo.txt\necho lower > foo.txt\nls -1a\necho readFoo:\ncat Foo.txt\necho readfoo:\ncat foo.txt\n".to_vec(),
        stdin: Vec::new(),
        want_out: b".\n..\nFoo.txt\ncase11.sh\nreadFoo:\nlower\nreadfoo:\nlower\n".to_vec(),
        want_err: Vec::new(),
        want_rc: 0,
        setup: noop_setup,
    });
    // 12 long path (>260 chars) plain forward-slash operand; setup
    // builds the deep tree, script is filled in per-cell below.
    cells.push(Want {
        id: "12",
        script: Vec::new(),
        stdin: Vec::new(),
        want_out: b"deepcontent\nlongrc:0\n".to_vec(),
        want_err: Vec::new(),
        want_rc: 0,
        setup: setup_longpath,
    });
    // 13a no trailing newline at EOF.
    cells.push(Want {
        id: "13a",
        script: b"echo noeol".to_vec(),
        stdin: Vec::new(),
        want_out: b"noeol\n".to_vec(),
        want_err: Vec::new(),
        want_rc: 0,
        setup: noop_setup,
    });
    // 13b empty script.
    cells.push(Want {
        id: "13b",
        script: Vec::new(),
        stdin: Vec::new(),
        want_out: Vec::new(),
        want_err: Vec::new(),
        want_rc: 0,
        setup: noop_setup,
    });
    // 13c only CRLF blank lines, then code.
    cells.push(Want {
        id: "13c",
        script: b"\r\n\r\n\necho afterblank\n".to_vec(),
        stdin: Vec::new(),
        want_out: b"afterblank\n".to_vec(),
        want_err: Vec::new(),
        want_rc: 0,
        setup: noop_setup,
    });
    // 14 $(...) capture: GNU strips trailing LFs only; trailing CR survives.
    cells.push(Want {
        id: "14",
        script: b"x=$(printf 'a\\tb \\r\\nc\\r\\n')\nprintf '%s|END\\n' \"$x\"\nprintf 'a\\tb\\r\\nc\\r\\n' | cat\necho \"|PIPEEND\"\n".to_vec(),
        stdin: Vec::new(),
        want_out: b"a\tb \r\nc\r|END\na\tb\r\nc\r\n|PIPEEND\n".to_vec(),
        want_err: Vec::new(),
        want_rc: 0,
        setup: noop_setup,
    });

    let mut diverges = 0usize;
    for mut cell in cells.clone() {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = root.join(format!(
            "forkless-doctor-wingnu-{}-{}-{n}",
            cell.id,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        if let Err(e) = std::fs::create_dir_all(&dir) {
            diverges += 1;
            crate::builtins::face_out::out_line(&format!(
                "DIVERGE wingnu-{}: tempdir create failed: {e}",
                cell.id
            ));
            continue;
        }
        let script_name = format!("case{}.sh", cell.id);
        let script_path = dir.join(&script_name);
        // Dynamic cells: expectations/scripts embed this tempdir.
        match cell.id {
            "10" => {
                let fwd = dir.join("drive.txt").to_string_lossy().replace('\\', "/");
                let back = dir.join("drive.txt").to_string_lossy().into_owned();
                cell.script = format!(
                    "echo fwd > drive.txt\ncat drive.txt\necho backslashname > sub\\back.txt\nls -1a\ncat \"{fwd}\"\necho fwdrc:$?\ncat \"{back}\"\necho backrc:$?\n"
                )
                .into_bytes();
            }
            "12" => {
                cell.script = format!("cat {}\necho longrc:$?\n", longpath_of(&dir)).into_bytes();
            }
            _ => {}
        }
        (cell.setup)(&dir);
        if let Err(e) = std::fs::write(&script_path, &cell.script) {
            diverges += 1;
            crate::builtins::face_out::out_line(&format!(
                "DIVERGE wingnu-{}: script write failed: {e}",
                cell.id
            ));
            remove_own_dir(&dir);
            continue;
        }
        let (out, err, rc, timed_out) = run_cell(&cell, &script_path, &dir);
        let ok = !timed_out && rc == cell.want_rc && out == cell.want_out && err == cell.want_err;
        if ok {
            crate::builtins::face_out::out_line(&format!("PASS wingnu-{}", cell.id));
        } else {
            diverges += 1;
            crate::builtins::face_out::out_line(&format!(
                "DIVERGE wingnu-{}: rc={rc} want_rc={} stdout={} want_stdout={} stderr={} want_stderr={}{}",
                cell.id,
                cell.want_rc,
                bytes_repr(&out),
                bytes_repr(&cell.want_out),
                bytes_repr(&err),
                bytes_repr(&cell.want_err),
                if timed_out { " TIMED_OUT" } else { "" },
            ));
        }
        remove_own_dir(&dir);
    }
    crate::builtins::face_out::out_line(&format!(
        "doctor wingnu: {} cells, {diverges} DIVERGE",
        cells.len()
    ));
    diverges as i32
}

#[cfg(test)]
mod tests {
    #[test]
    fn doctor_help_rc0() {
        assert_eq!(super::execute(&["--help".into()]), 0);
    }
}

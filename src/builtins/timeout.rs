//! `timeout` builtin-compatible command (forkless LLM-labelled face).
//!
//! GNU coreutils `timeout` semantics: run COMMAND with a duration bound;
//! exit 124 when the bound expires (128+sig for a signal death unless
//! --preserve-status), 126/127 when the command cannot be run. forkless
//! adds one stderr marker on kill so an agent never mistakes a
//! timeout-kill for silent truncation:
//!   [forkless timeout: killed after Ns (SIGTERM); output above is
//!    complete as captured]
//!
//! This is an emulated-external face (like `sleep`): GNU bash has no
//! timeout builtin (no builtins/timeout.def); the in-process face owns
//! simple commands and stands down to the real spawn for complex ones.

use std::io;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub struct Opts {
    pub kill_after: Option<Duration>,
    pub verbose: bool,
    pub preserve: bool,
    pub dur: Duration,
    pub cmd: Vec<String>,
}

pub fn parse(args: &[String]) -> Result<Opts, (i32, String)> {
    let mut kill_after = None;
    let mut verbose = false;
    let mut preserve = false;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        match a.as_str() {
            "-k" | "--kill-after" => {
                let Some(v) = args.get(i + 1) else {
                    return Err((
                        125,
                        "timeout: option '--kill-after' requires an argument\n".into(),
                    ));
                };
                kill_after = Some(
                    parse_dur(v)
                        .ok_or_else(|| (125, format!("timeout: invalid time interval '{v}'\n")))?,
                );
                i += 2;
            }
            "-s" | "--signal" => {
                // Signal selection is parsed for CLI compatibility; the
                // Windows face kills with TerminateProcess either way
                // (the marker names SIGTERM as the logical signal).
                i += 2;
            }
            "-v" | "--verbose" => {
                verbose = true;
                i += 1;
            }
            "--preserve-status" => {
                preserve = true;
                i += 1;
            }
            "--foreground" => i += 1,
            "--help" => {
                return Err((
                    0,
                    "Usage: timeout [-k K] [-s SIG] [-v] [--preserve-status] DURATION COMMAND...\n"
                        .into(),
                ))
            }
            "--version" => {
                return Err((0, "forkless timeout (LLM-labelled GNU-compatible)\n".into()))
            }
            _ if a.starts_with("-") && a != "-" => {
                return Err((125, format!("timeout: unknown option '{a}'\n")));
            }
            _ => break,
        }
    }
    let Some(dur_s) = args.get(i) else {
        return Err((125, "timeout: missing operand\n".into()));
    };
    let dur = parse_dur(dur_s)
        .ok_or_else(|| (125, format!("timeout: invalid time interval '{dur_s}'\n")))?;
    Ok(Opts {
        kill_after,
        verbose,
        preserve,
        dur,
        cmd: args[i + 1..].to_vec(),
    })
}

pub fn parse_dur(s: &str) -> Option<Duration> {
    let (num, mult) = match s.chars().last()? {
        's' => (&s[..s.len() - 1], 1.0),
        'm' => (&s[..s.len() - 1], 60.0),
        'h' => (&s[..s.len() - 1], 3600.0),
        'd' => (&s[..s.len() - 1], 86400.0),
        _ => (s, 1.0),
    };
    let v: f64 = num.parse().ok()?;
    (v >= 0.0 && v.is_finite()).then_some(Duration::from_secs_f64(v * mult))
}

/// Execute with stdout/stderr inherited (the dispatch face wires the
/// shell's own streams). Returns the GNU timeout exit contract.
pub fn execute(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help") {
        print!(
            "{}",
            crate::builtins::face_spec::help_text(
                crate::builtins::face_spec::by_name("timeout").unwrap()
            )
        );
        return 0;
    }
    if args.iter().any(|a| a == "--version") {
        print!(
            "{}",
            crate::builtins::face_spec::version_text(
                crate::builtins::face_spec::by_name("timeout").unwrap()
            )
        );
        return 0;
    }
    let opts = match parse(args) {
        Ok(o) => o,
        Err((code, msg)) => {
            // Help/version (rc 0) goes to STDOUT (GNU convention, house
            // pattern from uname); usage errors stay on stderr.
            if code == 0 {
                {
                    let s = format!("{msg}");
                    crate::builtins::face_out::out_str(&s);
                };
            } else {
                crate::builtins::face_out::err_str(&format!("{msg}"));
            }
            return code;
        }
    };
    if opts.cmd.is_empty() {
        crate::builtins::face_out::err_str(&format!("timeout: missing command\n"));
        return 125;
    }
    // Spawn the child THROUGH this forkless binary so shell faces
    // (lsblk/head/...) dispatch in-process instead of 127ing on PATH
    // resolution, and so the whole tree stays killable via the child.
    let mut child_cmd = {
        // Same resolution as the trap-exec spawn: under
        // `cargo test --lib` current_exe() is the libtest binary,
        // which exits 101 on `-c` instead of running the command
        // (pre-existing missing_command_is_127_face failure). The
        // helpers return None outside test layouts, so production
        // behaviour is unchanged.
        let selfexe = crate::executor::test_rubash_binary_from_env()
            .or_else(crate::executor::test_rubash_binary_from_current_exe)
            .or_else(|| std::env::current_exe().ok())
            .unwrap_or_default();
        let joined = opts
            .cmd
            .iter()
            .map(|a| {
                if a.is_empty() {
                    "''".to_string()
                } else if a
                    .chars()
                    .any(|c| c.is_whitespace() || matches!(c, '\'' | '"' | '\\' | '$' | '`'))
                {
                    format!("'{}'", a.replace('\'', "'\\''"))
                } else {
                    a.clone()
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        let mut c = Command::new(selfexe);
        c.arg("-c").arg(joined);
        c
    };
    // Mirror stdin (pipeline/comsub string carrier staged in env by the
    // executor) must feed the child: Stdio::inherit() reads the process
    // stdin, which is empty in those contexts, silently starving the
    // command (2026-12-13 pipeline-timeout shape-matrix failure).
    let staged_mirror = crate::executor::take_stdin_mirror();
    let mirror_input: Option<Vec<u8>> =
        staged_mirror.clone().filter(|b| !b.is_empty()).or_else(|| {
            std::env::var(crate::executor::FUNCTION_STDIN)
                .ok()
                .filter(|s| !s.is_empty())
                .map(|s| {
                    let off: usize = std::env::var(crate::executor::FUNCTION_STDIN_OFFSET)
                        .ok()
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(0);
                    s.as_bytes().get(off..).unwrap_or(&[]).to_vec()
                })
        });
    // When a capture/mirror context is active, child stdio must be
    // pumped through face_out: the in-memory capture cannot be
    // inherited by a subprocess, so inherited stdio would escape the
    // capture entirely (2026-12-13 capture-timeout shape failure).
    let pump_stdio = staged_mirror.is_some()
        || mirror_input.is_some()
        || crate::executor::stdout_capture_active();
    // Governor admission (funnel completion): the self-reentry
    // child leases like any internal stage; deny fails closed (126).
    let gov_lease = match crate::governor::admit_verdict(
        crate::governor::SpawnKind::InternalStage,
        &child_cmd.get_program().to_string_lossy(),
        &crate::governor::current_lineage(),
    ) {
        crate::governor::AdmitVerdict::Ready(lease) => Some(lease),
        crate::governor::AdmitVerdict::Waiting { .. } => {
            crate::builtins::face_out::err_str("timeout: governor waiting (pacemaker-bucket)\n");
            return 126;
        }
        crate::governor::AdmitVerdict::Forbidden(reason) => {
            crate::builtins::face_out::err_str(&format!(
                "timeout: governor denied spawn ({})\n",
                reason.as_str()
            ));
            return 126;
        }
    };
    if let Some(lease) = &gov_lease {
        child_cmd.env(crate::governor::GOV_TOKEN_ENV, lease.token());
    }
    let mut child = match child_cmd
        .stdin(if mirror_input.is_some() {
            Stdio::piped()
        } else {
            Stdio::inherit()
        })
        .stdout(if pump_stdio {
            Stdio::piped()
        } else {
            Stdio::inherit()
        })
        .stderr(if pump_stdio {
            Stdio::piped()
        } else {
            Stdio::inherit()
        })
        .spawn()
    {
        Ok(c) => {
            if let Some(lease) = &gov_lease {
                crate::governor::mark_executed(lease);
            }
            c
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            eprint!(
                "timeout: failed to run command '{}': No such file or directory\n",
                opts.cmd[0]
            );
            return 127;
        }
        Err(e) => {
            crate::builtins::face_out::err_str(&format!(
                "timeout: failed to run command '{}': {e}\n",
                opts.cmd[0]
            ));
            return 126;
        }
    };
    if let Some(bytes) = &mirror_input {
        if let Some(mut stdin) = child.stdin.take() {
            use std::io::Write;
            let _ = stdin.write_all(bytes);
            // drop closes the pipe so the reader sees EOF after payload
        }
    }
    // Pump child stdout/stderr through channel reader threads into
    // THIS thread, which forwards into the capture-aware writers:
    // the capture is thread-local, so helper threads writing directly
    // would escape comsub/pipeline capture (2026-12-13 shape failure).
    let (pump_tx, pump_rx) = std::sync::mpsc::channel::<(bool, Vec<u8>)>();
    let mut pump_join: Vec<std::thread::JoinHandle<()>> = Vec::new();
    if pump_stdio {
        if let Some(mut so) = child.stdout.take() {
            let tx = pump_tx.clone();
            pump_join.push(std::thread::spawn(move || {
                use std::io::Read;
                let mut buf = [0u8; 8192];
                loop {
                    match so.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            let _ = tx.send((true, buf[..n].to_vec()));
                        }
                    }
                }
            }));
        }
        if let Some(mut se) = child.stderr.take() {
            let tx = pump_tx.clone();
            pump_join.push(std::thread::spawn(move || {
                use std::io::Read;
                let mut buf = [0u8; 8192];
                loop {
                    match se.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            let _ = tx.send((false, buf[..n].to_vec()));
                        }
                    }
                }
            }));
        }
    }
    let mut drain_pumps = |rx: &std::sync::mpsc::Receiver<(bool, Vec<u8>)>| loop {
        match rx.try_recv() {
            Ok((true, bytes)) => {
                let _ = crate::executor::write_global_stdout(&bytes);
            }
            Ok((false, bytes)) => {
                let _ = crate::executor::write_global_stderr(&bytes);
            }
            Err(_) => break,
        }
    };
    let start = Instant::now();
    let deadline = if opts.dur.as_secs_f64() > 0.0 {
        Some(start + opts.dur)
    } else {
        None
    };
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                for h in pump_join {
                    let _ = h.join();
                }
                drain_pumps(&pump_rx);
                return status.code().unwrap_or_else(|| {
                    if opts.preserve {
                        status.code().unwrap_or(0)
                    } else {
                        128
                    }
                });
            }
            Ok(None) => {
                if let Some(d) = deadline {
                    if Instant::now() >= d {
                        // Kill the whole tree, not just the direct
                        // child: grandchildren holding the pumped
                        // pipes would otherwise survive the direct
                        // kill, stall the pump joins below, and
                        // outlive this shell (same orphan shape as
                        // the 2026-12-14 settle-reap incident).
                        crate::settle::kill_descendant_tree(child.id());
                        let _ = child.kill();
                        let _ = child.wait();
                        for h in pump_join {
                            let _ = h.join();
                        }
                        drain_pumps(&pump_rx);
                        let used = start.elapsed().as_secs_f64();
                        crate::builtins::face_out::err_line(&format!(
                            "[forkless timeout: killed after {used:.1} s (SIGTERM); output above is complete as captured]"
                        ));
                        if opts.verbose {
                            crate::builtins::face_out::err_line(&format!(
                                "timeout: sending signal SIGTERM to command {}",
                                opts.cmd[0]
                            ));
                        }
                        return 124;
                    }
                }
                drain_pumps(&pump_rx);
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(e) => {
                for h in pump_join {
                    let _ = h.join();
                }
                drain_pumps(&pump_rx);
                crate::builtins::face_out::err_str(&format!("timeout: wait failed: {e}\n"));
                return 125;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_units_and_opts() {
        let o = parse(&[
            "-k".into(),
            "2".into(),
            "5s".into(),
            "echo".into(),
            "hi".into(),
        ])
        .unwrap();
        assert_eq!(o.kill_after, Some(Duration::from_secs(2)));
        assert_eq!(o.dur, Duration::from_secs(5));
        assert_eq!(o.cmd, vec!["echo".to_string(), "hi".to_string()]);
    }

    #[test]
    fn rejects_bad_duration() {
        assert!(parse(&["nope".into(), "echo".into()]).is_err());
    }

    #[test]
    fn missing_command_is_127_face() {
        assert_eq!(
            execute(&["1".into(), "definitely-not-a-real-cmd-xyz".into()]),
            127
        );
    }
}

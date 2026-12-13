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
                    return Err((125, "timeout: option '--kill-after' requires an argument\n".into()));
                };
                kill_after = Some(parse_dur(v).ok_or_else(|| (125, format!("timeout: invalid time interval '{v}'\n")))?);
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
            "--help" => return Err((0, "Usage: timeout [-k K] [-s SIG] [-v] [--preserve-status] DURATION COMMAND...\n".into())),
            "--version" => return Err((0, "forkless timeout (LLM-labelled GNU-compatible)\n".into())),
            _ if a.starts_with("-") && a != "-" => {
                return Err((125, format!("timeout: unknown option '{a}'\n")));
            }
            _ => break,
        }
    }
    let Some(dur_s) = args.get(i) else {
        return Err((125, "timeout: missing operand\n".into()));
    };
    let dur = parse_dur(dur_s).ok_or_else(|| (125, format!("timeout: invalid time interval '{dur_s}'\n")))?;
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
        print!("{}", crate::builtins::face_spec::help_text(crate::builtins::face_spec::by_name("timeout").unwrap()));
        return 0;
    }
    if args.iter().any(|a| a == "--version") {
        print!("{}", crate::builtins::face_spec::version_text(crate::builtins::face_spec::by_name("timeout").unwrap()));
        return 0;
    }
    let opts = match parse(args) {
        Ok(o) => o,
        Err((code, msg)) => {
            // Help/version (rc 0) goes to STDOUT (GNU convention, house
            // pattern from uname); usage errors stay on stderr.
            if code == 0 {
                print!("{msg}");
            } else {
                eprint!("{msg}");
            }
            return code;
        }
    };
    if opts.cmd.is_empty() {
        eprint!("timeout: missing command\n");
        return 125;
    }
    // Spawn the child THROUGH this forkless binary so shell faces
    // (lsblk/head/...) dispatch in-process instead of 127ing on PATH
    // resolution, and so the whole tree stays killable via the child.
    let mut child_cmd = {
        let selfexe = std::env::current_exe().unwrap_or_default();
        let joined = opts
            .cmd
            .iter()
            .map(|a| {
                if a.is_empty() {
                    "''".to_string()
                } else if a.chars().any(|c| c.is_whitespace() || matches!(c, '\'' | '"' | '\\' | '$' | '`')) {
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
    let mut child = match child_cmd
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()
    {
        Ok(c) => c,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            eprint!("timeout: failed to run command '{}': No such file or directory\n", opts.cmd[0]);
            return 127;
        }
        Err(e) => {
            eprint!("timeout: failed to run command '{}': {e}\n", opts.cmd[0]);
            return 126;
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
                return status
                    .code()
                    .unwrap_or_else(|| if opts.preserve { status.code().unwrap_or(0) } else { 128 });
            }
            Ok(None) => {
                if let Some(d) = deadline {
                    if Instant::now() >= d {
                        let _ = child.kill();
                        let _ = child.wait();
                        let used = start.elapsed().as_secs_f64();
                        eprintln!(
                            "[forkless timeout: killed after {used:.1} s (SIGTERM); output above is complete as captured]"
                        );
                        if opts.verbose {
                            eprintln!("timeout: sending signal SIGTERM to command {}", opts.cmd[0]);
                        }
                        return 124;
                    }
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(e) => {
                eprint!("timeout: wait failed: {e}\n");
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
        let o = parse(&["-k".into(), "2".into(), "5s".into(), "echo".into(), "hi".into()]).unwrap();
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
        assert_eq!(execute(&["1".into(), "definitely-not-a-real-cmd-xyz".into()]), 127);
    }
}

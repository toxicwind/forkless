//! `setsid` builtin-compatible command (forkless detached face).
//!
//! Windows equivalent of setsid(1): run COMMAND in a new session,
//! detached from the caller's console so the caller returns at once.
//! With --wait (or -w) the exit code propagates. One stderr marker:
//!   [forkless setsid: pid=<pid>]

use std::process::{Command, Stdio};

pub fn execute(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!(
            "{}",
            crate::builtins::face_spec::help_text(
                crate::builtins::face_spec::by_name("setsid").unwrap()
            )
        );
        return 0;
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        print!(
            "{}",
            crate::builtins::face_spec::version_text(
                crate::builtins::face_spec::by_name("setsid").unwrap()
            )
        );
        return 0;
    }
    // Parse ONLY leading setsid flags; everything after the command name
    // (or `--`) belongs to the child verbatim (`setsid sh -c ...` safe).
    let mut wait = false;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "-w" | "--wait" => {
                wait = true;
                i += 1;
            }
            "-f" | "--fork" => {
                i += 1;
            } // detached face already forks-equivalent
            "-c" | "--ctty" => {
                i += 2;
            } // consumes its argument; no ctty on Windows face
            "--" => {
                i += 1;
                break;
            }
            "-h" | "--help" => {
                {
                    let s = format!("Usage: setsid [options] <program> [arguments...]");
                    crate::builtins::face_out::out_line(&s);
                };
                {
                    let s = format!("Run a program in a new session.");
                    crate::builtins::face_out::out_line(&s);
                };
                {
                    let s =
                        format!("  -w, --wait     wait for the execution of the program to end1");
                    crate::builtins::face_out::out_line(&s);
                };
                {
                    let s = format!("  -f, --fork     always fork (no-op: detached face)");
                    crate::builtins::face_out::out_line(&s);
                };
                {
                    let s =
                        format!("  -c, --ctty     set the controlling terminal (no-op on Windows)");
                    crate::builtins::face_out::out_line(&s);
                };
                {
                    let s = format!("  -h, --help     display this help and exit");
                    crate::builtins::face_out::out_line(&s);
                };
                {
                    let s = format!("  -V, --version  output version information and exit");
                    crate::builtins::face_out::out_line(&s);
                };
                return 0;
            }
            "-V" | "--version" => {
                {
                    let s = format!("forkless setsid (LLM-labelled GNU-compatible)");
                    crate::builtins::face_out::out_line(&s);
                };
                return 0;
            }
            other if other.starts_with('-') && other.len() > 1 => {
                crate::builtins::face_out::err_line(&format!(
                    "setsid: unrecognized option '{other}'"
                ));
                crate::builtins::face_out::err_line(&format!(
                    "Try 'setsid --help' for more information."
                ));
                return 125;
            }
            _ => break,
        }
    }
    let cmd: Vec<&String> = args[i..].iter().collect();
    let Some((prog, rest)) = cmd.split_first() else {
        crate::builtins::face_out::err_line(&format!("setsid: missing command operand"));
        crate::builtins::face_out::err_line(&format!("Try 'setsid --help' for more information."));
        return 125;
    };
    let mut c = Command::new(prog.as_str());
    c.args(rest.iter().map(|s| s.as_str())).stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0000_0008 | 0x0000_0200); // DETACHED_PROCESS | NEW_PROCESS_GROUP
    }
    // Governor admission (funnel completion): deny fails closed.
    let gov_lease = match crate::governor::admit_verdict(
        crate::governor::SpawnKind::External,
        prog.as_str(),
        &crate::governor::current_lineage(),
    ) {
        crate::governor::AdmitVerdict::Ready(lease) => Some(lease),
        crate::governor::AdmitVerdict::Waiting { .. } => {
            crate::builtins::face_out::err_line(
                "[forkless setsid: governor waiting (pacemaker-bucket)]",
            );
            return 126;
        }
        crate::governor::AdmitVerdict::Forbidden(reason) => {
            crate::builtins::face_out::err_line(&format!(
                "[forkless setsid: governor denied spawn ({})]",
                reason.as_str()
            ));
            return 126;
        }
    };
    if let Some(lease) = &gov_lease {
        c.env(crate::governor::GOV_TOKEN_ENV, lease.token());
    }
    match c.spawn() {
        Ok(mut child) => {
            if let Some(lease) = &gov_lease {
                crate::governor::mark_executed(lease);
            }
            crate::builtins::face_out::err_line(&format!("[forkless setsid: pid={}]", child.id()));
            if wait {
                match child.wait() {
                    Ok(s) => s.code().unwrap_or(0),
                    Err(_) => 125,
                }
            } else {
                0
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            crate::builtins::face_out::err_line(&format!(
                "setsid: failed to run command '{prog}': No such file or directory"
            ));
            127
        }
        Err(e) => {
            crate::builtins::face_out::err_line(&format!(
                "setsid: failed to run command '{prog}': {e}"
            ));
            126
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_command_is_error() {
        assert_eq!(execute(&[]), 125);
    }

    #[test]
    fn notfound_is_127() {
        assert_eq!(execute(&["definitely-not-a-real-cmd-xyz".into()]), 127);
    }
}

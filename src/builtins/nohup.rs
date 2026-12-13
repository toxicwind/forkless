//! `nohup` builtin-compatible command (forkless detached face).
//!
//! GNU nohup contract: immune to hangups; when stdout is a terminal,
//! output appends to nohup.out. On Windows the forkless face launches
//! the command detached from the caller's console (so the caller
//! returns immediately), or waits with --foreground. One stderr marker:
//!   [forkless nohup: pid=<pid>]
//! Exit: 0 when successfully detached (or the child's code with
//! --foreground), 126/127 when the command cannot be run.

use std::fs::OpenOptions;
use std::io::IsTerminal;
use std::process::{Command, Stdio};

pub fn execute(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!(
            "{}",
            crate::builtins::face_spec::help_text(
                crate::builtins::face_spec::by_name("nohup").unwrap()
            )
        );
        return 0;
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        print!(
            "{}",
            crate::builtins::face_spec::version_text(
                crate::builtins::face_spec::by_name("nohup").unwrap()
            )
        );
        return 0;
    }
    let foreground = args.iter().any(|a| a == "--foreground");
    let cmd: Vec<&String> = args.iter().filter(|a| *a != "--foreground").collect();
    let Some((prog, rest)) = cmd.split_first() else {
        crate::builtins::face_out::err_line(&format!(
            "Usage: nohup [--foreground] COMMAND [ARG]..."
        ));
        return 125;
    };
    if *prog == "--help" {
        {
            let s = format!("Usage: nohup [--foreground] COMMAND [ARG]...");
            crate::builtins::face_out::out_line(&s);
        };
        return 0;
    }
    if *prog == "--version" {
        {
            let s = format!("forkless nohup (LLM-labelled GNU-compatible)");
            crate::builtins::face_out::out_line(&s);
        };
        return 0;
    }
    let to_file = !foreground && std::io::stdout().is_terminal();
    let mut c = Command::new(prog.as_str());
    c.args(rest.iter().map(|s| s.as_str()));
    if to_file {
        match OpenOptions::new()
            .create(true)
            .append(true)
            .open("nohup.out")
        {
            Ok(f) => {
                match f.try_clone() {
                    Ok(f2) => {
                        c.stdout(Stdio::from(f2));
                    }
                    Err(_) => {}
                }
                c.stderr(Stdio::from(f));
            }
            Err(_) => {}
        }
    }
    if !foreground {
        c.stdin(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0000_0008 | 0x0000_0200); // DETACHED_PROCESS | NEW_PROCESS_GROUP
        }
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
                "[forkless nohup: governor waiting (pacemaker-bucket)]",
            );
            return 126;
        }
        crate::governor::AdmitVerdict::Forbidden(reason) => {
            crate::builtins::face_out::err_line(&format!(
                "[forkless nohup: governor denied spawn ({})]",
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
            crate::builtins::face_out::err_line(&format!("[forkless nohup: pid={}]", child.id()));
            if foreground {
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
                "nohup: failed to run command '{prog}': No such file or directory"
            ));
            127
        }
        Err(e) => {
            crate::builtins::face_out::err_line(&format!(
                "nohup: failed to run command '{prog}': {e}"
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

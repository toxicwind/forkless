//! `setsid` builtin-compatible command (forkless detached face).
//!
//! Windows equivalent of setsid(1): run COMMAND in a new session,
//! detached from the caller's console so the caller returns at once.
//! With --wait (or -w) the exit code propagates. One stderr marker:
//!   [forkless setsid: pid=<pid>]

use std::process::{Command, Stdio};

pub fn execute(args: &[String]) -> i32 {
    let wait = args.iter().any(|a| a == "--wait" || a == "-w");
    let cmd: Vec<&String> = args.iter().filter(|a| *a != "--wait" && *a != "-w" && *a != "-c" && *a != "--ctty").collect();
    let Some((prog, rest)) = cmd.split_first() else {
        eprintln!("Usage: setsid [--wait] COMMAND [ARG]...");
        return 125;
    };
    if *prog == "--help" {
        println!("Usage: setsid [--wait] COMMAND [ARG]...");
        return 0;
    }
    if *prog == "--version" {
        println!("forkless setsid (LLM-labelled GNU-compatible)");
        return 0;
    }
    let mut c = Command::new(prog.as_str());
    c.args(rest.iter().map(|s| s.as_str())).stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0000_0008 | 0x0000_0200); // DETACHED_PROCESS | NEW_PROCESS_GROUP
    }
    match c.spawn() {
        Ok(mut child) => {
            eprintln!("[forkless setsid: pid={}]", child.id());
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
            eprintln!("setsid: failed to run command '{prog}': No such file or directory");
            127
        }
        Err(e) => {
            eprintln!("setsid: failed to run command '{prog}': {e}");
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

//! `setsid` builtin-compatible command (forkless detached face).
//!
//! Windows equivalent of setsid(1): run COMMAND in a new session,
//! detached from the caller's console so the caller returns at once.
//! With --wait (or -w) the exit code propagates. One stderr marker:
//!   [forkless setsid: pid=<pid>]

use std::process::{Command, Stdio};

pub fn execute(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{}", crate::builtins::face_spec::help_text(crate::builtins::face_spec::by_name("setsid").unwrap()));
        return 0;
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        print!("{}", crate::builtins::face_spec::version_text(crate::builtins::face_spec::by_name("setsid").unwrap()));
        return 0;
    }
    // Parse ONLY leading setsid flags; everything after the command name
    // (or `--`) belongs to the child verbatim (`setsid sh -c ...` safe).
    let mut wait = false;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "-w" | "--wait" => { wait = true; i += 1; }
            "-f" | "--fork" => { i += 1; } // detached face already forks-equivalent
            "-c" | "--ctty" => { i += 2; } // consumes its argument; no ctty on Windows face
            "--" => { i += 1; break; }
            "-h" | "--help" => {
                println!("Usage: setsid [options] <program> [arguments...]");
                println!("Run a program in a new session.");
                println!("  -w, --wait     wait for the execution of the program to end1");
                println!("  -f, --fork     always fork (no-op: detached face)");
                println!("  -c, --ctty     set the controlling terminal (no-op on Windows)");
                println!("  -h, --help     display this help and exit");
                println!("  -V, --version  output version information and exit");
                return 0;
            }
            "-V" | "--version" => {
                println!("forkless setsid (LLM-labelled GNU-compatible)");
                return 0;
            }
            other if other.starts_with('-') && other.len() > 1 => {
                eprintln!("setsid: unrecognized option '{other}'");
                eprintln!("Try 'setsid --help' for more information.");
                return 125;
            }
            _ => break,
        }
    }
    let cmd: Vec<&String> = args[i..].iter().collect();
    let Some((prog, rest)) = cmd.split_first() else {
        eprintln!("setsid: missing command operand");
        eprintln!("Try 'setsid --help' for more information.");
        return 125;
    };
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

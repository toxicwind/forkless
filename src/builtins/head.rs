//! `head` builtin-compatible command — Reflex labelled cut.
//!
//! Contract (Reflex grade/head.ts): print the first N lines exactly as
//! GNU head would, then — iff lines were dropped — one marker line:
//!   [reflex: <dropped> of <total> lines omitted]
//! Total counts newlines (wc -l semantics): a final line without a
//! trailing newline is not a line. Byte forms (-c) and multiple files
//! stand down to the external command (dispatch checks `can_builtin`).

use std::fs::File;
use std::io::{self, BufRead, BufReader, Write};

pub struct Opts {
    pub n: usize,
    pub file: Option<String>,
}

/// Parse the labelled forms: default 10, -n N, -nN, --lines=N,
/// --lines N, -NUM, then at most one file operand (`-` = stdin).
pub fn parse(args: &[String]) -> Option<Opts> {
    let mut n: Option<usize> = None;
    let mut file: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if let Some(v) = a.strip_prefix("--lines=") {
            n = Some(v.parse().ok()?);
        } else if a == "--lines" || a == "-n" {
            let v = args.get(i + 1)?;
            n = Some(v.parse().ok()?);
            i += 1;
        } else if let Some(v) = a.strip_prefix("-n") {
            if v.is_empty() {
                let v = args.get(i + 1)?;
                n = Some(v.parse().ok()?);
                i += 1;
            } else {
                n = Some(v.parse().ok()?);
            }
        } else if a.len() > 1 && a.starts_with('-') && a[1..].chars().all(|c| c.is_ascii_digit()) {
            n = Some(a[1..].parse().ok()?);
        } else if a == "-q" || a == "--quiet" || a == "--silent" || a == "-v" || a == "--verbose" {
            // accepted, no labelled-face effect
        } else if a.starts_with('-') && a != "-" {
            return None; // unsupported form: stand down to external
        } else if file.is_none() {
            file = Some(a.clone());
        } else {
            return None; // multiple files: stand down
        }
        i += 1;
    }
    Some(Opts {
        n: n.unwrap_or(10),
        file,
    })
}

pub fn can_builtin(args: &[String]) -> bool {
    // --help/--version are face-owned (generated from FaceSpec); refusing
    // them here leaked to GNU head and broke the help/version contract.
    args.iter().any(|a| a == "--help" || a == "--version") || parse(args).is_some()
}

/// Pure cut core (unit-tested): given lines, return kept lines plus the
/// marker text when lines were dropped.
pub fn cut(lines: &[String], n: usize, tail: bool) -> (Vec<String>, Option<String>) {
    let total = lines.len();
    if total <= n {
        return (lines.to_vec(), None);
    }
    let marker = format!("[reflex: {} of {} lines omitted]\n", total - n, total);
    if tail {
        (lines[total - n..].to_vec(), Some(marker))
    } else {
        (lines[..n].to_vec(), Some(marker))
    }
}

fn run(opts: &Opts) -> i32 {
    let tail = false;
    let mut reader: Box<dyn BufRead> = match &opts.file {
        Some(f) if f != "-" => match File::open(f) {
            Ok(fh) => Box::new(BufReader::new(fh)),
            Err(e) => {
                eprintln!("{}: cannot open '{}' for reading: {e}", if tail { "tail" } else { "head" }, f);
                return 1;
            }
        },
        _ => Box::new(BufReader::new(io::stdin())),
    };
    let stdout = io::stdout();
    let mut out = stdout.lock();
    // Stream: count newlines total while keeping only the needed window.
    // For head: write first n lines immediately, count the rest.
    // For tail: ring-buffer the last n lines, marker first is impossible
    // streaming — tail buffers (bounded by n lines) then prints marker+tail.
    let mut kept: Vec<String> = Vec::new();
    let mut total: usize = 0;
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {
                let complete = line.ends_with('\n');
                if complete {
                    total += 1;
                }
                if tail {
                    if opts.n > 0 {
                        kept.push(line.clone());
                        if kept.len() > opts.n {
                            kept.remove(0);
                        }
                    }
                } else if total <= opts.n {
                    kept.push(line.clone());
                }
            }
            Err(e) => {
                eprintln!("read error: {e}");
                return 1;
            }
        }
    }
    // head contract: kept lines first, marker last (iff dropped).
    for l in &kept {
        let _ = out.write_all(l.as_bytes());
    }
    if total > opts.n {
        let _ = write!(out, "[reflex: {} of {} lines omitted]\n", total - opts.n, total);
    }
    let _ = out.flush();
    0
}

pub fn execute(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{}", crate::builtins::face_spec::help_text(crate::builtins::face_spec::by_name("head").unwrap()));
        return 0;
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        print!("{}", crate::builtins::face_spec::version_text(crate::builtins::face_spec::by_name("head").unwrap()));
        return 0;
    }
    if args.iter().any(|a| a == "--help") {
        println!("Usage: head [OPTION]... [FILE]...");
        println!("Print the first 10 lines of each FILE to standard output.");
        println!("With no FILE, or when FILE is -, read standard input.");
        println!("Mandatory arguments to long options are mandatory for short options too.");
        println!("  -n, --lines=[-]NUM   print the first NUM lines instead of the first 10;");
        println!("                       with the leading '-', print all but the last");
        println!("                       NUM lines of each FILE");
        println!("      --help     display this help and exit");
        println!("      --version  output version information and exit");
        println!("Forkless note: this face implements the Reflex labelled-cut contract");
        println!("(first N lines + [reflex: D of T lines omitted] iff dropped).");
        return 0;
    }
    if args.iter().any(|a| a == "--version") {
        println!("forkless head (Reflex labelled-cut face)");
        return 0;
    }
    match parse(args) {
        Some(opts) => run(&opts),
        None => {
            eprintln!("head: unsupported form (byte count, multiple files, or bad option)");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(n: usize) -> Vec<String> {
        (1..=n).map(|i| format!("line {i}\n")).collect()
    }

    #[test]
    fn head_cut_labels_drop() {
        let (kept, marker) = cut(&lines(25), 3, false);
        assert_eq!(kept.len(), 3);
        assert_eq!(marker.as_deref(), Some("[reflex: 22 of 25 lines omitted]\n"));
    }

    #[test]
    fn no_drop_no_marker() {
        let (kept, marker) = cut(&lines(3), 10, false);
        assert_eq!(kept.len(), 3);
        assert_eq!(marker, None);
    }

    #[test]
    fn parses_forms() {
        assert_eq!(parse(&["-n".into(), "3".into()]).unwrap().n, 3);
        assert_eq!(parse(&["-n3".into()]).unwrap().n, 3);
        assert_eq!(parse(&["--lines=3".into()]).unwrap().n, 3);
        assert_eq!(parse(&["-3".into()]).unwrap().n, 3);
        assert_eq!(parse(&[]).unwrap().n, 10);
        assert!(parse(&["-c".into(), "5".into()]).is_none());
        assert!(parse(&["a".into(), "b".into()]).is_none());
    }
}

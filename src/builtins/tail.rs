//! `tail` builtin-compatible command — Reflex labelled cut, safe end.
//!
//! Contract (Reflex grade/head.ts --shim tail): marker FIRST, then the
//! last N lines exactly as GNU tail would:
//!   [reflex: <dropped> of <total> lines omitted]
//! -f/-F (follow) and byte forms (-c) stand down to the external
//! command (dispatch checks `can_builtin`).

use crate::builtins::head::{can_builtin, parse};

pub fn can_execute(args: &[String]) -> bool {
    if args.iter().any(|a| {
        a.starts_with("-f") || a.starts_with("-F") || a == "--follow" || a.starts_with("--follow")
    }) {
        return false;
    }
    can_builtin(args)
}

pub fn execute(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!(
            "{}",
            crate::builtins::face_spec::help_text(
                crate::builtins::face_spec::by_name("tail").unwrap()
            )
        );
        return 0;
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        print!(
            "{}",
            crate::builtins::face_spec::version_text(
                crate::builtins::face_spec::by_name("tail").unwrap()
            )
        );
        return 0;
    }
    if args.iter().any(|a| a == "--help") {
        {
            let s = format!("Usage: tail [OPTION]... [FILE]...");
            crate::builtins::face_out::out_line(&s);
        };
        {
            let s = format!("Print the last 10 lines of each FILE to standard output.");
            crate::builtins::face_out::out_line(&s);
        };
        {
            let s = format!("With no FILE, or when FILE is -, read standard input.");
            crate::builtins::face_out::out_line(&s);
        };
        {
            let s =
                format!("  -n, --lines=[-]NUM   output the last NUM lines instead of the last 10");
            crate::builtins::face_out::out_line(&s);
        };
        {
            let s =
                format!("  -f, --follow[=NAME]  output appended data as the file grows (external)");
            crate::builtins::face_out::out_line(&s);
        };
        {
            let s = format!("      --help     display this help and exit");
            crate::builtins::face_out::out_line(&s);
        };
        {
            let s = format!("      --version  output version information and exit");
            crate::builtins::face_out::out_line(&s);
        };
        {
            let s = format!(
                "Forkless note: Reflex labelled-cut face (marker first, then last N lines)."
            );
            crate::builtins::face_out::out_line(&s);
        };
        return 0;
    }
    if args.iter().any(|a| a == "--version") {
        {
            let s = format!("forkless tail (Reflex labelled-cut face)");
            crate::builtins::face_out::out_line(&s);
        };
        return 0;
    }
    let Some(opts) = parse(args) else {
        crate::builtins::face_out::err_line(&format!(
            "tail: unsupported form (multiple files, follow, or bad option)"
        ));
        return 1;
    };
    // transport-shim-10fail (2026-12-15): byte mode — last N bytes
    // (First) or all but the first N (AllButLast, GNU signed operand).
    // No reflex marker in byte mode. The primary dispatch gates the
    // takeover on a script resolution.
    if let Some(count) = opts.bytes {
        use std::fs::File;
        use std::io::{self, Read, Write};
        let mut reader: Box<dyn Read> = match &opts.file {
            Some(f) if f != "-" => match File::open(f) {
                Ok(fh) => Box::new(fh),
                Err(e) => {
                    crate::builtins::face_out::err_line(&format!(
                        "tail: cannot open '{}' for reading: {e}",
                        f
                    ));
                    return 1;
                }
            },
            _ => crate::builtins::head::face_stdin(),
        };
        let mut out = crate::builtins::face_out::FaceOut;
        match count {
            crate::builtins::head::ByteCount::First(keep_last) => {
                let mut ring: std::collections::VecDeque<u8> = std::collections::VecDeque::new();
                let mut buf = [0_u8; 8192];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(size) => {
                            for &byte in &buf[..size] {
                                if keep_last == 0 {
                                    break;
                                }
                                ring.push_back(byte);
                                if ring.len() > keep_last {
                                    ring.pop_front();
                                }
                            }
                        }
                        Err(e) => {
                            crate::builtins::face_out::err_line(&format!("tail: read error: {e}"));
                            return 1;
                        }
                    }
                }
                let kept: Vec<u8> = ring.into_iter().collect();
                let _ = out.write_all(&kept);
            }
            crate::builtins::head::ByteCount::AllButLast(mut skip) => {
                let mut buf = [0_u8; 8192];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(size) => {
                            let chunk = &buf[..size];
                            if skip >= chunk.len() {
                                skip -= chunk.len();
                                continue;
                            }
                            if out.write_all(&chunk[skip..]).is_err() {
                                break;
                            }
                            skip = 0;
                        }
                        Err(e) => {
                            crate::builtins::face_out::err_line(&format!("tail: read error: {e}"));
                            return 1;
                        }
                    }
                }
            }
        }
        let _ = out.flush();
        return 0;
    }
    // Reuse head's streaming runner in tail mode via the shared module:
    // head::run is private, so tail implements through cut on a bounded
    // ring here by delegating to head's public execute path is wrong
    // (head semantics). Implement tail streaming inline:
    use std::fs::File;
    use std::io::{self, BufRead, BufReader, Write};
    let mut reader: Box<dyn BufRead> = match &opts.file {
        Some(f) if f != "-" => match File::open(f) {
            Ok(fh) => Box::new(BufReader::new(fh)),
            Err(e) => {
                crate::builtins::face_out::err_line(&format!(
                    "tail: cannot open '{}' for reading: {e}",
                    f
                ));
                return 1;
            }
        },
        _ => Box::new(BufReader::new(crate::builtins::head::face_stdin())),
    };
    let mut kept: Vec<String> = Vec::new();
    let mut total: usize = 0;
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {
                if line.ends_with('\n') {
                    total += 1;
                }
                if opts.n > 0 {
                    kept.push(line.clone());
                    if kept.len() > opts.n {
                        kept.remove(0);
                    }
                }
            }
            Err(e) => {
                crate::builtins::face_out::err_line(&format!("tail: read error: {e}"));
                return 1;
            }
        }
    }
    let mut out = crate::builtins::face_out::FaceOut;
    if total > opts.n {
        let _ = write!(
            out,
            "[reflex: {} of {} lines omitted]\n",
            total - opts.n,
            total
        );
    }
    for l in &kept {
        let _ = out.write_all(l.as_bytes());
    }
    let _ = out.flush();
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builtins::head::cut;

    #[test]
    fn tail_cut_keeps_end() {
        let src: Vec<String> = (1..=25).map(|i| format!("line {i}\n")).collect();
        let (kept, marker) = cut(&src, 3, true);
        assert_eq!(kept, vec!["line 23\n", "line 24\n", "line 25\n"]);
        assert_eq!(
            marker.as_deref(),
            Some("[reflex: 22 of 25 lines omitted]\n")
        );
    }

    #[test]
    fn follow_stands_down() {
        assert!(!can_execute(&["-f".into(), "file".into()]));
        assert!(can_execute(&["-n".into(), "3".into(), "file".into()]));
    }
}

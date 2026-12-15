//! `head` builtin-compatible command — Reflex labelled cut.
//!
//! Contract (Reflex grade/head.ts): print the first N lines exactly as
//! GNU head would, then — iff lines were dropped — one marker line:
//!   [reflex: <dropped> of <total> lines omitted]
//! Total counts newlines (wc -l semantics): a final line without a
//! trailing newline is not a line. Multiple files stand down to the
//! external command (dispatch checks `can_builtin`).
//!
//! transport-shim-10fail (2026-12-15): byte forms (`-c`/`--bytes`,
//! signed operands per GNU) parse into `Opts::bytes` and run through
//! the byte paths in `run` — stream-and-stop for the positive form,
//! a hold-back ring for all-but-last. The primary dispatch gates the
//! takeover on a script resolution (native coreutils keeps the
//! external stage); this module only owns the shape.

use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Write};

/// Byte-count selection (`-c`): first N bytes, or all but the last N
/// bytes for a signed operand (GNU `head -c -N`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ByteCount {
    First(usize),
    AllButLast(usize),
}

pub struct Opts {
    pub n: usize,
    pub file: Option<String>,
    pub bytes: Option<ByteCount>,
}

fn parse_byte_operand(value: &str) -> Option<ByteCount> {
    let (negative, digits) = match value.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, value),
    };
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let count: usize = digits.parse().ok()?;
    Some(if negative {
        ByteCount::AllButLast(count)
    } else {
        ByteCount::First(count)
    })
}

/// Parse the labelled forms: default 10, -n N, -nN, --lines=N,
/// --lines N, -NUM, byte forms -c N, -cN, --bytes=N, --bytes N,
/// then at most one file operand (`-` = stdin).
pub fn parse(args: &[String]) -> Option<Opts> {
    let mut n: Option<usize> = None;
    let mut bytes: Option<ByteCount> = None;
    let mut file: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if let Some(v) = a.strip_prefix("--lines=") {
            n = Some(v.parse().ok()?);
        } else if let Some(v) = a.strip_prefix("--bytes=") {
            bytes = Some(parse_byte_operand(v)?);
        } else if a == "--lines" || a == "-n" {
            let v = args.get(i + 1)?;
            n = Some(v.parse().ok()?);
            i += 1;
        } else if a == "--bytes" || a == "-c" {
            let v = args.get(i + 1)?;
            bytes = Some(parse_byte_operand(v)?);
            i += 1;
        } else if let Some(v) = a.strip_prefix("-n") {
            if v.is_empty() {
                let v = args.get(i + 1)?;
                n = Some(v.parse().ok()?);
                i += 1;
            } else {
                n = Some(v.parse().ok()?);
            }
        } else if let Some(v) = a.strip_prefix("-c") {
            if v.is_empty() {
                let v = args.get(i + 1)?;
                bytes = Some(parse_byte_operand(v)?);
                i += 1;
            } else {
                bytes = Some(parse_byte_operand(v)?);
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
        bytes,
    })
}

pub fn can_builtin(args: &[String]) -> bool {
    // --help/--version are face-owned (generated from FaceSpec); refusing
    // them here leaked to GNU head and broke the help/version contract.
    args.iter().any(|a| a == "--help" || a == "--version") || parse(args).is_some()
}

/// transport-shim-10fail (2026-12-15): whether `args` carry a byte-count
/// option (`-c`/`--bytes` in any accepted spelling). The primary arms
/// run the byte-mode faces only for script resolutions; a native-image
/// resolution keeps declining to the external program.
pub fn args_carry_byte_count(args: &[String]) -> bool {
    parse(args).is_some_and(|opts| opts.bytes.is_some())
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

/// Streaming head for stdin: write each of the first `n` complete
/// lines as it is read and return immediately after the n-th — never
/// read toward EOF. The previous shape buffered the whole stream
/// (`yes | head -n 1` hung forever: EOF never arrives, nothing was
/// written, the producer was never reaped). GNU head likewise exits
/// after N lines without draining its input. A trailing partial line
/// at EOF is written when it falls within the limit.
fn write_first_n_stream<R: BufRead, W: Write>(reader: &mut R, out: &mut W, n: usize) -> i32 {
    if n == 0 {
        return 0;
    }
    let mut written: usize = 0;
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {
                let complete = line.ends_with('\n');
                if complete {
                    written += 1;
                    let _ = out.write_all(line.as_bytes());
                    if written >= n {
                        let _ = out.flush();
                        return 0;
                    }
                } else {
                    // Partial final line (EOF without newline): GNU
                    // head emits it when it is within the line budget.
                    if written < n {
                        let _ = out.write_all(line.as_bytes());
                    }
                    break;
                }
            }
            Err(e) => {
                crate::builtins::face_out::err_line(&format!("read error: {e}"));
                return 1;
            }
        }
    }
    let _ = out.flush();
    0
}

/// The face's stdin source (transport-shim-10fail): the executor stages
/// the command's stdin text (`<file`, heredoc, pipeline carrier) as a
/// mirror for emulated-external faces (`execute_face_with_mirror`); a
/// face reading raw process stdin starves under `<file` (the mirror
/// holds the file bytes). Nonempty mirror wins; the empty sentinel
/// (dispatch engaged, no text) falls back to the process stdin, the
/// timeout-face discipline.
pub(crate) fn face_stdin() -> Box<dyn Read> {
    if let Some(bytes) = crate::executor::take_stdin_mirror().filter(|b| !b.is_empty()) {
        Box::new(io::Cursor::new(bytes))
    } else {
        Box::new(io::stdin())
    }
}

/// Byte-mode runner (transport-shim-10fail): `First(n)` reads exactly
/// n bytes and stops (never drains an unbounded producer — P4);
/// `AllButLast(n)` holds the trailing n bytes in a ring and streams
/// what falls out, terminating at EOF like GNU. No reflex marker in
/// byte mode (the pinned transport contract: `head -c 3` prints 3
/// bytes, nothing else).
fn run_bytes(opts: &Opts, count: ByteCount) -> i32 {
    let mut reader: Box<dyn Read> = match &opts.file {
        Some(f) if f != "-" => match File::open(f) {
            Ok(fh) => Box::new(fh),
            Err(e) => {
                crate::builtins::face_out::err_line(&format!(
                    "head: cannot open '{}' for reading: {e}",
                    f
                ));
                return 1;
            }
        },
        _ => face_stdin(),
    };
    let mut out = crate::builtins::face_out::FaceOut;
    match count {
        ByteCount::First(mut remaining) => {
            let mut buf = [0_u8; 8192];
            while remaining > 0 {
                let want = remaining.min(buf.len());
                match reader.read(&mut buf[..want]) {
                    Ok(0) => break,
                    Ok(size) => {
                        if out.write_all(&buf[..size]).is_err() {
                            break;
                        }
                        remaining -= size;
                    }
                    Err(e) => {
                        crate::builtins::face_out::err_line(&format!("read error: {e}"));
                        return 1;
                    }
                }
            }
        }
        ByteCount::AllButLast(drop_last) => {
            let mut ring: std::collections::VecDeque<u8> = std::collections::VecDeque::new();
            let mut buf = [0_u8; 8192];
            'outer: loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(size) => {
                        for &byte in &buf[..size] {
                            ring.push_back(byte);
                            if ring.len() > drop_last {
                                let front = ring.pop_front().expect("ring len checked");
                                if out.write_all(&[front]).is_err() {
                                    break 'outer;
                                }
                            }
                        }
                    }
                    Err(e) => {
                        crate::builtins::face_out::err_line(&format!("read error: {e}"));
                        return 1;
                    }
                }
            }
        }
    }
    let _ = out.flush();
    0
}

fn run(opts: &Opts) -> i32 {
    let tail = false;
    if let Some(count) = opts.bytes {
        return run_bytes(opts, count);
    }
    // Stdin (pipe/stream): stream-and-stop. The reflex marker needs a
    // known total line count, which a stream cannot provide without
    // draining it — for stdin, GNU termination semantics win over the
    // marker (the marker remains exact for file operands below, whose
    // EOF is bounded).
    let stdin_stream = matches!(&opts.file, None) || opts.file.as_deref() == Some("-");
    if stdin_stream {
        let mut reader = BufReader::new(face_stdin());
        let mut out = crate::builtins::face_out::FaceOut;
        return write_first_n_stream(&mut reader, &mut out, opts.n);
    }
    let mut reader: Box<dyn BufRead> = match &opts.file {
        Some(f) if f != "-" => match File::open(f) {
            Ok(fh) => Box::new(BufReader::new(fh)),
            Err(e) => {
                crate::builtins::face_out::err_line(&format!(
                    "{}: cannot open '{}' for reading: {e}",
                    if tail { "tail" } else { "head" },
                    f
                ));
                return 1;
            }
        },
        _ => Box::new(BufReader::new(face_stdin())),
    };
    let mut out = crate::builtins::face_out::FaceOut;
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
                crate::builtins::face_out::err_line(&format!("read error: {e}"));
                return 1;
            }
        }
    }
    // head contract: kept lines first, marker last (iff dropped).
    for l in &kept {
        let _ = out.write_all(l.as_bytes());
    }
    if total > opts.n {
        let _ = write!(
            out,
            "[reflex: {} of {} lines omitted]\n",
            total - opts.n,
            total
        );
    }
    let _ = out.flush();
    0
}

pub fn execute(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!(
            "{}",
            crate::builtins::face_spec::help_text(
                crate::builtins::face_spec::by_name("head").unwrap()
            )
        );
        return 0;
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        print!(
            "{}",
            crate::builtins::face_spec::version_text(
                crate::builtins::face_spec::by_name("head").unwrap()
            )
        );
        return 0;
    }
    if args.iter().any(|a| a == "--help") {
        {
            let s = format!("Usage: head [OPTION]... [FILE]...");
            crate::builtins::face_out::out_line(&s);
        };
        {
            let s = format!("Print the first 10 lines of each FILE to standard output.");
            crate::builtins::face_out::out_line(&s);
        };
        {
            let s = format!("With no FILE, or when FILE is -, read standard input.");
            crate::builtins::face_out::out_line(&s);
        };
        {
            let s =
                format!("Mandatory arguments to long options are mandatory for short options too.");
            crate::builtins::face_out::out_line(&s);
        };
        {
            let s = format!(
                "  -n, --lines=[-]NUM   print the first NUM lines instead of the first 10;"
            );
            crate::builtins::face_out::out_line(&s);
        };
        {
            let s = format!("                       with the leading '-', print all but the last");
            crate::builtins::face_out::out_line(&s);
        };
        {
            let s = format!("                       NUM lines of each FILE");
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
            let s = format!("Forkless note: this face implements the Reflex labelled-cut contract");
            crate::builtins::face_out::out_line(&s);
        };
        {
            let s = format!("(first N lines + [reflex: D of T lines omitted] iff dropped).");
            crate::builtins::face_out::out_line(&s);
        };
        return 0;
    }
    if args.iter().any(|a| a == "--version") {
        {
            let s = format!("forkless head (Reflex labelled-cut face)");
            crate::builtins::face_out::out_line(&s);
        };
        return 0;
    }
    match parse(args) {
        Some(opts) => run(&opts),
        None => {
            crate::builtins::face_out::err_line(&format!(
                "head: unsupported form (multiple files or bad option)"
            ));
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
        assert_eq!(
            marker.as_deref(),
            Some("[reflex: 22 of 25 lines omitted]\n")
        );
    }

    #[test]
    fn no_drop_no_marker() {
        let (kept, marker) = cut(&lines(3), 10, false);
        assert_eq!(kept.len(), 3);
        assert_eq!(marker, None);
    }

    #[test]
    fn stream_stops_after_n_lines_without_draining() {
        // Regression (2026-12-13): the stdin path buffered to EOF, so
        // `yes | head -n 1` hung forever. The streaming writer must
        // return after the n-th line, consuming nothing beyond it.
        use std::io::Cursor;
        let input: String = (1..=100).map(|i| format!("line {i}\n")).collect();
        let total_bytes = input.len() as u64;
        // Raw Cursor (itself BufRead): read_line consumes exactly the
        // lines returned, so position proves early stop. BufReader
        // would read ahead into its buffer and mask consumption.
        let mut reader = Cursor::new(input.into_bytes());
        let mut out: Vec<u8> = Vec::new();
        assert_eq!(write_first_n_stream(&mut reader, &mut out, 3), 0);
        assert_eq!(String::from_utf8(out).unwrap(), "line 1\nline 2\nline 3\n");
        assert!(reader.position() < total_bytes);
        assert_eq!(reader.position(), "line 1\nline 2\nline 3\n".len() as u64);
    }

    #[test]
    fn stream_partial_final_line_and_zero() {
        use std::io::Cursor;
        let mut reader = Cursor::new(b"a\nb".to_vec());
        let mut out: Vec<u8> = Vec::new();
        assert_eq!(write_first_n_stream(&mut reader, &mut out, 5), 0);
        assert_eq!(String::from_utf8(out).unwrap(), "a\nb");
        let mut reader = Cursor::new(b"a\nb\n".to_vec());
        let mut out: Vec<u8> = Vec::new();
        assert_eq!(write_first_n_stream(&mut reader, &mut out, 0), 0);
        assert!(out.is_empty());
        assert_eq!(reader.position(), 0);
    }

    #[test]
    fn parses_forms() {
        assert_eq!(parse(&["-n".into(), "3".into()]).unwrap().n, 3);
        assert_eq!(parse(&["-n3".into()]).unwrap().n, 3);
        assert_eq!(parse(&["--lines=3".into()]).unwrap().n, 3);
        assert_eq!(parse(&["-3".into()]).unwrap().n, 3);
        assert_eq!(parse(&[]).unwrap().n, 10);
        // transport-shim-10fail: byte forms parse (signed operand =
        // all-but-last, GNU grammar).
        assert_eq!(
            parse(&["-c".into(), "5".into()]).unwrap().bytes,
            Some(ByteCount::First(5))
        );
        assert_eq!(
            parse(&["-c-5".into()]).unwrap().bytes,
            Some(ByteCount::AllButLast(5))
        );
        assert!(parse(&["a".into(), "b".into()]).is_none());
    }
}

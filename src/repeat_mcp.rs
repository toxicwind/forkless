//! repeat_mcp — repeat-to-MCP promotion (orchid rule: an operation done
//! more than 3 times stops being bash folklore and becomes an MCP call).
//!
//! Every `-c` invocation records a normalized signature into a TSV ledger
//! (best-effort, silent). `forkless orchid-mcp promote` lists signatures at
//! or over the threshold (default 3, `FORKLESS_REPEAT_THRESHOLD`) with a
//! related-MCP candidate per family (found via thresher retrieve_tools at
//! build time; re-verify with describe_tool before first use). `scan`
//! folds HISTFILE/bash history lines into the same counts. The promotion
//! is advice with exact call shapes — the agent still makes the call.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub const DEFAULT_THRESHOLD: u64 = 3;

pub use crate::repeat_mcp_catalog::{candidates, family_of, promotion_report};
pub use crate::repeat_mcp_cli::run_cli;

#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub count: u64,
    pub signature: String,
    pub last_ts: u64,
    pub sample: String,
}

pub fn ledger_path() -> PathBuf {
    if let Ok(p) = std::env::var("FORKLESS_REPEAT_LEDGER") {
        return PathBuf::from(p);
    }
    if let Ok(base) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(base)
            .join("forkless")
            .join("repeat-ledger.tsv");
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".local/share/forkless/repeat-ledger.tsv")
}

fn now_s() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn esc(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

/// Normalize argv (or a raw command line) into a stable signature: program
/// basename + first non-flag operand when it is a short word (subcommand),
/// volatile tokens (paths, numbers, long hex) collapse to `<arg>`.
pub fn signature_of(argv: &[String]) -> String {
    let mut toks: Vec<String> = argv.iter().filter(|t| !t.is_empty()).cloned().collect();
    if toks.is_empty() {
        return String::new();
    }
    let head = PathBuf::from(&toks[0])
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| toks[0].clone());
    let mut parts = vec![head];
    // keep up to two short word operands (subcommands like `pens`, `status`)
    let mut kept = 0;
    for t in toks.drain(1..) {
        if kept >= 2 {
            break;
        }
        if t.starts_with('-') {
            continue;
        }
        let w = t.trim_matches(['"', '\'', ';']);
        let word_like = !w.is_empty()
            && w.len() <= 20
            && w.chars()
                .all(|c| c.is_ascii_alphabetic() || c == '-' || c == '_');
        parts.push(if word_like {
            w.to_string()
        } else {
            "<arg>".into()
        });
        kept += 1;
    }
    parts.join(" ")
}

pub fn signature_of_line(line: &str) -> String {
    let argv: Vec<String> = shell_words(line);
    signature_of(&argv)
}

/// Public word-split for the `-c` record hook (signatures only).
pub fn signature_words(line: &str) -> Vec<String> {
    shell_words(line)
}

/// Minimal quote-aware word split (signatures only; not a lexer).
fn shell_words(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for c in line.chars() {
        match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                } else {
                    cur.push(c);
                }
            }
            None if c == '\'' || c == '"' => quote = Some(c),
            None if c.is_whitespace() => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            None if c == ';' || c == '|' || c == '&' => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                break; // first pipeline stage only
            }
            None => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

pub fn threshold() -> u64 {
    std::env::var("FORKLESS_REPEAT_THRESHOLD")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|&n| n > 0)
        .unwrap_or(DEFAULT_THRESHOLD)
}

pub fn load_ledger(path: &std::path::Path) -> BTreeMap<String, Entry> {
    let mut map = BTreeMap::new();
    let Ok(text) = std::fs::read_to_string(path) else {
        return map;
    };
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 2 {
            continue;
        }
        let Ok(count) = f[0].parse::<u64>() else {
            continue;
        };
        let e = map.entry(f[1].to_string()).or_insert_with(|| Entry {
            signature: f[1].to_string(),
            ..Default::default()
        });
        e.count = count;
        e.last_ts = f.get(2).and_then(|v| v.parse().ok()).unwrap_or(0);
        e.sample = f.get(3).unwrap_or(&"").to_string();
    }
    map
}

pub fn save_ledger(path: &std::path::Path, map: &BTreeMap<String, Entry>) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut out = String::new();
    for e in map.values() {
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\n",
            e.count,
            esc(&e.signature),
            e.last_ts,
            esc(&e.sample)
        ));
    }
    std::fs::write(path, out)
}

/// Record one invocation (argv form). Best-effort: callers ignore errors.
pub fn record(argv: &[String], sample: &str) -> std::io::Result<()> {
    let sig = signature_of(argv);
    if sig.is_empty() || sig.starts_with("orchid-mcp") {
        return Ok(());
    }
    let path = ledger_path();
    let mut map = load_ledger(&path);
    let e = map.entry(sig.clone()).or_insert_with(|| Entry {
        signature: sig,
        ..Default::default()
    });
    e.count += 1;
    e.last_ts = now_s();
    e.sample = esc(&sample.chars().take(200).collect::<String>());
    save_ledger(&path, &map)
}

pub(crate) fn json_esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

pub fn scan_lines<'a>(lines: impl Iterator<Item = &'a str>) -> BTreeMap<String, Entry> {
    let mut map: BTreeMap<String, Entry> = BTreeMap::new();
    for line in lines {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let sig = signature_of_line(line);
        if sig.is_empty() || sig.starts_with("orchid-mcp") {
            continue;
        }
        let e = map.entry(sig.clone()).or_insert_with(|| Entry {
            signature: sig,
            ..Default::default()
        });
        e.count += 1;
        e.sample = esc(&line.chars().take(200).collect::<String>());
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_groups_ssh_variants() {
        let a = signature_of(&["ssh".into(), "pens".into(), "cat /tmp/a.sh".into()]);
        let b = signature_of(&["ssh".into(), "pens".into(), "ls -l ~/x/y/z".into()]);
        assert_eq!(a, b);
        assert_eq!(a, "ssh pens <arg>");
    }

    #[test]
    fn signature_keeps_subcommands() {
        assert_eq!(
            signature_of(&["git".into(), "status".into(), "--porcelain".into()]),
            "git status"
        );
        assert_eq!(
            signature_of(&["cargo".into(), "build".into(), "--release".into()]),
            "cargo build"
        );
    }

    #[test]
    fn families_map_candidates() {
        assert_eq!(family_of("ssh pens <arg>", "ssh pens true"), "remote-exec");
        assert!(!candidates("remote-exec").is_empty());
        assert_eq!(
            family_of("sha256sum <arg>", "sha256sum ~/x/ORCHID.md"),
            "hash"
        );
    }

    #[test]
    fn scan_counts_repeats() {
        let lines = [
            "ssh pens /tmp/a",
            "ssh pens /tmp/b",
            "git status",
            "ssh pens /tmp/c",
        ];
        let map = scan_lines(lines.into_iter());
        assert_eq!(map["ssh pens <arg>"].count, 3);
        let report = promotion_report(&map, 3, false);
        assert!(report.contains("rig:shell_exec"));
    }
}

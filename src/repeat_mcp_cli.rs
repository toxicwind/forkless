//! repeat_mcp_cli — `forkless orchid-mcp …` command surface (extracted
//! from repeat_mcp.rs, <300L law).

use crate::repeat_mcp::{
    ledger_path, load_ledger, promotion_report, record, save_ledger, scan_lines, threshold, Entry,
};
use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::PathBuf;

pub fn run_cli(args: &[String]) -> i32 {
    let mut out = std::io::stdout();
    let usage = "usage: forkless orchid-mcp record -- <argv...> | scan [--write] [files...] | promote [--json] [--threshold N] | stats";
    let Some(cmd) = args.first().map(|s| s.as_str()) else {
        let _ = writeln!(out, "{usage}");
        return 2;
    };
    let rest = &args[1..];
    let has = |flag: &str| rest.iter().any(|a| a == flag);
    match cmd {
        "record" => {
            let argv: Vec<String> = rest
                .iter()
                .skip_while(|a| *a != "--")
                .skip(1)
                .cloned()
                .collect();
            if argv.is_empty() {
                let _ = writeln!(out, "{usage}");
                return 2;
            }
            match record(&argv, &argv.join(" ")) {
                Ok(()) => 0,
                Err(e) => {
                    let _ = writeln!(out, "orchid-mcp record failed: {e}");
                    1
                }
            }
        }
        "scan" => {
            let write = has("--write");
            let files: Vec<String> = rest
                .iter()
                .filter(|a| !a.starts_with('-'))
                .cloned()
                .collect();
            let mut paths: Vec<PathBuf> = files.iter().map(PathBuf::from).collect();
            if paths.is_empty() {
                if let Ok(h) = std::env::var("HISTFILE") {
                    paths.push(PathBuf::from(h));
                }
                if let Ok(home) = std::env::var("HOME") {
                    paths.push(PathBuf::from(home).join(".bash_history"));
                }
            }
            let mut lines: Vec<String> = Vec::new();
            for p in &paths {
                if let Ok(t) = std::fs::read_to_string(p) {
                    lines.extend(t.lines().map(|s| s.to_string()));
                }
            }
            let scanned = scan_lines(lines.iter().map(|s| s.as_str()));
            if write {
                let lp = ledger_path();
                let mut map = load_ledger(&lp);
                for (k, v) in &scanned {
                    let e = map.entry(k.clone()).or_insert_with(|| v.clone());
                    if e.count < v.count {
                        e.count = v.count;
                    }
                    if e.sample.is_empty() {
                        e.sample = v.sample.clone();
                    }
                }
                let _ = save_ledger(&lp, &map);
            }
            let _ = write!(out, "{}", promotion_report(&scanned, threshold(), false));
            0
        }
        "promote" => {
            let json = has("--json");
            let min = rest
                .iter()
                .position(|a| a == "--threshold")
                .and_then(|i| rest.get(i + 1))
                .and_then(|v| v.parse().ok())
                .unwrap_or_else(threshold);
            let _ = write!(
                out,
                "{}\n",
                promotion_report(&load_ledger(&ledger_path()), min, json)
            );
            0
        }
        "stats" => {
            let map = load_ledger(&ledger_path());
            let mut rows: Vec<&Entry> = map.values().collect();
            rows.sort_by(|a, b| b.count.cmp(&a.count));
            for e in rows.iter().take(20) {
                let _ = writeln!(out, "{}\t{}\t{}", e.count, e.signature, e.sample);
            }
            0
        }
        _ => {
            let _ = writeln!(out, "{usage}");
            2
        }
    }
}

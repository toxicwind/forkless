//! repeat_mcp_catalog — family classification + related-MCP candidates
//! + promotion report rendering (extracted from repeat_mcp.rs, <300L law).

use crate::repeat_mcp::Entry;
use std::collections::BTreeMap;

pub fn family_of(sig: &str, sample: &str) -> &'static str {
    let head = sig.split_whitespace().next().unwrap_or("");
    let low = sample.to_ascii_lowercase();
    match head {
        "ssh" | "scp" | "rsync" | "rsh" => "remote-exec",
        "git" | "gitw" | "gh" => "git",
        "sha256sum" | "md5sum" | "cksum" => "hash",
        "sqlite3" => "sqlite",
        "grep" | "rg" | "find" | "fd" | "ffs" => "search",
        "curl" | "wget" => "http",
        "cargo" | "bazel" | "bun" if sig.starts_with("bun run") => "build",
        "python" | "python3" | "node" | "bun" => {
            if low.contains("sqlite") || low.contains(".db") {
                "sqlite"
            } else {
                "script-run"
            }
        }
        _ => {
            if low.contains("sqlite") || low.contains("kilo.db") {
                "sqlite"
            } else {
                "generic"
            }
        }
    }
}

/// Related-MCP candidates per family (thresher-pens retrieval receipts
/// 2026-12-16: rig:shell_exec, ash:ash_exec, sqlite-mcp:*, rclone hashsum).
/// Each: (server:tool, arg-shape hint). Verify via describe_tool first.
pub fn candidates(family: &str) -> &'static [(&'static str, &'static str)] {
    match family {
        "remote-exec" => &[
            ("rig:shell_exec", "(command:str, timeout_seconds:int)"),
            ("ash:ash_exec", "(host:str, command:str, timeout_ms:int)"),
        ],
        "sqlite" => &[
            ("sqlite-mcp:list_tables", "()"),
            ("sqlite-mcp:read_query", "(query:str)"),
        ],
        "hash" => &[(
            "rclone:operations_hashsumfile",
            "(remote:str, hashType:str)",
        )],
        "search" => &[
            ("filesystem:read_text_file", "(path:str)"),
            (
                "serena:find_symbol (via thresher retrieve)",
                "(name_path:str)",
            ),
        ],
        "http" => &[("searxng:web_url_read", "(url:str)")],
        "git" => &[
            ("trio:rc_gh_compare", "(repoA,repoB)"),
            (
                "github via thresher retrieve 'github pull request'",
                "(per describe_tool)",
            ),
        ],
        "build" => &[(
            "kleio:kleio_plan/kleio_report (VSIX MCP)",
            "(per describe_tool)",
        )],
        _ => &[("(none catalogued — retrieve_tools first)", "(query family)")],
    }
}

pub fn promotion_report(map: &BTreeMap<String, Entry>, min: u64, json: bool) -> String {
    let mut rows: Vec<&Entry> = map.values().filter(|e| e.count >= min).collect();
    rows.sort_by(|a, b| b.count.cmp(&a.count).then(a.signature.cmp(&b.signature)));
    if json {
        let mut s = String::from("{\"threshold\":");
        s.push_str(&min.to_string());
        s.push_str(",\"promotions\":[");
        for (i, e) in rows.iter().enumerate() {
            let fam = family_of(&e.signature, &e.sample);
            let cands: Vec<String> = candidates(fam)
                .iter()
                .map(|(t, shape)| {
                    format!(
                        "{{\"tool\":\"{}\",\"shape\":\"{}\"}}",
                        crate::repeat_mcp::json_esc(t),
                        crate::repeat_mcp::json_esc(shape)
                    )
                })
                .collect();
            if i > 0 {
                s.push(',');
            }
            s.push_str(&format!(
                "{{\"count\":{},\"signature\":\"{}\",\"family\":\"{}\",\"candidates\":[{}],\"sample\":\"{}\"}}",
                e.count,
                crate::repeat_mcp::json_esc(&e.signature),
                fam,
                cands.join(","),
                crate::repeat_mcp::json_esc(&e.sample)
            ));
        }
        s.push_str("]}");
        return s;
    }
    let mut s = format!(
        "orchid-mcp promote — {} signature(s) at >= {} (threshold {})\n",
        rows.len(),
        min,
        min
    );
    for e in &rows {
        let fam = family_of(&e.signature, &e.sample);
        s.push_str(&format!("\n[{} x{}] {}\n", fam, e.count, e.signature));
        for (tool, shape) in candidates(fam) {
            s.push_str(&format!("  MCP {tool} {shape}\n"));
        }
        s.push_str(&format!("  sample: {}\n", e.sample));
    }
    s.push_str("\nrule: verify candidate with describe_tool, then call it via thresher (call_tool_read/write) instead of repeating bash.\n");
    s
}

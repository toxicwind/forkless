//! FaceSpec — the single typed contract for forkless native faces.
//!
//! One row per face. Help text, version text, dispatch gating, and
//! doctor probes are all derived from these rows; prose in .md files
//! is generated from them or is non-normative. A claim in a row with
//! no passing doctor probe is a bug, not documentation.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MarkerStream {
    /// Marker rides stdout (Reflex labelled cut, direct/TTY only).
    Stdout,
    /// Marker rides stderr (forkless labelled faces).
    Stderr,
    /// No marker; data channel stays byte-pure.
    None,
}

pub struct FaceSpec {
    pub name: &'static str,
    pub version: &'static str,
    pub purpose: &'static str,
    pub examples: &'static [&'static str],
    /// Marker channel for this face's labels.
    pub marker: MarkerStream,
    /// Canonical exit codes this face may return.
    pub exit_codes: &'static [i32],
    /// Supported forms stand down to external when unsupported.
    pub stands_down_forms: &'static [&'static str],
}

pub const FACES: &[FaceSpec] = &[
    FaceSpec {
        name: "timeout",
        version: "forkless timeout (LLM-labelled GNU-compatible)",
        purpose: "Run a command with a time bound; kills the whole process tree on expiry (labelled, never silent).",
        examples: &["timeout 5s your-command", "timeout -k 2 10s your-command"],
        marker: MarkerStream::Stderr,
        exit_codes: &[0, 124, 125, 126, 127],
        stands_down_forms: &[],
    },
    FaceSpec {
        name: "nohup",
        version: "forkless nohup (LLM-labelled GNU-compatible)",
        purpose: "Run a command immune to hangups, detached, with its PID reported on stderr.",
        examples: &["nohup your-command >log.txt 2>&1", "nohup --foreground your-command"],
        marker: MarkerStream::Stderr,
        exit_codes: &[0, 125, 126, 127],
        stands_down_forms: &[],
    },
    FaceSpec {
        name: "setsid",
        version: "forkless setsid (LLM-labelled GNU-compatible)",
        purpose: "Run a command in a new session, detached from the caller's console.",
        examples: &["setsid your-command", "setsid --wait your-command"],
        marker: MarkerStream::Stderr,
        exit_codes: &[0, 125, 126, 127],
        stands_down_forms: &[],
    },
    FaceSpec {
        name: "head",
        version: "forkless head (Reflex labelled-cut face)",
        purpose: "Print the first N lines; if lines are dropped, label exactly how many (Reflex cut).",
        examples: &["head -n 5 file", "head -20 file"],
        marker: MarkerStream::Stdout,
        exit_codes: &[0, 1],
        stands_down_forms: &["-c byte forms", "multiple files"],
    },
    FaceSpec {
        name: "tail",
        version: "forkless tail (Reflex labelled-cut face)",
        purpose: "Print the last N lines; if lines are dropped, label exactly how many (Reflex cut).",
        examples: &["tail -n 5 file", "tail -20 file"],
        marker: MarkerStream::Stdout,
        exit_codes: &[0, 1],
        stands_down_forms: &["-f/-F follow", "-c byte forms", "multiple files"],
    },
    FaceSpec {
        name: "orchid-mcp",
        version: "forkless orchid-mcp (repeat-to-MCP promotion)",
        purpose: "Ledger of repeated -c invocations; promote signatures done 3+ times to related MCP calls (orchid 3x rule).",
        examples: &["orchid-mcp promote", "orchid-mcp scan --write", "orchid-mcp stats"],
        marker: MarkerStream::None,
        exit_codes: &[0, 1, 2],
        stands_down_forms: &[],
    },
    FaceSpec {
        name: "lsblk",
        version: "forkless lsblk (native Windows enumeration)",
        purpose: "List block devices / drives with sizes, types, filesystems, labels, and mountpoints.",
        examples: &["lsblk", "lsblk -o NAME,SIZE,TYPE,FSTYPE,LABEL"],
        marker: MarkerStream::None,
        exit_codes: &[0, 1],
        stands_down_forms: &[],
    },
    FaceSpec {
        name: "ps",
        version: "forkless ps (native Windows enumeration)",
        purpose: "List processes with PID, PPID, and command name (Toolhelp snapshot; no USER/%CPU/%MEM columns).",
        examples: &["ps", "ps -ef", "ps -o PID,PPID,COMMAND"],
        marker: MarkerStream::None,
        exit_codes: &[0, 1],
        stands_down_forms: &[],
    },
    FaceSpec {
        name: "pgrep",
        version: "forkless pgrep (native Windows enumeration)",
        purpose: "Find processes by ERE pattern against name (-f: full cmdline); -l/-a list names/cmdline, -x exact, -u/-P criteria; exit 0 found / 1 none / 2 fatal.",
        examples: &["pgrep bash", "pgrep -f forkless", "pgrep -l -x python"],
        marker: MarkerStream::None,
        exit_codes: &[0, 1, 2],
        stands_down_forms: &[],
    },
    FaceSpec {
        name: "pkill",
        version: "forkless pkill (native Windows enumeration)",
        purpose: "Signal processes matched like pgrep (ERE vs name, -f full cmdline, -x/-u/-P); default TERM, -<sig>/--signal select, signal 0 probes, -e echoes, -c counts+signals; exit 0 delivered / 1 none / 2 fatal.",
        examples: &["pkill -f forkless", "pkill -9 -x sleep", "pkill -0 -e -f myapp"],
        marker: MarkerStream::None,
        exit_codes: &[0, 1, 2],
        stands_down_forms: &[],
    },
    FaceSpec {
        name: "killall",
        version: "forkless killall (native Windows enumeration)",
        purpose: "Signal processes by EXACT comm-name match (psmisc semantics; -r for ERE, -e exact-long, -I case-insensitive); default TERM, -<sig>/-s select, signal 0 probes, -v reports on stderr, -q quiet, -w wait-until-gone, -i interactive prompt, -u owner restrict, -l lists signals; exit 0 all delivered / 1 any miss or usage error.",
        examples: &["killall sleep", "killall -9 -e myapp", "killall -l", "killall -v -w myapp"],
        marker: MarkerStream::None,
        exit_codes: &[0, 1],
        stands_down_forms: &["-o/-y older/younger-than (no process start time in the ps snapshot)", "-g process-group (no pgid in the ps snapshot)", "-n namespace (no Windows analogue)", "-Z SELinux context (no Windows analogue)"],
    },
    FaceSpec {
        name: "pstree",
        version: "forkless pstree (native Windows enumeration)",
        purpose: "Render the process tree from the ps snapshot (orphan roots, identical-leaf compaction, -p pids, -a arguments, -n numeric sort, PID subtree; no-such pid exits 0 silent).",
        examples: &["pstree", "pstree -p", "pstree -p -n 1234", "pstree -a -p"],
        marker: MarkerStream::None,
        exit_codes: &[0, 1],
        stands_down_forms: &["-u/-T/-t thread and uid-change forms", "-g/-s/-l/-Z/-S/-G/-U highlight and namespace forms"],
    },
    FaceSpec {
        name: "w",
        version: "forkless w (native Windows enumeration)",
        purpose: "Who is logged on: uptime header plus one row per process owner (USER truncated to 8, WHAT = lowest-pid comm; -h no header, -s short, -f toggles FROM, -o old-style, -p pids; unknown user prints header only, exit 0).",
        examples: &["w", "w -h", "w -s", "w alice"],
        marker: MarkerStream::None,
        exit_codes: &[0, 1],
        stands_down_forms: &["load average (no Windows 1/5/15 analogue owned)", "-t/--terminal", "TTY/FROM/LOGIN@/IDLE/JCPU/PCPU values render '-' (no utmp on Windows)"],
    },
    FaceSpec {
        name: "git",
        version: "forkless git (delegate face to real git)",
        purpose: "Delegate to the real git binary (FORKLESS_GIT override, then Git-for-Windows mingw64/cmd candidates, then PATH) with argv/stdin/stdout/stderr/exit preserved; 127 when no real git resolves.",
        examples: &["git status", "git --version", "git log --oneline -5"],
        marker: MarkerStream::None,
        exit_codes: &[0, 1, 126, 127],
        stands_down_forms: &[],
    },
    FaceSpec {
        name: "gitw",
        version: "forkless gitw (windowless delegate face to real git)",
        purpose: "Delegate to the real git binary with CREATE_NO_WINDOW spawn (the gitw.exe shape: no console pop for editor/tool callers); argv/stdin/stdout/stderr/exit preserved; 127 when no real git resolves.",
        examples: &["gitw status", "gitw --version"],
        marker: MarkerStream::None,
        exit_codes: &[0, 1, 126, 127],
        stands_down_forms: &[],
    },
    FaceSpec {
        name: "userland",
        version: "forkless userland (owned GNU userland provisioner)",
        purpose: "Provision and verify the forkless-owned GNU userland (coreutils set + agent bins).",
        examples: &["userland install", "userland doctor"],
        marker: MarkerStream::None,
        exit_codes: &[0, 1, 125],
        stands_down_forms: &[],
    },
];

pub fn by_name(name: &str) -> Option<&'static FaceSpec> {
    FACES.iter().find(|f| f.name == name)
}

/// Generated help text from the spec row (single source; faces print this).
pub fn help_text(spec: &FaceSpec) -> String {
    let mut s = String::new();
    s.push_str(&format!("{} — {}\n", spec.name, spec.purpose));
    s.push_str("Examples:\n");
    for ex in spec.examples {
        s.push_str(&format!("  {ex}\n"));
    }
    s.push_str(&format!(
        "Exit codes: {}\n",
        spec.exit_codes
            .iter()
            .map(|c| c.to_string())
            .collect::<Vec<_>>()
            .join(", ")
    ));
    if !spec.stands_down_forms.is_empty() {
        s.push_str(&format!(
            "Unsupported forms (run externally): {}\n",
            spec.stands_down_forms.join(", ")
        ));
    }
    s
}

pub fn version_text(spec: &FaceSpec) -> String {
    format!("{}\n", spec.version)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_face_has_examples_and_codes() {
        for f in FACES {
            assert!(!f.examples.is_empty(), "{} needs an example", f.name);
            assert!(!f.exit_codes.is_empty(), "{} needs exit codes", f.name);
            assert!(help_text(f).contains(f.name));
            assert!(version_text(f).contains("forkless"));
        }
    }

    #[test]
    fn registry_names_unique() {
        let mut seen = std::collections::HashSet::new();
        for f in FACES {
            assert!(seen.insert(f.name), "duplicate face {}", f.name);
        }
        assert_eq!(FACES.len(), 16);
    }
}

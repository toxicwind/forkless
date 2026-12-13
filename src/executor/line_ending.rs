//! Canonical code-line CR tolerance (LF-S1 unification + LF-S4 governor).
//!
//! GNU truth: `parse.y:2197 read_a_line` copies input bytes verbatim
//! (`parse.y:2306`) and breaks only on `'\n'` (`parse.y:2309`) — a CR
//! before the LF is word data. The windows product tolerance (CR of a
//! CRLF code-line terminator is not data, rubash#140) is a deliberate
//! deviation gated at the lexer sites; this module centralizes the
//! strip population and the policy so no site re-implements it.
//!
//! Policy (`FORKLESS_LINE_ENDINGS`, read once per process):
//! - `canonical` (default, unset/unknown): current product behavior.
//! - `gnu`: byte-faithful — no CR strip at any routed site.
//! The cached value is governor authority: later env edits (a shell
//! `export` writes the executor env map, a child process writes its
//! own env) cannot change this process's policy.
//!
//! Boundary ownership (S1): CODE inputs (script lines, delimiter
//! compares, candidate forms) use `strip_code_line_terminator` /
//! `strip_code_line_terminators` above. DATA captures (command
//! substitution output) use `trim_data_capture_terminator*` below —
//! stripping every trailing `'\n'` plus, on Windows, the `'\r'` of
//! each CRLF pair (GNU `subst.c:6775` + `__MSYS__` pop
//! `subst.c:6788-6797`). Code helpers never touch heredoc bodies or
//! other data payloads; the data helpers never see script text.

use std::sync::OnceLock;

/// Code-line terminator policy selected by `FORKLESS_LINE_ENDINGS`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LineEndingPolicy {
    Canonical,
    Gnu,
}

/// Parse the env value: `gnu` (ASCII case-insensitive) selects byte-
/// faithful mode; every other value keeps the canonical default.
pub(crate) fn policy_from_value(value: Option<&str>) -> LineEndingPolicy {
    match value {
        Some(v) if v.eq_ignore_ascii_case("gnu") => LineEndingPolicy::Gnu,
        _ => LineEndingPolicy::Canonical,
    }
}

static POLICY: OnceLock<LineEndingPolicy> = OnceLock::new();

/// The process policy, read from the OS env exactly once at first use.
pub(crate) fn line_ending_policy() -> LineEndingPolicy {
    *POLICY
        .get_or_init(|| policy_from_value(std::env::var("FORKLESS_LINE_ENDINGS").ok().as_deref()))
}

/// Strip a single trailing CR (the CR of one CRLF code-line terminator)
/// under `policy`. Pure core so tests never depend on process env.
pub(crate) fn strip_with_policy<'a>(policy: LineEndingPolicy, line: &'a str) -> &'a str {
    match policy {
        LineEndingPolicy::Canonical => line.strip_suffix('\r').unwrap_or(line),
        LineEndingPolicy::Gnu => line,
    }
}

/// Trim every trailing CR under `policy` (the hosts-file population).
pub(crate) fn strip_all_with_policy<'a>(policy: LineEndingPolicy, line: &'a str) -> &'a str {
    match policy {
        LineEndingPolicy::Canonical => line.trim_end_matches('\r'),
        LineEndingPolicy::Gnu => line,
    }
}

/// Canonical code-line strip: one trailing CR in canonical mode,
/// identity in gnu mode. Code lines only — never heredoc bodies or
/// other data payloads (GNU `make_cmd.c:512 make_here_document` copies
/// body lines verbatim, `make_cmd.c:621-623` FASTCOPY; only the
/// delimiter compare at `make_cmd.c:602` may tolerate the CR).
pub(crate) fn strip_code_line_terminator(line: &str) -> &str {
    strip_with_policy(line_ending_policy(), line)
}

/// Plural form: trim all trailing CRs in canonical mode, identity in
/// gnu mode. Exists only for the pre-existing trim-all sites
/// (complete.rs hosts snarf, script_driver heredoc candidate); new
/// sites must use the singular form.
pub(crate) fn strip_code_line_terminators(line: &str) -> &str {
    strip_all_with_policy(line_ending_policy(), line)
}

/// DATA boundary (command-substitution capture): strip every trailing
/// `'\n'` (GNU `subst.c:6775` deletes all trailing newlines); when
/// `strip_cr` is set, also pop one `'\r'` immediately preceding each
/// stripped `'\n'` — the CRLF terminator of a native-tool capture
/// (`subst.c:6788-6797` __MSYS__ branch, niubash#120). A lone trailing
/// `'\r'` is data under both settings. Pure core: the flag is the
/// seam where S2 producer tags later decide (Native strips,
/// ForklessChild/Script keep) without changing this population.
pub(crate) fn trim_data_capture_terminator_with_cr_flag<'a>(
    strip_cr: bool,
    text: &'a str,
) -> &'a str {
    let bytes = text.as_bytes();
    let mut end = bytes.len();
    while end > 0 && bytes[end - 1] == b'\n' {
        end -= 1;
        if strip_cr && end > 0 && bytes[end - 1] == b'\r' {
            end -= 1;
        }
    }
    &text[..end]
}

/// Byte-level twin for capture paths carrying `Vec<u8>` (readback).
pub(crate) fn trim_data_capture_terminator_bytes_with_cr_flag(strip_cr: bool, bytes: &mut Vec<u8>) {
    while bytes.last() == Some(&b'\n') {
        bytes.pop();
        if strip_cr && bytes.last() == Some(&b'\r') {
            bytes.pop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_strips_single_cr_only() {
        assert_eq!(
            strip_with_policy(LineEndingPolicy::Canonical, "echo hi\r"),
            "echo hi"
        );
        assert_eq!(
            strip_with_policy(LineEndingPolicy::Canonical, "echo hi"),
            "echo hi"
        );
        assert_eq!(strip_with_policy(LineEndingPolicy::Canonical, ""), "");
        assert_eq!(strip_with_policy(LineEndingPolicy::Canonical, "\r"), "");
        // Single-population: a second CR is data and stays (bare-CR rule).
        assert_eq!(
            strip_with_policy(LineEndingPolicy::Canonical, "a\r\r"),
            "a\r"
        );
        // Interior CRs are never touched.
        assert_eq!(
            strip_with_policy(LineEndingPolicy::Canonical, "a\rb\r"),
            "a\rb"
        );
    }

    #[test]
    fn canonical_plural_trims_all_crs() {
        assert_eq!(
            strip_all_with_policy(LineEndingPolicy::Canonical, "host\r\r\r"),
            "host"
        );
        assert_eq!(
            strip_all_with_policy(LineEndingPolicy::Canonical, "host"),
            "host"
        );
    }

    #[test]
    fn gnu_mode_keeps_every_cr() {
        assert_eq!(
            strip_with_policy(LineEndingPolicy::Gnu, "echo hi\r"),
            "echo hi\r"
        );
        assert_eq!(
            strip_all_with_policy(LineEndingPolicy::Gnu, "host\r\r"),
            "host\r\r"
        );
    }

    /// S1 DATA boundary (capture): pin the exact pre-unification rule
    /// of `trim_capture_terminator` (command_subst_helpers): strip
    /// every trailing '\n'; with the CR flag, also one '\r' immediately
    /// preceding each stripped '\n'. A lone trailing '\r' is data on
    /// both flags (GNU subst.c:6775; MSYS pop subst.c:6788-6797).
    #[test]
    fn data_capture_trim_pins_pre_unification_rule() {
        use super::trim_data_capture_terminator_with_cr_flag as trim;
        assert_eq!(trim(true, "a\r\n"), "a");
        assert_eq!(trim(true, "a\n\n"), "a");
        assert_eq!(trim(true, "a\r\n\r\n"), "a");
        assert_eq!(trim(true, "a\r\r\n"), "a\r");
        assert_eq!(trim(true, "a\r"), "a\r");
        assert_eq!(trim(true, ""), "");
        assert_eq!(trim(true, "\r\n"), "");
        assert_eq!(trim(true, "\n"), "");
        assert_eq!(trim(false, "a\r\n"), "a\r");
        assert_eq!(trim(false, "a\r\n\r\n"), "a\r\n\r");
        assert_eq!(trim(false, "a\n"), "a");
        assert_eq!(trim(false, "a\r"), "a\r");
    }

    #[test]
    fn data_capture_trim_bytes_pins_pre_unification_rule() {
        use super::trim_data_capture_terminator_bytes_with_cr_flag as trim;
        let mut v = b"a\r\n\r\n".to_vec();
        trim(true, &mut v);
        assert_eq!(v, b"a");
        let mut v = b"a\r".to_vec();
        trim(true, &mut v);
        assert_eq!(v, b"a\r");
        let mut v = b"a\r\n".to_vec();
        trim(false, &mut v);
        assert_eq!(v, b"a\r");
    }

    /// S1 CODE boundary: the shared cores must reproduce the exact
    /// hand-rolled populations at the heredoc-delimiter compare folds
    /// (single strip) and the script-driver candidate trim (all CRs).
    #[test]
    fn code_cores_reproduce_hand_rolled_populations() {
        let corpus = ["", "\r", "EOF", "EOF\r", "EOF\r\r", "a\rb\r", "a\r\nb\r"];
        for s in corpus {
            assert_eq!(
                strip_with_policy(LineEndingPolicy::Canonical, s),
                s.strip_suffix('\r').unwrap_or(s),
                "single: {s:?}"
            );
            assert_eq!(
                strip_all_with_policy(LineEndingPolicy::Canonical, s),
                s.trim_end_matches('\r'),
                "all: {s:?}"
            );
        }
    }

    #[test]
    fn policy_parse_defaults_canonical() {
        assert_eq!(policy_from_value(None), LineEndingPolicy::Canonical);
        assert_eq!(
            policy_from_value(Some("canonical")),
            LineEndingPolicy::Canonical
        );
        assert_eq!(policy_from_value(Some("gnu")), LineEndingPolicy::Gnu);
        assert_eq!(policy_from_value(Some("GNU")), LineEndingPolicy::Gnu);
        assert_eq!(
            policy_from_value(Some("bogus")),
            LineEndingPolicy::Canonical
        );
        assert_eq!(policy_from_value(Some("")), LineEndingPolicy::Canonical);
    }

    /// Site-level lock (windows cfg, canonical process policy): the
    /// continuation probe must treat backslash-CRLF as a continuation,
    /// mirroring the lexer feed strip. Skips (passes) under gnu policy
    /// or non-windows, where GNU keeps the CR as escaped data.
    #[test]
    fn continuation_probe_treats_backslash_crlf_as_continuation_on_windows() {
        if line_ending_policy() != LineEndingPolicy::Canonical {
            return;
        }
        #[cfg(windows)]
        assert!(crate::lexer::stdin_line_ends_with_continuation(
            "echo \\\r\n"
        ));
        #[cfg(not(windows))]
        assert!(!crate::lexer::stdin_line_ends_with_continuation(
            "echo \\\r\n"
        ));
    }
}

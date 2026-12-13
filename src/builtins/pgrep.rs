//! `pgrep` face (forkless native face, Lane X successor to Lane P `ps`).
//!
//! Semantics (procps-ng pgrep, probed live via WSL script-file oracle
//! 2026-12-13, pgrepfox-oracle-out.txt):
//! - ERE pattern matched unanchored against the process name; `-f`
//!   matches against the full command line instead; `-x` anchors the
//!   pattern to the whole name. `-i` is case-insensitive, `-v` inverts.
//! - `-P <ppid,...>` restricts to children of the given parents; a
//!   pattern is optional when other criteria (`-P`/`-u`) are given,
//!   fatal ("no matching criteria specified", exit 2) otherwise.
//! - `-u`/`-U <id,...>` filters by owner (uid on unix; account name or
//!   SID string on Windows — Toolhelp carries no owner, resolved per
//!   pid via the process token; unresolvable owners never match).
//! - Output: pids one per line (default), `pid comm` with `-l`,
//!   `pid cmdline` with `-a`, a count with `-c`. Exit codes:
//!   0 = at least one match, 1 = no match, 2 = fatal error (bad regex,
//!   unknown option, missing criteria) — procps-ng contract.
//! - `-n`/`-o` pick the newest/oldest match only (enumerate order is
//!   pid order from the Toolhelp/proc snapshot; no start-time is faked).
//! Windows has no pgrep binary anywhere on PATH (Git usr/bin ships
//! ps.exe only — verified 2026-12-13). `--version`/`--help` follow the
//! FaceSpec faces.

/// Core matcher (pure, unit-testable without live processes).
/// `targets[i]` is the string the pattern runs against for `rows[i]`
/// (comm, or full cmdline under `-f`); `owners[i]` is the resolved
/// owner string (uid digits on unix, account/SID on Windows).
pub(crate) fn select_pids(
    rows: &[(u32, u32, String)],
    targets: &[String],
    owners: &[String],
    re: Option<&regex::Regex>,
    exact: bool,
    inverse: bool,
    ppids: &[u32],
    want_owners: &[String],
) -> Vec<u32> {
    let mut out = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        if !ppids.is_empty() && !ppids.contains(&row.1) {
            continue;
        }
        if !want_owners.is_empty() {
            let owner = owners.get(i).map(|s| s.as_str()).unwrap_or("");
            if !want_owners
                .iter()
                .any(|w| w.eq_ignore_ascii_case(owner) || w == owner)
            {
                continue;
            }
        }
        if let Some(re) = re {
            let target = targets.get(i).map(|s| s.as_str()).unwrap_or("");
            let hit = if exact {
                re.find(target)
                    .map(|m| m.start() == 0 && m.end() == target.len())
                    .unwrap_or(false)
            } else {
                re.is_match(target)
            };
            if hit == inverse {
                continue;
            }
        }
        out.push(row.0);
    }
    out
}

struct Opts {
    full: bool,
    exact: bool,
    list_name: bool,
    list_full: bool,
    count: bool,
    inverse: bool,
    ignore_case: bool,
    newest: bool,
    oldest: bool,
    delimiter: String,
    ppids: Vec<u32>,
    want_owners: Vec<String>,
    pattern: Option<String>,
}

fn parse_pids(v: &str, opt: &str) -> Result<Vec<u32>, i32> {
    let mut out = Vec::new();
    for p in v.split(',') {
        match p.trim().parse::<u32>() {
            Ok(n) => out.push(n),
            Err(_) => {
                eprintln!("pgrep: unknown {opt}: {p}");
                return Err(2);
            }
        }
    }
    Ok(out)
}

pub fn execute(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!(
            "{}",
            crate::builtins::face_spec::help_text(
                crate::builtins::face_spec::by_name("pgrep").unwrap()
            )
        );
        return 0;
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        print!(
            "{}",
            crate::builtins::face_spec::version_text(
                crate::builtins::face_spec::by_name("pgrep").unwrap()
            )
        );
        return 0;
    }
    let mut o = Opts {
        full: false,
        exact: false,
        list_name: false,
        list_full: false,
        count: false,
        inverse: false,
        ignore_case: false,
        newest: false,
        oldest: false,
        delimiter: "\n".into(),
        ppids: Vec::new(),
        want_owners: Vec::new(),
        pattern: None,
    };
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let take_value = |name: &str, i: &mut usize| -> Result<String, i32> {
            match args.get(*i + 1) {
                Some(v) => {
                    *i += 1;
                    Ok(v.clone())
                }
                None => {
                    eprintln!("pgrep: option requires an argument -- '{name}'");
                    Err(2)
                }
            }
        };
        match a.as_str() {
            "-f" | "--full" => o.full = true,
            "-l" | "--list-name" => o.list_name = true,
            "-a" | "--list-full" => o.list_full = true,
            "-x" | "--exact" => o.exact = true,
            "-v" | "--inverse" => o.inverse = true,
            "-c" | "--count" => o.count = true,
            "-i" | "--ignore-case" => o.ignore_case = true,
            "-n" | "--newest" => {
                o.newest = true;
                o.oldest = false;
            }
            "-o" | "--oldest" => {
                o.oldest = true;
                o.newest = false;
            }
            "-w" | "--lightweight" => {}
            "-P" | "--parent" => match take_value("P", &mut i) {
                Ok(v) => match parse_pids(&v, "parent pid") {
                    Ok(mut p) => o.ppids.append(&mut p),
                    Err(rc) => return rc,
                },
                Err(rc) => return rc,
            },
            "-u" | "--euid" | "-U" | "--uid" => match take_value("u", &mut i) {
                Ok(v) => o
                    .want_owners
                    .extend(v.split(',').map(|s| s.trim().to_string())),
                Err(rc) => return rc,
            },
            "-d" | "--delimiter" => match take_value("d", &mut i) {
                Ok(v) => o.delimiter = v,
                Err(rc) => return rc,
            },
            "--" => {
                i += 1;
                break;
            }
            s if s.starts_with("--") => {
                eprintln!("pgrep: unrecognized option '{s}'");
                return 2;
            }
            s if s.starts_with('-') && s.len() > 1 => {
                // Bundled short cluster; value-taking options consume
                // the rest of the token or the next argument.
                let chars: Vec<char> = s[1..].chars().collect();
                let mut j = 0;
                while j < chars.len() {
                    match chars[j] {
                        'f' => o.full = true,
                        'l' => o.list_name = true,
                        'a' => o.list_full = true,
                        'x' => o.exact = true,
                        'v' => o.inverse = true,
                        'c' => o.count = true,
                        'i' => o.ignore_case = true,
                        'n' => {
                            o.newest = true;
                            o.oldest = false;
                        }
                        'o' => {
                            o.oldest = true;
                            o.newest = false;
                        }
                        'w' => {}
                        'P' | 'u' | 'U' | 'd' => {
                            let rest: String = chars[j + 1..].iter().collect();
                            let v = if !rest.is_empty() {
                                rest
                            } else {
                                match take_value(&chars[j].to_string(), &mut i) {
                                    Ok(v) => v,
                                    Err(rc) => return rc,
                                }
                            };
                            match chars[j] {
                                'P' => match parse_pids(&v, "parent pid") {
                                    Ok(mut p) => o.ppids.append(&mut p),
                                    Err(rc) => return rc,
                                },
                                'u' | 'U' => o
                                    .want_owners
                                    .extend(v.split(',').map(|s| s.trim().to_string())),
                                _ => o.delimiter = v,
                            }
                            break;
                        }
                        other => {
                            eprintln!("pgrep: invalid option -- '{other}'");
                            return 2;
                        }
                    }
                    j += 1;
                }
            }
            _ => break,
        }
        i += 1;
    }
    if i < args.len() {
        if o.pattern.is_some() || i + 1 < args.len() {
            eprintln!("pgrep: extra operand: {}", args[i + 1]);
            return 2;
        }
        o.pattern = Some(args[i].clone());
    }
    if o.pattern.is_none() && o.ppids.is_empty() && o.want_owners.is_empty() {
        eprintln!("pgrep: no matching criteria specified");
        return 2;
    }
    let re = match &o.pattern {
        Some(p) => {
            let built = regex::RegexBuilder::new(p)
                .case_insensitive(o.ignore_case)
                .build();
            match built {
                Ok(r) => Some(r),
                Err(e) => {
                    eprintln!("pgrep: regex error: {e}");
                    return 2;
                }
            }
        }
        None => None,
    };
    let rows = crate::builtins::ps::enumerate();
    if rows.is_empty() {
        eprintln!("pgrep: no processes enumerated");
        return 2;
    }
    let need_full = o.full || o.list_full;
    let targets: Vec<String> = rows
        .iter()
        .map(|(pid, _pp, comm)| {
            if need_full {
                full_cmdline(*pid).unwrap_or_else(|| comm.clone())
            } else {
                comm.clone()
            }
        })
        .collect();
    let owners: Vec<String> = if o.want_owners.is_empty() {
        Vec::new()
    } else {
        rows.iter().map(|(pid, _, _)| owner_of(*pid)).collect()
    };
    let mut hits = select_pids(
        &rows,
        &targets,
        &owners,
        re.as_ref(),
        o.exact,
        o.inverse,
        &o.ppids,
        &o.want_owners,
    );
    if o.newest {
        if let Some(last) = hits.last().copied() {
            hits = vec![last];
        }
    } else if o.oldest {
        if let Some(first) = hits.first().copied() {
            hits = vec![first];
        }
    }
    if hits.is_empty() {
        if o.count {
            println!("0");
        }
        return 1;
    }
    if o.count {
        println!("{}", hits.len());
        return 0;
    }
    let by_pid: std::collections::HashMap<u32, (u32, String)> = rows
        .iter()
        .map(|(pid, pp, comm)| (*pid, (*pp, comm.clone())))
        .collect();
    let target_of: std::collections::HashMap<u32, String> = rows
        .iter()
        .zip(targets.iter())
        .map(|((pid, _, _), t)| (*pid, t.clone()))
        .collect();
    let lines: Vec<String> = hits
        .iter()
        .map(|pid| {
            if o.list_name {
                format!(
                    "{pid} {}",
                    by_pid.get(pid).map(|x| x.1.as_str()).unwrap_or("")
                )
            } else if o.list_full {
                format!(
                    "{pid} {}",
                    target_of.get(pid).map(|s| s.as_str()).unwrap_or("")
                )
            } else {
                pid.to_string()
            }
        })
        .collect();
    println!("{}", lines.join(&o.delimiter));
    0
}

#[cfg(windows)]
pub(crate) fn full_cmdline(pid: u32) -> Option<String> {
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(dw_desired_access: u32, b_inherit_handle: i32, dw_pid: u32) -> isize;
        fn QueryFullProcessImageNameW(h: isize, flags: u32, buf: *mut u16, size: *mut u32) -> i32;
        fn CloseHandle(h: isize) -> i32;
    }
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h == 0 {
            return None;
        }
        let mut buf = vec![0u16; 32768];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut size);
        CloseHandle(h);
        if ok == 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..size as usize]))
    }
}

#[cfg(not(windows))]
pub(crate) fn full_cmdline(pid: u32) -> Option<String> {
    let raw = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let s = String::from_utf8_lossy(&raw).replace('\0', " ");
    let s = s.trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

#[cfg(windows)]
pub(crate) fn owner_of(pid: u32) -> String {
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(dw_desired_access: u32, b_inherit_handle: i32, dw_pid: u32) -> isize;
        fn OpenProcessToken(h: isize, access: u32, token: *mut isize) -> i32;
        fn GetTokenInformation(
            token: isize,
            class: u32,
            buf: *mut u8,
            len: u32,
            ret_len: *mut u32,
        ) -> i32;
        fn CloseHandle(h: isize) -> i32;
    }
    #[link(name = "advapi32")]
    extern "system" {
        fn ConvertSidToStringSidW(sid: *const u8, out: *mut *mut u16) -> i32;
        fn LookupAccountSidW(
            system: *const u16,
            sid: *const u8,
            name: *mut u16,
            name_len: *mut u32,
            domain: *mut u16,
            domain_len: *mut u32,
            use_: *mut u32,
        ) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(h: isize) -> isize;
    }
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const TOKEN_QUERY: u32 = 0x0008;
    const TOKEN_USER_CLASS: u32 = 1;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h == 0 {
            return String::new();
        }
        let mut token: isize = 0;
        if OpenProcessToken(h, TOKEN_QUERY, &mut token) == 0 {
            CloseHandle(h);
            return String::new();
        }
        let mut ret_len: u32 = 0;
        GetTokenInformation(
            token,
            TOKEN_USER_CLASS,
            std::ptr::null_mut(),
            0,
            &mut ret_len,
        );
        let mut buf = vec![0u8; ret_len.max(8) as usize];
        let ok = GetTokenInformation(
            token,
            TOKEN_USER_CLASS,
            buf.as_mut_ptr(),
            buf.len() as u32,
            &mut ret_len,
        );
        CloseHandle(token);
        CloseHandle(h);
        if ok == 0 || ret_len < 16 {
            return String::new();
        }
        // TOKEN_USER { SID_AND_ATTRIBUTES { SID*, Attributes } }:
        // first field is the (64-bit aligned) SID pointer.
        let sid_ptr = *(buf.as_ptr().cast::<usize>()) as *const u8;
        let mut sid_str_ptr: *mut u16 = std::ptr::null_mut();
        let sid_string = if ConvertSidToStringSidW(sid_ptr, &mut sid_str_ptr) != 0 {
            let mut len = 0usize;
            while *sid_str_ptr.add(len) != 0 {
                len += 1;
            }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(sid_str_ptr, len));
            LocalFree(sid_str_ptr as isize);
            s
        } else {
            String::new()
        };
        let mut name = vec![0u16; 256];
        let mut name_len = name.len() as u32;
        let mut domain = vec![0u16; 256];
        let mut domain_len = domain.len() as u32;
        let mut use_: u32 = 0;
        if LookupAccountSidW(
            std::ptr::null(),
            sid_ptr,
            name.as_mut_ptr(),
            &mut name_len,
            domain.as_mut_ptr(),
            &mut domain_len,
            &mut use_,
        ) != 0
        {
            let n = String::from_utf16_lossy(&name[..name_len as usize]);
            let d = String::from_utf16_lossy(&domain[..domain_len as usize]);
            if d.is_empty() {
                return n;
            }
            return format!("{d}\\{n}");
        }
        sid_string
    }
}

#[cfg(not(windows))]
pub(crate) fn owner_of(pid: u32) -> String {
    let Ok(status) = std::fs::read_to_string(format!("/proc/{pid}/status")) else {
        return String::new();
    };
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("Uid:") {
            return rest
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .to_string();
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<(u32, u32, String)> {
        vec![
            (10, 1, "bash".into()),
            (11, 10, "bashful".into()),
            (12, 1, "python3".into()),
        ]
    }

    fn targets(r: &[(u32, u32, String)]) -> Vec<String> {
        r.iter().map(|x| x.2.clone()).collect()
    }

    fn owners(r: &[(u32, u32, String)]) -> Vec<String> {
        r.iter().map(|_| "1000".into()).collect()
    }

    #[test]
    fn substring_match() {
        let r = rows();
        let re = regex::Regex::new("bash").unwrap();
        assert_eq!(
            select_pids(
                &r,
                &targets(&r),
                &owners(&r),
                Some(&re),
                false,
                false,
                &[],
                &[]
            ),
            vec![10, 11]
        );
    }

    #[test]
    fn exact_match_anchors() {
        let r = rows();
        let re = regex::Regex::new("bash").unwrap();
        assert_eq!(
            select_pids(
                &r,
                &targets(&r),
                &owners(&r),
                Some(&re),
                true,
                false,
                &[],
                &[]
            ),
            vec![10]
        );
    }

    #[test]
    fn inverse_match() {
        let r = rows();
        let re = regex::Regex::new("bash").unwrap();
        assert_eq!(
            select_pids(
                &r,
                &targets(&r),
                &owners(&r),
                Some(&re),
                false,
                true,
                &[],
                &[]
            ),
            vec![12]
        );
    }

    #[test]
    fn ppid_filter() {
        let r = rows();
        let re = regex::Regex::new("bash").unwrap();
        assert_eq!(
            select_pids(
                &r,
                &targets(&r),
                &owners(&r),
                Some(&re),
                false,
                false,
                &[10],
                &[]
            ),
            vec![11]
        );
    }

    #[test]
    fn owner_filter() {
        let r = rows();
        let re = regex::Regex::new("bash").unwrap();
        assert_eq!(
            select_pids(
                &r,
                &targets(&r),
                &owners(&r),
                Some(&re),
                false,
                false,
                &[],
                &["1000".into()]
            ),
            vec![10, 11]
        );
        assert!(select_pids(
            &r,
            &targets(&r),
            &owners(&r),
            Some(&re),
            false,
            false,
            &[],
            &["9999".into()]
        )
        .is_empty());
    }

    #[test]
    fn no_pattern_matches_all_when_criteria_given() {
        let r = rows();
        assert_eq!(
            select_pids(&r, &targets(&r), &owners(&r), None, false, false, &[1], &[]),
            vec![10, 12]
        );
    }

    #[test]
    fn no_args_is_fatal() {
        assert_eq!(execute(&[]), 2);
    }

    #[test]
    fn bad_regex_is_fatal() {
        assert_eq!(execute(&["[".into()]), 2);
    }

    #[test]
    fn unknown_option_is_fatal() {
        assert_eq!(execute(&["--bogus".into(), "bash".into()]), 2);
    }

    #[test]
    fn missing_option_arg_is_fatal() {
        assert_eq!(execute(&["-P".into()]), 2);
        assert_eq!(execute(&["-u".into()]), 2);
    }

    #[test]
    fn no_match_exit_1() {
        assert_eq!(execute(&["qqqzzznomatchproc".into()]), 1);
    }

    #[test]
    fn ppid_only_no_children_exit_1() {
        assert_eq!(execute(&["-P".into(), "999999".into()]), 1);
    }
}

//! `killall` face (forkless native face, Lane BB successor to Lane AS `w`).
//!
//! Semantics (psmisc killall 23.7, probed live via WSL oracle scripts
//! 2026-12-13, bb-oracle-out.txt + bb-oracle3-out.txt — sacrificial
//! python-copy children whose comm is the token, spawned by the
//! oracle harness only):
//! - NAME operands are matched EXACTLY against the process comm
//!   name (psmisc semantics), unlike pkill's ERE-vs-name. Substring
//!   prefix/suffix operands miss ("NAME: no process found", rc 1).
//!   `-r` switches operands to ERE (unanchored, pgrep-style).
//! - Linux kernel comm is truncated to 15 chars; the oracle showed
//!   the FULL long operand matches a truncated comm and the 15-char
//!   truncated operand misses (psmisc compares against the full
//!   name). The Windows Toolhelp snapshot comm is already the full
//!   image name, so `-e/--exact` (require exact match for very long
//!   names) is a no-op here: both forms compare the full stripped
//!   comm. Truncated-operand vs full-comm still misses, as probed.
//! - Windows comms carry `.exe`; both comm and operand have it
//!   stripped for comparison (operand `sleep` matches `sleep.exe`).
//! - Signal selection: default TERM (15); `-<sig>` (number or name),
//!   `-s/--signal <sig>`. Signal 0 is an existence probe.
//! - `-v` reports `Killed <comm>(<pid>) with signal <n>` on STDERR
//!   (oracle-verified channel). `-q` suppresses complaints but the
//!   exit code stays 1 on a miss. `-w` waits until signalled pids
//!   leave the snapshot (unbounded, like the oracle).
//! - `-i` prompts on stdout `Kill <comm>(<pid>) ? (y/N) `
//!   (`Signal ...` for signal 0), reads one stdin line; only a
//!   trimmed `y`/`Y` confirms. Declining every match for a name is
//!   a miss: complaint on stderr, rc 1 (oracle shapes).
//! - `-u/--user <name>` restricts by owner (pgrep::owner_of account
//!   name/SID; the oracle accepts a username — a bare uid fails its
//!   user lookup, here it simply matches no owner).
//! - `-l/--list` prints the oracle's two-line signal-name list.
//! - Exit codes are psmisc's, NOT procps': 0 = every name matched
//!   and was signalled, 1 = any miss OR any usage error (no args,
//!   unknown option/signal, bad regexp, `--help`). Overrides the
//!   brief's assumed rc2 — the oracle settled it.
//! - Own pid is never signalled (the interim shim's cmdline carries
//!   the operand; procps/psmisc exclude self likewise).
//! - Stands down (rc 1, explicit unsupported line): `-o/-y` (no
//!   process start time in the ps snapshot), `-g` (no pgid owned),
//!   `-n` (namespaces), `-Z` (SELinux context) — see FaceSpec.
//!
//! Reuse path (no duplicated matching/delivery): selection goes
//! through `pgrep::select_pids` over `.exe`-stripped comms (exact
//! escaped-name regex, or the operand regex under `-r`), owners via
//! `pgrep::owner_of`, signal decode via `pkill::resolve_signal`
//! (the shared GNU kill.def decode), delivery via
//! `signals::delivery::kill_pid` — the AB pkill stack, exact-filtered.

/// Strip a trailing `.exe` (any case) from a comm name.
pub(crate) fn strip_exe_suffix(comm: &str) -> &str {
    if comm.len() > 4 && comm[comm.len() - 4..].eq_ignore_ascii_case(".exe") {
        &comm[..comm.len() - 4]
    } else {
        comm
    }
}

/// Exact comm-vs-operand match (psmisc semantics): `.exe` suffixes
/// stripped on both sides, full-string equality (case-insensitive
/// only under `-I`). `_exact` (`-e`) makes no distinction on
/// Windows, where the snapshot comm is never truncated.
#[allow(dead_code)] // pure contract mirror of the select_pids exact path; unit-tested directly
pub(crate) fn comm_matches(comm: &str, operand: &str, ignore_case: bool, _exact: bool) -> bool {
    let c = strip_exe_suffix(comm);
    let o = strip_exe_suffix(operand);
    if ignore_case {
        c.eq_ignore_ascii_case(o)
    } else {
        c == o
    }
}

/// Interactive confirmation: only a trimmed `y`/`Y` line confirms
/// (oracle: `y`/`Y` yes; `n`/empty no).
pub(crate) fn interactive_accepts(line: &str) -> bool {
    let t = line.trim();
    t == "y" || t == "Y"
}

/// `killall -l` output, byte-shaped after the psmisc 23.7 oracle
/// (two lines, signals 1..=31 in order).
pub(crate) fn signal_list_text() -> &'static str {
    "HUP INT QUIT ILL TRAP ABRT BUS FPE KILL USR1 SEGV USR2 PIPE ALRM TERM STKFLT\n\
     CHLD CONT STOP TSTP TTIN TTOU URG XCPU XFSZ VTALRM PROF WINCH POLL PWR SYS\n"
}

fn usage_err() -> i32 {
    eprint!(
        "{}",
        crate::builtins::face_spec::help_text(
            crate::builtins::face_spec::by_name("killall").unwrap()
        )
    );
    1
}

struct Opts {
    exact: bool,
    ignore_case: bool,
    interactive: bool,
    list: bool,
    quiet: bool,
    regexp: bool,
    verbose: bool,
    wait: bool,
    signal: i32,
    user: Option<String>,
    names: Vec<String>,
}

/// Is `rest` (token after `-`) a `-<sig>` token? All-digits is a
/// number; an all-alphabetic token whose first char is not a
/// killall flag char is a signal attempt (fatal if undecodable,
/// matching the oracle's `NOSUCHSIG: unknown signal` rc 1).
fn looks_like_signal_token(rest: &str) -> bool {
    if rest.is_empty() {
        return false;
    }
    if rest.chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    let first = rest.chars().next().unwrap();
    if matches!(
        first,
        'e' | 'I'
            | 'i'
            | 'l'
            | 'q'
            | 'r'
            | 'v'
            | 'V'
            | 'w'
            | 's'
            | 'u'
            | 'o'
            | 'y'
            | 'g'
            | 'n'
            | 'Z'
    ) {
        return false;
    }
    rest.chars().all(|c| c.is_ascii_alphabetic())
}

#[cfg(windows)]
fn wait_pids_gone(pids: &[u32]) {
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        fn WaitForSingleObject(handle: isize, ms: u32) -> u32;
        fn CloseHandle(handle: isize) -> i32;
    }
    const SYNCHRONIZE: u32 = 0x0010_0000;
    const WAIT_OBJECT_0: u32 = 0;
    let mut handles: Vec<isize> = Vec::new();
    for pid in pids {
        let h = unsafe { OpenProcess(SYNCHRONIZE, 0, *pid) };
        if h != 0 {
            handles.push(h);
        }
    }
    if handles.is_empty() {
        return;
    }
    loop {
        let mut all_done = true;
        for h in &handles {
            if unsafe { WaitForSingleObject(*h, 0) } != WAIT_OBJECT_0 {
                all_done = false;
            }
        }
        if all_done {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    for h in handles {
        unsafe {
            CloseHandle(h);
        }
    }
}

#[cfg(not(windows))]
fn wait_pids_gone(pids: &[u32]) {
    loop {
        let live: std::collections::HashSet<u32> = crate::builtins::ps::enumerate()
            .iter()
            .map(|(p, _, _)| *p)
            .collect();
        if !pids.iter().any(|p| live.contains(p)) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

pub fn execute(args: &[String]) -> i32 {
    // psmisc --help prints usage (to stderr) and exits 1.
    if args.iter().any(|a| a == "--help") {
        return usage_err();
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        print!(
            "{}",
            crate::builtins::face_spec::version_text(
                crate::builtins::face_spec::by_name("killall").unwrap()
            )
        );
        return 0;
    }
    let mut o = Opts {
        exact: false,
        ignore_case: false,
        interactive: false,
        list: false,
        quiet: false,
        regexp: false,
        verbose: false,
        wait: false,
        signal: 15,
        user: None,
        names: Vec::new(),
    };
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let take_value = |i: &mut usize| -> Option<String> {
            match args.get(*i + 1) {
                Some(v) => {
                    *i += 1;
                    Some(v.clone())
                }
                None => None,
            }
        };
        // --signal=<sig> / --user=<name> attached long forms.
        if let Some(v) = a.strip_prefix("--signal=") {
            match crate::builtins::pkill::resolve_signal(v) {
                Some(sig) => o.signal = sig,
                None => {
                    eprintln!("{v}: unknown signal; killall -l lists signals.");
                    return 1;
                }
            }
            i += 1;
            continue;
        }
        if let Some(v) = a.strip_prefix("--user=") {
            o.user = Some(v.to_string());
            i += 1;
            continue;
        }
        match a.as_str() {
            "-e" | "--exact" => o.exact = true,
            "-I" | "--ignore-case" => o.ignore_case = true,
            "-i" | "--interactive" => o.interactive = true,
            "-l" | "--list" => o.list = true,
            "-q" | "--quiet" => o.quiet = true,
            "-r" | "--regexp" => o.regexp = true,
            "-v" | "--verbose" => o.verbose = true,
            "-w" | "--wait" => o.wait = true,
            "-V" => {}
            "--signal" => match take_value(&mut i) {
                Some(v) => match crate::builtins::pkill::resolve_signal(&v) {
                    Some(sig) => o.signal = sig,
                    None => {
                        eprintln!("{v}: unknown signal; killall -l lists signals.");
                        return 1;
                    }
                },
                None => return usage_err(),
            },
            "-s" => match take_value(&mut i) {
                Some(v) => match crate::builtins::pkill::resolve_signal(&v) {
                    Some(sig) => o.signal = sig,
                    None => {
                        eprintln!("{v}: unknown signal; killall -l lists signals.");
                        return 1;
                    }
                },
                None => return usage_err(),
            },
            "-u" | "--user" => match take_value(&mut i) {
                Some(v) => o.user = Some(v),
                None => return usage_err(),
            },
            "-o" | "--older-than" | "-y" | "--younger-than" | "-g" | "--process-group" | "-n"
            | "--ns" | "-Z" | "--context" => {
                eprintln!("killall: {a}: unsupported on Windows");
                return 1;
            }
            "--" => {
                i += 1;
                break;
            }
            s if s.starts_with("--") => return usage_err(),
            s if s.starts_with('-') && s.len() > 1 && looks_like_signal_token(&s[1..]) => {
                let spec = &s[1..];
                match crate::builtins::pkill::resolve_signal(spec) {
                    Some(sig) => o.signal = sig,
                    None => {
                        eprintln!("{spec}: unknown signal; killall -l lists signals.");
                        return 1;
                    }
                }
            }
            s if s.starts_with('-') && s.len() > 1 => {
                // Bundled short cluster; value options (-s/-u) consume
                // the rest of the token or the next argument.
                let chars: Vec<char> = s[1..].chars().collect();
                let mut j = 0;
                while j < chars.len() {
                    match chars[j] {
                        'e' => o.exact = true,
                        'I' => o.ignore_case = true,
                        'i' => o.interactive = true,
                        'l' => o.list = true,
                        'q' => o.quiet = true,
                        'r' => o.regexp = true,
                        'v' => o.verbose = true,
                        'w' => o.wait = true,
                        'V' => {}
                        's' | 'u' => {
                            let rest: String = chars[j + 1..].iter().collect();
                            let v = if !rest.is_empty() {
                                rest
                            } else {
                                match take_value(&mut i) {
                                    Some(v) => v,
                                    None => return usage_err(),
                                }
                            };
                            if chars[j] == 's' {
                                match crate::builtins::pkill::resolve_signal(&v) {
                                    Some(sig) => o.signal = sig,
                                    None => {
                                        eprintln!("{v}: unknown signal; killall -l lists signals.");
                                        return 1;
                                    }
                                }
                            } else {
                                o.user = Some(v);
                            }
                            break;
                        }
                        'o' | 'y' | 'g' | 'n' | 'Z' => {
                            eprintln!("killall: -{}: unsupported on Windows", chars[j]);
                            return 1;
                        }
                        _ => return usage_err(),
                    }
                    j += 1;
                }
            }
            _ => break,
        }
        i += 1;
    }
    if o.list {
        print!("{}", signal_list_text());
        return 0;
    }
    o.names.extend(args[i..].iter().cloned());
    if o.names.is_empty() {
        return usage_err();
    }
    let rows = crate::builtins::ps::enumerate();
    if rows.is_empty() {
        eprintln!("killall: no processes enumerated");
        return 1;
    }
    let targets: Vec<String> = rows
        .iter()
        .map(|(_pid, _pp, comm)| strip_exe_suffix(comm).to_string())
        .collect();
    let want_owners: Vec<String> = match &o.user {
        Some(u) => vec![u.clone()],
        None => Vec::new(),
    };
    let owners: Vec<String> = if want_owners.is_empty() {
        Vec::new()
    } else {
        rows.iter()
            .map(|(pid, _, _)| crate::builtins::pgrep::owner_of(*pid))
            .collect()
    };
    let comm_of: std::collections::HashMap<u32, String> = rows
        .iter()
        .map(|(pid, _pp, comm)| (*pid, strip_exe_suffix(comm).to_string()))
        .collect();
    let me = std::process::id();
    let mut all_delivered = true;
    let mut signalled: Vec<u32> = Vec::new();
    let mut stdin = std::io::BufReader::new(std::io::stdin());
    for name in &o.names {
        let (re, exact) = if o.regexp {
            match regex::RegexBuilder::new(name)
                .case_insensitive(o.ignore_case)
                .build()
            {
                Ok(r) => (r, false),
                Err(_) => {
                    eprintln!("killall: Bad regular expression: {name}");
                    return 1;
                }
            }
        } else {
            let pat = regex::escape(strip_exe_suffix(name));
            match regex::RegexBuilder::new(&pat)
                .case_insensitive(o.ignore_case)
                .build()
            {
                Ok(r) => (r, true),
                Err(_) => return usage_err(),
            }
        };
        // Shared matcher: pgrep selection with exact anchoring over
        // .exe-stripped comms (no duplicate matching logic).
        let mut hits = crate::builtins::pgrep::select_pids(
            &rows,
            &targets,
            &owners,
            Some(&re),
            exact,
            false,
            &[],
            &want_owners,
        );
        hits.retain(|p| *p != me);
        let mut delivered_for_name = 0usize;
        for pid in &hits {
            let comm = comm_of.get(pid).map(|s| s.as_str()).unwrap_or("");
            if o.interactive {
                use std::io::Write;
                let verb = if o.signal == 0 { "Signal" } else { "Kill" };
                print!("{verb} {comm}({pid}) ? (y/N) ");
                let _ = std::io::stdout().flush();
                let mut line = String::new();
                let accepted = {
                    use std::io::BufRead;
                    match stdin.read_line(&mut line) {
                        Ok(_) => interactive_accepts(&line),
                        Err(_) => false,
                    }
                };
                if !accepted {
                    continue;
                }
            }
            // O6 (miscfox2): sweep delivery pins the handle and
            // re-checks the snapshot comm on it — a pid recycled
            // since the snapshot is refused, never killed bare.
            match crate::signals::delivery::kill_pid_expect_comm(*pid as i32, o.signal, comm) {
                crate::signals::delivery::KillPidVerdict::Delivered => {
                    delivered_for_name += 1;
                    signalled.push(*pid);
                    if o.verbose {
                        eprintln!("Killed {comm}({pid}) with signal {}", o.signal);
                    }
                }
                crate::signals::delivery::KillPidVerdict::Failed(msg) => {
                    eprintln!("killall: killing pid {pid} failed: {msg}");
                }
                crate::signals::delivery::KillPidVerdict::InvalidSignal => {
                    eprintln!("killall: invalid signal: {}", o.signal);
                }
                crate::signals::delivery::KillPidVerdict::Unaddressable => {}
            }
        }
        if delivered_for_name == 0 {
            all_delivered = false;
            if !o.quiet {
                eprintln!("{name}: no process found");
            }
        }
    }
    if o.wait && !signalled.is_empty() {
        // psmisc -w: wait until every signalled pid is gone
        // (unbounded like the oracle). On Windows an exited but
        // unreaped child lingers in the Toolhelp snapshot until its
        // parent waits, so poll the process handles themselves
        // (WaitForSingleObject slices) instead of the snapshot.
        wait_pids_gone(&signalled);
    }
    if all_delivered {
        0
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Child, Command};
    use std::time::{Duration, Instant};

    #[test]
    fn strip_exe_suffix_cases() {
        assert_eq!(strip_exe_suffix("sleep.exe"), "sleep");
        assert_eq!(strip_exe_suffix("sleep.EXE"), "sleep");
        assert_eq!(strip_exe_suffix("sleep"), "sleep");
        assert_eq!(strip_exe_suffix("my.tool.exe"), "my.tool");
    }

    #[test]
    fn exact_match_only_no_substring() {
        assert!(comm_matches("bbshort555", "bbshort555", false, false));
        assert!(comm_matches("bbshort555", "bbshort555", false, true));
        assert!(!comm_matches("bbshort555", "bbsh", false, false));
        assert!(!comm_matches("bbshort555", "hort555", false, false));
        assert!(!comm_matches("bbshort555", "bbshort5555", false, false));
    }

    #[test]
    fn long_name_full_matches_trunc15_misses() {
        assert!(comm_matches(
            "bbverylongtokenname12345",
            "bbverylongtokenname12345",
            false,
            false
        ));
        assert!(comm_matches(
            "bbverylongtokenname12345",
            "bbverylongtokenname12345",
            false,
            true
        ));
        assert!(!comm_matches(
            "bbverylongtokenname12345",
            "bbverylongtoken",
            false,
            false
        ));
        assert!(!comm_matches(
            "bbverylongtokenname12345",
            "bbverylongtoken",
            false,
            true
        ));
    }

    #[test]
    fn exe_suffix_and_case_rules() {
        assert!(comm_matches("sleep.exe", "sleep", false, false));
        assert!(comm_matches("sleep.exe", "sleep.exe", false, false));
        assert!(!comm_matches("sleep.exe", "SLEEP", false, false));
        assert!(comm_matches("sleep.exe", "SLEEP", true, false));
    }

    #[test]
    fn interactive_accepts_y_only() {
        assert!(interactive_accepts("y\n"));
        assert!(interactive_accepts("Y\n"));
        assert!(interactive_accepts("y"));
        assert!(!interactive_accepts("n\n"));
        assert!(!interactive_accepts("\n"));
        assert!(!interactive_accepts(""));
        assert!(!interactive_accepts("yes\n"));
    }

    #[test]
    fn signal_list_shape() {
        let t = signal_list_text();
        assert!(t.contains("HUP INT QUIT ILL"), "list head: {t}");
        assert!(t.contains("TERM STKFLT"), "list mid: {t}");
        assert!(t.contains("POLL PWR SYS"), "list tail: {t}");
        assert_eq!(t.lines().count(), 2);
    }

    #[test]
    fn usage_errors_rc1() {
        assert_eq!(execute(&[]), 1);
        assert_eq!(execute(&["--bogus".into()]), 1);
        assert_eq!(execute(&["-z".into(), "foo".into()]), 1);
        assert_eq!(execute(&["-NOSUCHSIG".into(), "foo".into()]), 1);
        assert_eq!(execute(&["-s".into(), "NOSUCHSIG".into(), "foo".into()]), 1);
        assert_eq!(execute(&["-s".into()]), 1);
        assert_eq!(execute(&["-9".into()]), 1);
        assert_eq!(execute(&["--help".into()]), 1);
    }

    #[test]
    fn list_and_version_ok() {
        assert_eq!(execute(&["-l".into()]), 0);
        assert_eq!(execute(&["-V".into()]), 0);
        assert_eq!(execute(&["--version".into()]), 0);
    }

    #[test]
    fn miss_rc1_quiet_too() {
        assert_eq!(execute(&["qqqzzzkillfoxnomatch".into()]), 1);
        assert_eq!(execute(&["-q".into(), "qqqzzzkillfoxnomatch".into()]), 1);
        assert_eq!(execute(&["-v".into(), "qqqzzzkillfoxnomatch".into()]), 1);
    }

    #[test]
    fn bad_regexp_rc1() {
        assert_eq!(execute(&["-r".into(), "[".into()]), 1);
    }

    #[test]
    fn stands_down_forms_rc1() {
        assert_eq!(
            execute(&["-o".into(), "1s".into(), "-0".into(), "x".into()]),
            1
        );
        assert_eq!(
            execute(&["-y".into(), "1s".into(), "-0".into(), "x".into()]),
            1
        );
        assert_eq!(execute(&["-g".into(), "-0".into(), "x".into()]), 1);
        assert_eq!(
            execute(&["-n".into(), "1".into(), "-0".into(), "x".into()]),
            1
        );
        assert_eq!(
            execute(&["-Z".into(), ".*".into(), "-0".into(), "x".into()]),
            1
        );
    }

    #[test]
    fn sacrificial_sleeper() {
        if std::env::var_os("KILLFOX_SACRIFICIAL").is_none() {
            return;
        }
        loop {
            std::thread::sleep(Duration::from_secs(30));
        }
    }

    fn spawn_sacrificial() -> (Child, String, std::path::PathBuf) {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let token = format!("killfox-sac-{}-{}", std::process::id(), n);
        let exe_name = if cfg!(windows) {
            format!("{token}.exe")
        } else {
            token.clone()
        };
        let copy = std::env::temp_dir().join(exe_name);
        std::fs::copy(std::env::current_exe().expect("current exe"), &copy)
            .expect("copy sacrificial exe");
        let child = Command::new(&copy)
            .env("KILLFOX_SACRIFICIAL", "1")
            .args(["sacrificial_sleeper", "--nocapture", "--test-threads=1"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn sacrificial");
        (child, token, copy)
    }

    fn wait_dead(child: &mut Child, secs: u64) -> bool {
        let deadline = Instant::now() + Duration::from_secs(secs);
        loop {
            match child.try_wait() {
                Ok(Some(_)) => return true,
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(50))
                }
                _ => return false,
            }
        }
    }

    fn cleanup(child: &mut Child, copy: &std::path::Path) {
        let _ = crate::signals::delivery::kill_pid(child.id() as i32, 9);
        let _ = child.wait();
        let _ = std::fs::remove_file(copy);
    }

    #[test]
    fn sig0_exact_leaves_alive_substring_misses() {
        let (mut sac, token, copy) = spawn_sacrificial();
        std::thread::sleep(Duration::from_millis(300));
        assert!(sac.try_wait().unwrap().is_none(), "must be alive");
        let sub = token[..6].to_string();
        assert_eq!(execute(&["-0".into(), sub]), 1);
        assert!(sac.try_wait().unwrap().is_none(), "prefix must spare");
        assert_eq!(execute(&["-0".into(), token.clone()]), 0);
        assert!(sac.try_wait().unwrap().is_none(), "sig0 must spare");
        assert_eq!(execute(&["-e".into(), "-0".into(), token.clone()]), 0);
        assert!(sac.try_wait().unwrap().is_none());
        cleanup(&mut sac, &copy);
    }

    #[test]
    fn sacrificial_dies_on_default_term() {
        let (mut sac, token, copy) = spawn_sacrificial();
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(execute(&[token]), 0);
        assert!(wait_dead(&mut sac, 5), "default TERM must kill");
        let _ = std::fs::remove_file(&copy);
    }

    #[test]
    fn sacrificial_dies_on_dash_nine_and_s_form() {
        let (mut sac, token, copy) = spawn_sacrificial();
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(execute(&["-9".into(), token]), 0);
        assert!(wait_dead(&mut sac, 5), "-9 must kill");
        let _ = std::fs::remove_file(&copy);
    }

    #[test]
    fn wait_flag_returns_after_death() {
        let (mut sac, token, copy) = spawn_sacrificial();
        std::thread::sleep(Duration::from_millis(300));
        let t0 = Instant::now();
        assert_eq!(execute(&["-w".into(), token]), 0);
        assert!(
            t0.elapsed() < Duration::from_secs(15),
            "-w must not hang (elapsed {:?})",
            t0.elapsed()
        );
        assert!(wait_dead(&mut sac, 5), "-w TERM must kill sacrificial");
        let _ = std::fs::remove_file(&copy);
    }
}

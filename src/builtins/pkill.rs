//! `pkill` face (forkless native face, Lane AB successor to Lane X `pgrep`).
//!
//! Semantics (procps-ng 4.0.4 pkill, probed live via WSL script-file
//! oracle 2026-12-13, pkillfox-oracle-out.txt — sacrificial children
//! spawned by the oracle script only):
//! - Default signal TERM (15). Select via `-<sig>` (number or name,
//!   e.g. `-9`, `-KILL`, `-0`) or `--signal <sig>`. `-s` is `--session`
//!   in procps-ng, NOT a signal selector (`pkill -s TERM` = "invalid
//!   session id", exit 2) — the oracle settled this against the brief.
//! - Signal 0 is an existence probe: matched processes survive.
//! - `-e` prints `<comm> killed (pid <N>)` per matched process (also
//!   for signal 0). `-c` prints the match count AND still signals.
//! - Matching is pgrep's: ERE against comm (`-f`: full cmdline),
//!   `-x` exact, `-i` case-insensitive, `-P` ppid scope, `-u`/`-U`
//!   owner; pattern optional when other criteria are given.
//! - Exit codes: 0 = at least one signal delivered, 1 = no match (or
//!   no delivery succeeded), 2 = fatal (no criteria, bad regex,
//!   unknown option, undecodable signal name).
//! - Own pid is never signalled (procps excludes itself; with the
//!   interim shim the executor's cmdline contains the pattern).

/// Resolve a signal spec (number or name) to a signal number.
/// None = undecodable (fatal, exit 2). Delegates to the shared kill
/// machinery's decode (`signals::table::signal_number_from_spec`,
/// the GNU kill.def decode) so pkill and the `kill` builtin can never
/// disagree on what `TERM`/`9`/`0` mean.
pub(crate) fn resolve_signal(spec: &str) -> Option<i32> {
    crate::signals::table::signal_number_from_spec(spec)
}

struct Opts {
    full: bool,
    exact: bool,
    echo: bool,
    count: bool,
    ignore_case: bool,
    newest: bool,
    oldest: bool,
    ppids: Vec<u32>,
    want_owners: Vec<String>,
    pattern: Option<String>,
    signal: i32,
}

fn parse_pids(v: &str, opt: &str) -> Result<Vec<u32>, i32> {
    let mut out = Vec::new();
    for p in v.split(',') {
        match p.trim().parse::<u32>() {
            Ok(n) => out.push(n),
            Err(_) => {
                eprintln!("pkill: unknown {opt}: {p}");
                return Err(2);
            }
        }
    }
    Ok(out)
}

/// Is `rest` (token after `-`) a `-<sig>` signal token rather than a
/// short-flag cluster? procps getopt shape: all-digits is a number;
/// a name whose first char is not a flag char and which resolves (or
/// is all-alphabetic, i.e. an attempted name -> fatal downstream) is
/// a signal. Flag-first tokens (`-fx`, `-e`, `-P...`) stay clusters.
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
        'f' | 'x' | 'e' | 'c' | 'i' | 'n' | 'o' | 'P' | 'u' | 'U'
    ) {
        return false;
    }
    rest.chars().all(|c| c.is_ascii_alphabetic())
}

pub fn execute(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!(
            "{}",
            crate::builtins::face_spec::help_text(
                crate::builtins::face_spec::by_name("pkill").unwrap()
            )
        );
        return 0;
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        print!(
            "{}",
            crate::builtins::face_spec::version_text(
                crate::builtins::face_spec::by_name("pkill").unwrap()
            )
        );
        return 0;
    }
    let mut o = Opts {
        full: false,
        exact: false,
        echo: false,
        count: false,
        ignore_case: false,
        newest: false,
        oldest: false,
        ppids: Vec::new(),
        want_owners: Vec::new(),
        pattern: None,
        signal: 15,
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
                    eprintln!("pkill: option requires an argument -- '{name}'");
                    Err(2)
                }
            }
        };
        // --signal=<sig> attached long form.
        if let Some(v) = a.strip_prefix("--signal=") {
            match resolve_signal(v) {
                Some(sig) => o.signal = sig,
                None => {
                    eprintln!("pkill: unknown signal: {v}");
                    return 2;
                }
            }
            i += 1;
            continue;
        }
        match a.as_str() {
            "-f" | "--full" => o.full = true,
            "-x" | "--exact" => o.exact = true,
            "-e" | "--echo" => o.echo = true,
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
            "--signal" => match take_value("signal", &mut i) {
                Ok(v) => match resolve_signal(&v) {
                    Some(sig) => o.signal = sig,
                    None => {
                        eprintln!("pkill: unknown signal: {v}");
                        return 2;
                    }
                },
                Err(rc) => return rc,
            },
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
            "--" => {
                i += 1;
                break;
            }
            s if s.starts_with("--") => {
                eprintln!("pkill: unrecognized option '{s}'");
                return 2;
            }
            s if s.starts_with('-') && s.len() > 1 && looks_like_signal_token(&s[1..]) => {
                let spec = &s[1..];
                match resolve_signal(spec) {
                    Some(sig) => o.signal = sig,
                    None => {
                        eprintln!("pkill: unknown signal: {spec}");
                        return 2;
                    }
                }
            }
            s if s.starts_with('-') && s.len() > 1 => {
                // Bundled short cluster; value-taking options consume
                // the rest of the token or the next argument.
                let chars: Vec<char> = s[1..].chars().collect();
                let mut j = 0;
                while j < chars.len() {
                    match chars[j] {
                        'f' => o.full = true,
                        'x' => o.exact = true,
                        'e' => o.echo = true,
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
                        'P' | 'u' | 'U' => {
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
                                _ => o
                                    .want_owners
                                    .extend(v.split(',').map(|s| s.trim().to_string())),
                            }
                            break;
                        }
                        other => {
                            eprintln!("pkill: invalid option -- '{other}'");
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
            eprintln!("pkill: extra operand: {}", args[i + 1]);
            return 2;
        }
        o.pattern = Some(args[i].clone());
    }
    if o.pattern.is_none() && o.ppids.is_empty() && o.want_owners.is_empty() {
        eprintln!("pkill: no matching criteria specified");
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
                    eprintln!("pkill: regex error: {e}");
                    return 2;
                }
            }
        }
        None => None,
    };
    let rows = crate::builtins::ps::enumerate();
    if rows.is_empty() {
        eprintln!("pkill: no processes enumerated");
        return 2;
    }
    let targets: Vec<String> = rows
        .iter()
        .map(|(pid, _pp, comm)| {
            if o.full {
                crate::builtins::pgrep::full_cmdline(*pid).unwrap_or_else(|| comm.clone())
            } else {
                comm.clone()
            }
        })
        .collect();
    let owners: Vec<String> = if o.want_owners.is_empty() {
        Vec::new()
    } else {
        rows.iter()
            .map(|(pid, _, _)| crate::builtins::pgrep::owner_of(*pid))
            .collect()
    };
    // Shared matcher: same selection as pgrep (no duplicate logic).
    let mut hits = crate::builtins::pgrep::select_pids(
        &rows,
        &targets,
        &owners,
        re.as_ref(),
        o.exact,
        false,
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
    // Never signal ourselves: procps excludes its own pid, and under
    // the interim shim our cmdline literally contains the pattern.
    let me = std::process::id();
    hits.retain(|p| *p != me);
    if o.count {
        println!("{}", hits.len());
    }
    if hits.is_empty() {
        return 1;
    }
    let comm_of: std::collections::HashMap<u32, String> = rows
        .iter()
        .map(|(pid, _pp, comm)| (*pid, comm.clone()))
        .collect();
    let mut delivered = 0usize;
    for pid in &hits {
        let comm = comm_of.get(pid).map(|s| s.as_str()).unwrap_or("");
        // O6 (miscfox2): comm-mode sweeps pin the handle and
        // re-check the snapshot comm on it — a pid recycled since
        // the snapshot is refused, never killed bare. Full-cmdline
        // (`-f`) matches argv text, not the image, so it keeps the
        // plain verified-handle delivery.
        let verdict = if o.full {
            crate::signals::delivery::kill_pid(*pid as i32, o.signal)
        } else {
            crate::signals::delivery::kill_pid_expect_comm(*pid as i32, o.signal, comm)
        };
        match verdict {
            crate::signals::delivery::KillPidVerdict::Delivered => {
                delivered += 1;
                if o.echo {
                    println!("{comm} killed (pid {pid})");
                }
            }
            crate::signals::delivery::KillPidVerdict::Failed(msg) => {
                eprintln!("pkill: killing pid {pid} failed: {msg}");
            }
            crate::signals::delivery::KillPidVerdict::InvalidSignal => {
                eprintln!("pkill: invalid signal: {}", o.signal);
            }
            crate::signals::delivery::KillPidVerdict::Unaddressable => {}
        }
    }
    if delivered > 0 {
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

    fn rows() -> Vec<(u32, u32, String)> {
        vec![
            (10, 1, "bash".into()),
            (11, 10, "bashful".into()),
            (12, 1, "python3".into()),
        ]
    }

    #[test]
    fn resolve_signal_names_and_numbers() {
        assert_eq!(resolve_signal("TERM"), Some(15));
        assert_eq!(resolve_signal("15"), Some(15));
        assert_eq!(resolve_signal("KILL"), Some(9));
        assert_eq!(resolve_signal("9"), Some(9));
        assert_eq!(resolve_signal("0"), Some(0));
        assert_eq!(resolve_signal("SIGTERM"), Some(15));
    }

    #[test]
    fn resolve_signal_invalid_is_none() {
        assert_eq!(resolve_signal("NOSUCHSIG"), None);
        assert_eq!(resolve_signal("999"), None);
        assert_eq!(resolve_signal(""), None);
    }

    #[test]
    fn select_reuse_name_match() {
        let r = rows();
        let targets: Vec<String> = r.iter().map(|x| x.2.clone()).collect();
        let owners: Vec<String> = r.iter().map(|_| "1000".into()).collect();
        let re = regex::Regex::new("bash").unwrap();
        assert_eq!(
            crate::builtins::pgrep::select_pids(
                &r,
                &targets,
                &owners,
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
    fn select_reuse_exact_and_ppid_scope() {
        let r = rows();
        let targets: Vec<String> = r.iter().map(|x| x.2.clone()).collect();
        let owners: Vec<String> = vec![];
        let re = regex::Regex::new("bash").unwrap();
        assert_eq!(
            crate::builtins::pgrep::select_pids(
                &r,
                &targets,
                &owners,
                Some(&re),
                true,
                false,
                &[],
                &[]
            ),
            vec![10]
        );
        assert_eq!(
            crate::builtins::pgrep::select_pids(
                &r,
                &targets,
                &owners,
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
    fn no_criteria_is_fatal() {
        assert_eq!(execute(&[]), 2);
        assert_eq!(execute(&["-9".into()]), 2);
        assert_eq!(execute(&["--signal".into(), "9".into()]), 2);
    }

    #[test]
    fn invalid_signal_is_fatal() {
        assert_eq!(
            execute(&[
                "--signal".into(),
                "NOSUCHSIG".into(),
                "-f".into(),
                "pkillfoxnomatchzz".into()
            ]),
            2
        );
        assert_eq!(execute(&["--signal".into()]), 2);
        assert_eq!(
            execute(&["-NOSUCHSIG".into(), "pkillfoxnomatchzz".into()]),
            2
        );
    }

    #[test]
    fn no_match_exit_1() {
        assert_eq!(execute(&["qqqzzzpkillfoxnomatch".into()]), 1);
        assert_eq!(execute(&["-x".into(), "qqqzzzpkillfoxnomatch".into()]), 1);
        assert_eq!(execute(&["-P".into(), "999999".into()]), 1);
    }

    #[test]
    fn unknown_option_and_bad_regex_fatal() {
        assert_eq!(execute(&["--bogus".into(), "x".into()]), 2);
        assert_eq!(execute(&["-l".into(), "bash".into()]), 2);
        assert_eq!(execute(&["[".into()]), 2);
    }

    /// Sacrificial sleeper: when re-exec'd as the child (env set) this
    /// "test" loops; as a normal test it returns instantly. Its cmdline
    /// carries the unique token `sacrificial_sleeper`.
    #[test]
    fn sacrificial_sleeper() {
        if std::env::var_os("PKILLFOX_SACRIFICIAL").is_none() {
            return;
        }
        loop {
            std::thread::sleep(Duration::from_secs(30));
        }
    }

    fn spawn_sacrificial() -> (Child, String, std::path::PathBuf) {
        // Windows QueryFullProcessImageNameW/full-cmdline exposes the
        // image path only (pgrep face), so the token must live in the
        // exe filename: spawn a uniquely-named copy of this test binary.
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let token = format!("pkillfox-sac-{}-{}", std::process::id(), n);
        let exe_name = if cfg!(windows) {
            format!("{token}.exe")
        } else {
            token.clone()
        };
        let copy = std::env::temp_dir().join(exe_name);
        std::fs::copy(std::env::current_exe().expect("current exe"), &copy)
            .expect("copy sacrificial exe");
        let child = Command::new(&copy)
            .env("PKILLFOX_SACRIFICIAL", "1")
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
    fn signal_zero_leaves_sacrificial_alive() {
        let (mut sac, token, copy) = spawn_sacrificial();
        std::thread::sleep(Duration::from_millis(300));
        assert!(
            sac.try_wait().unwrap().is_none(),
            "sacrificial must be alive"
        );
        let rc = execute(&["-0".into(), "-f".into(), token.clone()]);
        assert_eq!(rc, 0);
        assert!(
            sac.try_wait().unwrap().is_none(),
            "signal 0 must not kill the sacrificial child"
        );
        cleanup(&mut sac, &copy);
    }

    #[test]
    fn sacrificial_dies_on_default_term() {
        let (mut sac, token, copy) = spawn_sacrificial();
        std::thread::sleep(Duration::from_millis(300));
        let rc = execute(&["-f".into(), token]);
        assert_eq!(rc, 0);
        assert!(wait_dead(&mut sac, 5), "default TERM must kill sacrificial");
        let _ = std::fs::remove_file(&copy);
    }

    #[test]
    fn sacrificial_dies_on_dash_nine() {
        let (mut sac, token, copy) = spawn_sacrificial();
        std::thread::sleep(Duration::from_millis(300));
        let rc = execute(&["-9".into(), "-f".into(), token]);
        assert_eq!(rc, 0);
        assert!(wait_dead(&mut sac, 5), "-9 must kill sacrificial");
        let _ = std::fs::remove_file(&copy);
    }

    #[test]
    fn ppid_scope_spares_and_kills_sacrificial() {
        let (mut sac, token, copy) = spawn_sacrificial();
        std::thread::sleep(Duration::from_millis(300));
        let rc = execute(&["-P".into(), "999999".into(), "-f".into(), token.clone()]);
        assert_eq!(rc, 1);
        assert!(
            sac.try_wait().unwrap().is_none(),
            "wrong -P parent must spare the sacrificial child"
        );
        let me = std::process::id().to_string();
        let rc = execute(&["-P".into(), me, "-f".into(), token]);
        assert_eq!(rc, 0);
        assert!(
            wait_dead(&mut sac, 5),
            "correct -P parent must deliver TERM to sacrificial"
        );
        let _ = std::fs::remove_file(&copy);
    }
}

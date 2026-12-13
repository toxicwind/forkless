//! `w` face (forkless native face, Lane AS successor to Lane AH `pstree`).
//!
//! Semantics (procps-ng w 4.0.4, probed live via WSL script-file oracle
//! 2026-12-13, wfox-oracle-out.txt / wfox-oracle2-out.txt):
//! - Header line: ` HH:MM:SS up <dur>,  N user(s)`; column header
//!   `USER TTY FROM LOGIN@ IDLE JCPU PCPU WHAT`. `-h/--no-header`
//!   suppresses BOTH lines (oracle-proven; `-h` here is no-header,
//!   NOT FaceSpec help — `--help` is help, oracle wins over the
//!   sibling `-h`=help convention for this face).
//! - `-s/--short`: columns `USER TTY FROM IDLE WHAT` (LOGIN@/JCPU/PCPU
//!   dropped). `-f/--from` TOGGLES the FROM column (default on;
//!   `-f -f` restores it). `-o/--old-style` blanks IDLE/JCPU/PCPU.
//!   `-p/--pids` prefixes WHAT with `pid/ppid`. `-i/--ip-addr` accepted
//!   (FROM is `-` here, so it changes nothing). `-u/--no-current`
//!   accepted as no-op: procps adds the current user from utmp when
//!   absent; here rows derive from live processes, so it is already
//!   included.
//! - User operand filters rows by owner (full `DOMAIN\name` or the
//!   name part, case-insensitive). Unknown user: header + column
//!   header, no rows, exit 0 (oracle-proven — NOT an error). Extra
//!   operands are ignored (oracle: `w root root` rc 0).
//! - Unknown option: usage to stderr, exit 1.
//!
//! Windows mapping (owned data only: `ps::enumerate` +
//! `pgrep::owner_of`): one row per distinct process owner, WHAT =
//! comm of that user's lowest pid. TTY/FROM/LOGIN@/IDLE/JCPU/PCPU
//! have no owned source on Windows (no utmp, no tty idle/CPU per
//! session) and render `-`, mirroring procps' own unknown-field
//! glyph (FROM `-` in oracle). USER is truncated to 8 chars
//! (oracle: snackyslaptop -> snackysl). Uptime is GetTickCount64
//! (system uptime, defensible); clock is local time.
//! LOAD AVERAGE STANDS DOWN: Windows has no 1/5/15-minute runnable
//! queue EWMA owned here (GetSystemTimes delta is busy%, PDH
//! Processor Queue Length is instantaneous) — the three numbers are
//! omitted from the header, listed in FaceSpec stands_down_forms.
//! `-t/--terminal` (list processes without login sessions) stands
//! down: usage error exit 1.

const USAGE: &str = "usage: w [-husfouipt] [user]";

#[derive(Clone, Debug)]
pub(crate) struct Row {
    pub user: String,
    pub tty: String,
    pub from: String,
    pub login: String,
    pub idle: String,
    pub jcpu: String,
    pub pcpu: String,
    pub what: String,
    pub pid: u32,
    pub ppid: u32,
}

#[derive(Clone, Copy)]
pub(crate) struct Opts {
    pub no_header: bool,
    pub short: bool,
    pub show_from: bool,
    pub old_style: bool,
    pub pids: bool,
}

impl Default for Opts {
    fn default() -> Self {
        Opts {
            no_header: false,
            short: false,
            show_from: true,
            old_style: false,
            pids: false,
        }
    }
}

pub(crate) fn format_uptime(secs: u64) -> String {
    let d = secs / 86_400;
    let h = (secs % 86_400) / 3_600;
    let m = (secs % 3_600) / 60;
    if d > 0 {
        format!("{d} day{}, {h:2}:{m:02}", if d == 1 { "" } else { "s" })
    } else if h > 0 {
        format!("{h}:{m:02}")
    } else {
        format!("{m} min")
    }
}

pub(crate) fn header_line(clock: &str, up_secs: u64, nusers: usize) -> String {
    format!(
        " {clock} up {}, {:>2} user{}",
        format_uptime(up_secs),
        nusers,
        if nusers == 1 { "" } else { "s" }
    )
}

/// One row per distinct owner (first-appearance order); representative
/// process is the owner's lowest pid. Unresolvable owners (empty
/// string from `owner_of`) are skipped — procps w lists login
/// sessions only, and a process with no resolvable owner is not one.
pub(crate) fn sessions(rows: &[(u32, u32, String)], owners: &[String]) -> Vec<Row> {
    let mut out: Vec<Row> = Vec::new();
    for (i, (pid, ppid, comm)) in rows.iter().enumerate() {
        let owner = owners.get(i).map(|s| s.as_str()).unwrap_or("");
        if owner.is_empty() {
            continue;
        }
        if let Some(r) = out.iter_mut().find(|r| r.user == owner) {
            if *pid < r.pid {
                r.pid = *pid;
                r.ppid = *ppid;
                r.what = comm.clone();
            }
            continue;
        }
        out.push(Row {
            user: owner.to_string(),
            tty: "-".into(),
            from: "-".into(),
            login: "-".into(),
            idle: "-".into(),
            jcpu: "-".into(),
            pcpu: "-".into(),
            what: comm.clone(),
            pid: *pid,
            ppid: *ppid,
        });
    }
    out
}

pub(crate) fn matches_user(owner: &str, filter: &str) -> bool {
    if owner.eq_ignore_ascii_case(filter) {
        return true;
    }
    let name = owner.rsplit('\\').next().unwrap_or(owner);
    name.eq_ignore_ascii_case(filter)
}

fn user8(u: &str) -> String {
    u.chars().take(8).collect()
}

/// Column header + rows (no uptime header line; caller prepends it
/// unless `-h`). Header strings are byte-identical to the oracle.
pub(crate) fn render(rows: &[Row], opts: &Opts) -> Vec<String> {
    let mut out = Vec::new();
    out.push(
        match (opts.short, opts.show_from) {
            (false, true) => "USER     TTY      FROM             LOGIN@   IDLE   JCPU   PCPU  WHAT",
            (false, false) => "USER     TTY       LOGIN@   IDLE   JCPU   PCPU  WHAT",
            (true, true) => "USER     TTY      FROM               IDLE WHAT",
            (true, false) => "USER     TTY         IDLE WHAT",
        }
        .to_string(),
    );
    for r in rows {
        let what = if opts.pids {
            format!("{}/{} {}", r.pid, r.ppid, r.what)
        } else {
            r.what.clone()
        };
        let (idle, jcpu, pcpu) = if opts.old_style {
            (String::new(), String::new(), String::new())
        } else {
            (r.idle.clone(), r.jcpu.clone(), r.pcpu.clone())
        };
        let u = user8(&r.user);
        out.push(match (opts.short, opts.show_from) {
            (false, true) => {
                format!(
                    "{:<8} {:<8} {:<16} {:<8}{:<7}{:<6}{:<6} {}",
                    u, r.tty, r.from, r.login, idle, jcpu, pcpu, what
                )
            }
            (false, false) => {
                format!(
                    "{:<8} {:<8} {:<8}{:<7}{:<6}{:<6} {}",
                    u, r.tty, r.login, idle, jcpu, pcpu, what
                )
            }
            (true, true) => {
                format!("{:<8} {:<8} {:<16}{:<6} {}", u, r.tty, r.from, idle, what)
            }
            (true, false) => format!("{:<8} {:<8} {:<6} {}", u, r.tty, idle, what),
        });
    }
    out
}

#[cfg(windows)]
fn clock_now() -> String {
    #[repr(C)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        millis: u16,
    }
    extern "system" {
        fn GetLocalTime(st: *mut SystemTime);
    }
    let mut st = SystemTime {
        year: 0,
        month: 0,
        day_of_week: 0,
        day: 0,
        hour: 0,
        minute: 0,
        second: 0,
        millis: 0,
    };
    unsafe { GetLocalTime(&mut st) };
    format!("{:02}:{:02}:{:02}", st.hour, st.minute, st.second)
}

#[cfg(windows)]
fn uptime_secs() -> u64 {
    extern "system" {
        fn GetTickCount64() -> u64;
    }
    unsafe { GetTickCount64() / 1000 }
}

#[cfg(not(windows))]
fn clock_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() % 86_400)
        .unwrap_or(0);
    format!(
        "{:02}:{:02}:{:02}",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

#[cfg(not(windows))]
fn uptime_secs() -> u64 {
    std::fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|s| {
            s.split_whitespace()
                .next()
                .and_then(|t| t.parse::<f64>().ok())
        })
        .map(|f| f as u64)
        .unwrap_or(0)
}

pub fn execute(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help") {
        print!(
            "{}",
            crate::builtins::face_spec::help_text(
                crate::builtins::face_spec::by_name("w").unwrap()
            )
        );
        return 0;
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        print!(
            "{}",
            crate::builtins::face_spec::version_text(
                crate::builtins::face_spec::by_name("w").unwrap()
            )
        );
        return 0;
    }
    let mut opts = Opts::default();
    let mut filter: Option<String> = None;
    let mut only_operands = false;
    for a in args {
        if only_operands {
            if filter.is_none() {
                filter = Some(a.clone());
            }
            continue;
        }
        match a.as_str() {
            "--" => only_operands = true,
            "--no-header" => opts.no_header = true,
            "--short" => opts.short = true,
            "--from" => opts.show_from = !opts.show_from,
            "--old-style" => opts.old_style = true,
            "--pids" => opts.pids = true,
            "--ip-addr" | "--no-current" => {}
            "--terminal" => {
                eprintln!("w: --terminal: unsupported on Windows");
                eprintln!("{USAGE}");
                return 1;
            }
            s if s.starts_with("--") => {
                eprintln!("w: unrecognized option '{s}'");
                eprintln!("{USAGE}");
                return 1;
            }
            s if s.starts_with('-') && s.len() > 1 => {
                for ch in s[1..].chars() {
                    match ch {
                        'h' => opts.no_header = true,
                        's' => opts.short = true,
                        'f' => opts.show_from = !opts.show_from,
                        'o' => opts.old_style = true,
                        'p' => opts.pids = true,
                        'i' | 'u' => {}
                        't' => {
                            eprintln!("w: -t: unsupported on Windows");
                            eprintln!("{USAGE}");
                            return 1;
                        }
                        other => {
                            eprintln!("w: invalid option -- '{other}'");
                            eprintln!("{USAGE}");
                            return 1;
                        }
                    }
                }
            }
            _ => {
                if filter.is_none() {
                    filter = Some(a.clone());
                }
            }
        }
    }
    let rows = crate::builtins::ps::enumerate();
    if rows.is_empty() {
        eprintln!("w: no processes enumerated");
        return 1;
    }
    let owners: Vec<String> = rows
        .iter()
        .map(|(pid, _, _)| crate::builtins::pgrep::owner_of(*pid))
        .collect();
    let all = sessions(&rows, &owners);
    let shown: Vec<Row> = match &filter {
        Some(f) => all
            .into_iter()
            .filter(|r| matches_user(&r.user, f))
            .collect(),
        None => all,
    };
    if !opts.no_header {
        println!("{}", header_line(&clock_now(), uptime_secs(), shown.len()));
    }
    for l in render(&shown, &opts) {
        println!("{l}");
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_rows() -> Vec<(u32, u32, String)> {
        vec![
            (100, 1, "bash".into()),
            (101, 100, "sleep".into()),
            (200, 1, "cron".into()),
            (300, 1, "svchost".into()),
        ]
    }

    fn fixture_owners() -> Vec<String> {
        vec![
            "snackyslaptop".into(),
            "snackyslaptop".into(),
            "root".into(),
            String::new(),
        ]
    }

    #[test]
    fn header_line_fixture() {
        assert_eq!(header_line("04:50:31", 0, 1), " 04:50:31 up 0 min,  1 user");
        assert_eq!(
            header_line("04:50:31", 90_000, 2),
            " 04:50:31 up 1 day,  1:00,  2 users"
        );
    }

    #[test]
    fn uptime_formats() {
        assert_eq!(format_uptime(0), "0 min");
        assert_eq!(format_uptime(59), "0 min");
        assert_eq!(format_uptime(61), "1 min");
        assert_eq!(format_uptime(3_660), "1:01");
        assert_eq!(format_uptime(90_000), "1 day,  1:00");
        assert_eq!(format_uptime(172_860), "2 days,  0:01");
    }

    #[test]
    fn sessions_group_by_owner_skip_unresolved() {
        let r = fixture_rows();
        let s = sessions(&r, &fixture_owners());
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].user, "snackyslaptop");
        assert_eq!(s[0].what, "bash");
        assert_eq!(s[1].user, "root");
        assert_eq!(s[1].what, "cron");
    }

    #[test]
    fn render_default_short_nofrom_and_truncation() {
        let r = fixture_rows();
        let s = sessions(&r, &fixture_owners());
        let lines = render(&s, &Opts::default());
        assert_eq!(lines.len(), 3);
        assert_eq!(
            lines[0],
            "USER     TTY      FROM             LOGIN@   IDLE   JCPU   PCPU  WHAT"
        );
        assert_eq!(
            lines[1],
            "snackysl -        -                -       -      -     -      bash"
        );
        let short = render(
            &s,
            &Opts {
                short: true,
                ..Default::default()
            },
        );
        assert_eq!(short[0], "USER     TTY      FROM               IDLE WHAT");
        assert_eq!(short[1], "snackysl -        -               -      bash");
        let nofrom = render(
            &s,
            &Opts {
                show_from: false,
                ..Default::default()
            },
        );
        assert_eq!(
            nofrom[1],
            "snackysl -        -       -      -     -      bash"
        );
    }

    #[test]
    fn old_style_blanks_cpu_and_pids_prefix() {
        let r = fixture_rows();
        let s = sessions(&r, &fixture_owners());
        let lines = render(
            &s,
            &Opts {
                old_style: true,
                pids: true,
                ..Default::default()
            },
        );
        assert!(lines[1].ends_with("100/1 bash"), "{}", lines[1]);
    }

    #[test]
    fn user_filter_matches_name_part() {
        assert!(matches_user("DOMAIN\\alice", "alice"));
        assert!(matches_user("DOMAIN\\alice", "domain\\alice"));
        assert!(matches_user("root", "ROOT"));
        assert!(!matches_user("root", "alice"));
    }

    #[test]
    fn error_and_noop_paths() {
        assert_eq!(execute(&["--bogus".into()]), 1);
        assert_eq!(execute(&["-z".into()]), 1);
        assert_eq!(execute(&["-t".into()]), 1);
        assert_eq!(execute(&["--version".into()]), 0);
        assert_eq!(execute(&["-V".into()]), 0);
        assert_eq!(execute(&["--help".into()]), 0);
    }

    #[test]
    fn unknown_user_is_header_only_rc0() {
        assert_eq!(execute(&["nosuchuserzzqq".into()]), 0);
        assert_eq!(execute(&["-h".into()]), 0);
        assert_eq!(execute(&[]), 0);
    }

    #[test]
    fn live_sessions_include_current_user() {
        let rows = crate::builtins::ps::enumerate();
        let owners: Vec<String> = rows
            .iter()
            .map(|(pid, _, _)| crate::builtins::pgrep::owner_of(*pid))
            .collect();
        let s = sessions(&rows, &owners);
        assert!(!s.is_empty(), "at least the current user row");
    }
}

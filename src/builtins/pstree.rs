//! `pstree` face (forkless native face, Lane AH successor to Lane AB `pkill`).
//!
//! Semantics (psmisc pstree 23.7, probed live via WSL script-file oracle
//! 2026-12-13, pstreefox-oracle-out.txt / pstreefox-oracle2-out.txt):
//! - Default: tree rooted at PID 1; identical leaf subtrees compacted
//!   (`2*[sleep]`); single-child chains inline (`a---b---c`); children
//!   sorted by comm (pid tiebreak), `-n` sorts numerically by pid.
//! - `-p` shows `(pid)` after comm AND implies `-c` (compact-not:
//!   no compaction). `-c` alone disables compaction, same alpha sort.
//! - `-a` shows arguments: label becomes the full cmdline, or
//!   `comm,pid args` with `-p`; every child on its own line (no inline
//!   chains), fixed 2-space indent per level. `-a` also disables
//!   compaction (oracle2: duplicate `sleep 71` lines uncompacted).
//! - PID operand = subtree root. No-such pid: empty output, exit 0
//!   (oracle-proven psmisc behaviour). Non-numeric operand is a USER
//!   name: `No such user name: X` exit 1 when unknown. Two operands:
//!   usage, exit 1. Unknown option: usage, exit 1.
//! - Threads (`{name}` leaves), `-u` uid transitions, `-T/-t`, `-g`,
//!   `-s`, `-l`, `-Z`, `-S`, `-G/-U` glyphs, `-l` truncation and
//!   USER-rooted forests beyond the unknown-user error are EXCLUDED:
//!   Toolhelp/proc enumeration here carries no thread or uid-change
//!   data. On Windows there is no PID 1; forest roots are processes
//!   whose ppid is 0 or absent from the snapshot (orphans).
//! `--version`/`--help` follow the FaceSpec faces (sibling convention;
//! psmisc `-h` is highlight-all, deliberately not claimed).

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) struct RenderOpts {
    pub show_pids: bool,
    pub arguments: bool,
    pub compact_not: bool,
    pub numeric_sort: bool,
}

impl RenderOpts {
    pub(crate) fn compaction_on(self) -> bool {
        !self.compact_not && !self.show_pids && !self.arguments
    }
}

/// Label for one process under `opts`. `full` is the full cmdline when
/// available (`pgrep::full_cmdline`); falls back to `comm`.
pub(crate) fn make_label(pid: u32, comm: &str, full: Option<&str>, opts: RenderOpts) -> String {
    if opts.arguments {
        if opts.show_pids {
            // `comm,pid args`: strip a leading comm token from the
            // cmdline when present (linux `/proc` cmdline starts with
            // it; Windows full image path ends with it -> no args).
            let args = full
                .map(|f| {
                    let f = f.trim();
                    if f.len() >= comm.len() && f[..comm.len()].eq_ignore_ascii_case(comm) {
                        f[comm.len()..].trim_start()
                    } else {
                        ""
                    }
                })
                .unwrap_or("");
            return if args.is_empty() {
                format!("{comm},{pid}")
            } else {
                format!("{comm},{pid} {args}")
            };
        }
        return full
            .map(|f| f.trim().to_string())
            .filter(|f| !f.is_empty())
            .unwrap_or_else(|| comm.to_string());
    }
    if opts.show_pids {
        format!("{comm}({pid})")
    } else {
        comm.to_string()
    }
}

/// ppid -> child pids adjacency for the snapshot rows.
pub(crate) fn build_children(
    rows: &[(u32, u32, String)],
) -> std::collections::HashMap<u32, Vec<u32>> {
    let mut out: std::collections::HashMap<u32, Vec<u32>> = std::collections::HashMap::new();
    for (pid, ppid, _comm) in rows {
        out.entry(*ppid).or_default().push(*pid);
    }
    out
}

#[derive(Clone, Debug)]
enum Kid {
    Real(u32),
    Compact(String, Vec<u32>),
}

struct Ctx<'a> {
    comm: std::collections::HashMap<u32, String>,
    children: std::collections::HashMap<u32, Vec<u32>>,
    labels: &'a std::collections::HashMap<u32, String>,
    opts: RenderOpts,
}

impl<'a> Ctx<'a> {
    fn label(&self, pid: u32) -> String {
        self.labels
            .get(&pid)
            .cloned()
            .unwrap_or_else(|| self.comm.get(&pid).cloned().unwrap_or_default())
    }

    fn sort_pids(&self, pids: &mut [u32]) {
        if self.opts.numeric_sort {
            pids.sort_unstable();
        } else {
            pids.sort_by(|a, b| {
                let ca = self.comm.get(a).cloned().unwrap_or_default();
                let cb = self.comm.get(b).cloned().unwrap_or_default();
                ca.cmp(&cb).then(a.cmp(b))
            });
        }
    }

    fn raw_kids(&self, pid: u32, visited: &std::collections::HashSet<u32>) -> Vec<u32> {
        let mut kids: Vec<u32> = self
            .children
            .get(&pid)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|k| !visited.contains(k))
            .collect();
        self.sort_pids(&mut kids);
        kids
    }

    fn effective_kids(&self, pid: u32, visited: &std::collections::HashSet<u32>) -> Vec<Kid> {
        let raw = self.raw_kids(pid, visited);
        if !self.opts.compaction_on() {
            return raw.into_iter().map(Kid::Real).collect();
        }
        // Compact identical leaf siblings: N*[label].
        let mut groups: std::collections::HashMap<String, Vec<u32>> =
            std::collections::HashMap::new();
        let mut out: Vec<Kid> = Vec::new();
        for k in raw {
            let is_leaf = self
                .children
                .get(&k)
                .map(|g| g.iter().all(|c| visited.contains(c)))
                .unwrap_or(true);
            if is_leaf {
                groups.entry(self.label(k)).or_default().push(k);
            } else {
                out.push(Kid::Real(k));
            }
        }
        for (lab, members) in groups {
            if members.len() > 1 {
                out.push(Kid::Compact(lab, members));
            } else {
                out.push(Kid::Real(members[0]));
            }
        }
        let key = |kid: &Kid| -> (String, u32) {
            match kid {
                Kid::Real(p) => (self.comm.get(p).cloned().unwrap_or_default(), *p),
                Kid::Compact(lab, members) => {
                    (lab.clone(), members.iter().min().copied().unwrap_or(0))
                }
            }
        };
        if self.opts.numeric_sort {
            out.sort_by_key(|k| key(k).1);
        } else {
            out.sort_by(|a, b| key(a).cmp(&key(b)));
        }
        out
    }

    fn draw_kid(&self, kid: &Kid, visited: &mut std::collections::HashSet<u32>) -> Vec<String> {
        match kid {
            Kid::Real(p) => self.draw(*p, visited),
            Kid::Compact(lab, members) => {
                for m in members {
                    visited.insert(*m);
                }
                vec![format!("{}*[{}]", members.len(), lab)]
            }
        }
    }

    fn draw(&self, pid: u32, visited: &mut std::collections::HashSet<u32>) -> Vec<String> {
        visited.insert(pid);
        let label = self.label(pid);
        if self.opts.arguments {
            return self.draw_args(pid, &label, visited);
        }
        let kids = self.effective_kids(pid, visited);
        if kids.is_empty() {
            return vec![label];
        }
        let lw = label.chars().count();
        if kids.len() == 1 {
            let sub = self.draw_kid(&kids[0], visited);
            let mut out = vec![format!("{}---{}", label, sub[0])];
            for l in &sub[1..] {
                out.push(format!("{}{}", " ".repeat(lw + 3), l));
            }
            return out;
        }
        let mut out = Vec::new();
        let n = kids.len();
        for (i, kid) in kids.iter().enumerate() {
            let last = i + 1 == n;
            let sub = self.draw_kid(kid, visited);
            if i == 0 {
                out.push(format!("{}-+-{}", label, sub[0]));
            } else {
                out.push(format!(
                    "{}{}{}",
                    " ".repeat(lw + 1),
                    if last { "`-" } else { "|-" },
                    sub[0]
                ));
            }
            let rest_prefix = format!("{}{} ", " ".repeat(lw + 1), if last { " " } else { "|" });
            for l in &sub[1..] {
                out.push(format!("{}{}", rest_prefix, l));
            }
        }
        out
    }

    fn draw_args(
        &self,
        pid: u32,
        label: &str,
        visited: &mut std::collections::HashSet<u32>,
    ) -> Vec<String> {
        let kids = self.raw_kids(pid, visited);
        if kids.is_empty() {
            return vec![label.to_string()];
        }
        let mut out = vec![label.to_string()];
        let n = kids.len();
        for (i, k) in kids.iter().enumerate() {
            let last = i + 1 == n;
            let sub = self.draw(*k, visited);
            out.push(format!("  {}{}", if last { "`-" } else { "|-" }, sub[0]));
            let rest_prefix = if last {
                "    ".to_string()
            } else {
                "  | ".to_string()
            };
            for l in &sub[1..] {
                out.push(format!("{}{}", rest_prefix, l));
            }
        }
        out
    }
}

fn ctx_for<'a>(
    rows: &[(u32, u32, String)],
    labels: &'a std::collections::HashMap<u32, String>,
    opts: RenderOpts,
) -> Ctx<'a> {
    Ctx {
        comm: rows.iter().map(|(p, _pp, c)| (*p, c.clone())).collect(),
        children: build_children(rows),
        labels,
        opts,
    }
}

fn sort_roots(rows: &[(u32, u32, String)], opts: RenderOpts, roots: &mut [u32]) {
    let comm: std::collections::HashMap<u32, String> =
        rows.iter().map(|(p, _pp, c)| (*p, c.clone())).collect();
    if opts.numeric_sort {
        roots.sort_unstable();
    } else {
        roots.sort_by(|a, b| {
            let ca = comm.get(a).cloned().unwrap_or_default();
            let cb = comm.get(b).cloned().unwrap_or_default();
            ca.cmp(&cb).then(a.cmp(b))
        });
    }
}

/// Render whole forest (orphan roots + cycle leftovers) to lines.
pub(crate) fn render_forest(
    rows: &[(u32, u32, String)],
    labels: &std::collections::HashMap<u32, String>,
    opts: RenderOpts,
) -> Vec<String> {
    let pidset: std::collections::HashSet<u32> = rows.iter().map(|r| r.0).collect();
    let mut roots: Vec<u32> = rows
        .iter()
        .filter(|(pid, ppid, _)| *ppid == 0 || !pidset.contains(ppid) || *pid == *ppid)
        .map(|r| r.0)
        .collect();
    sort_roots(rows, opts, &mut roots);
    let ctx = ctx_for(rows, labels, opts);
    let mut visited: std::collections::HashSet<u32> = std::collections::HashSet::new();
    let mut out = Vec::new();
    for r in &roots {
        if !visited.contains(r) {
            out.extend(ctx.draw(*r, &mut visited));
        }
    }
    // Cycle leftovers (ppid cycles unreachable from any root): render
    // each remaining process once; the visited set breaks the cycle.
    let mut rest: Vec<u32> = rows
        .iter()
        .map(|r| r.0)
        .filter(|p| !visited.contains(p))
        .collect();
    sort_roots(rows, opts, &mut rest);
    for r in rest {
        if !visited.contains(&r) {
            out.extend(ctx.draw(r, &mut visited));
        }
    }
    out
}

/// Render the subtree rooted at `root` (empty when absent).
pub(crate) fn render_subtree(
    rows: &[(u32, u32, String)],
    labels: &std::collections::HashMap<u32, String>,
    opts: RenderOpts,
    root: u32,
) -> Vec<String> {
    if !rows.iter().any(|r| r.0 == root) {
        return Vec::new();
    }
    let ctx = ctx_for(rows, labels, opts);
    let mut visited: std::collections::HashSet<u32> = std::collections::HashSet::new();
    ctx.draw(root, &mut visited)
}

const USAGE: &str = "usage: pstree [-acpnA] [PID | USER]";

pub fn execute(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!(
            "{}",
            crate::builtins::face_spec::help_text(
                crate::builtins::face_spec::by_name("pstree").unwrap()
            )
        );
        return 0;
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        print!(
            "{}",
            crate::builtins::face_spec::version_text(
                crate::builtins::face_spec::by_name("pstree").unwrap()
            )
        );
        return 0;
    }
    let mut opts = RenderOpts::default();
    let mut operands: Vec<String> = Vec::new();
    let mut i = 0;
    let mut only_operands = false;
    while i < args.len() {
        let a = &args[i];
        if only_operands {
            operands.push(a.clone());
            i += 1;
            continue;
        }
        match a.as_str() {
            "--" => only_operands = true,
            "--arguments" => opts.arguments = true,
            "--compact-not" => opts.compact_not = true,
            "--show-pids" => opts.show_pids = true,
            "--numeric-sort" => opts.numeric_sort = true,
            "--ascii" => {}
            s if s.starts_with("--") => {
                eprintln!("pstree: unrecognized option '{s}'");
                eprintln!("{USAGE}");
                return 1;
            }
            s if s.starts_with('-') && s.len() > 1 => {
                for ch in s[1..].chars() {
                    match ch {
                        'a' => opts.arguments = true,
                        'c' => opts.compact_not = true,
                        'p' => opts.show_pids = true,
                        'n' => opts.numeric_sort = true,
                        'A' => {}
                        other => {
                            eprintln!("pstree: invalid option -- '{other}'");
                            eprintln!("{USAGE}");
                            return 1;
                        }
                    }
                }
            }
            _ => operands.push(a.clone()),
        }
        i += 1;
    }
    if operands.len() > 1 {
        eprintln!("{USAGE}");
        return 1;
    }
    let rows = crate::builtins::ps::enumerate();
    if rows.is_empty() {
        eprintln!("pstree: no processes enumerated");
        return 1;
    }
    let mk_labels = |subset: &[(u32, u32, String)]| -> std::collections::HashMap<u32, String> {
        subset
            .iter()
            .map(|(pid, _pp, comm)| {
                let full = if opts.arguments {
                    crate::builtins::pgrep::full_cmdline(*pid)
                } else {
                    None
                };
                (*pid, make_label(*pid, comm, full.as_deref(), opts))
            })
            .collect()
    };
    let lines: Vec<String> = match operands.first() {
        None => {
            let labs = mk_labels(&rows);
            render_forest(&rows, &labs, opts)
        }
        Some(op) => match op.parse::<u32>() {
            Ok(pid) => {
                // psmisc: no-such pid -> empty output, exit 0.
                let labs = mk_labels(&rows);
                render_subtree(&rows, &labs, opts, pid)
            }
            Err(_) => {
                // USER operand (psmisc): trees rooted at that user's
                // processes; unknown user is exit 1.
                let owned: Vec<(u32, u32, String)> = rows
                    .iter()
                    .filter(|(pid, _pp, _c)| {
                        crate::builtins::pgrep::owner_of(*pid).eq_ignore_ascii_case(op)
                    })
                    .cloned()
                    .collect();
                if owned.is_empty() {
                    eprintln!("No such user name: {op}");
                    return 1;
                }
                let labs = mk_labels(&owned);
                render_forest(&owned, &labs, opts)
            }
        },
    };
    for l in &lines {
        println!("{l}");
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<(u32, u32, String)> {
        vec![
            (1, 0, "init".into()),
            (2, 1, "bash".into()),
            (3, 2, "sleep".into()),
            (4, 2, "sleep".into()),
            (5, 1, "cron".into()),
            (6, 99, "orphan".into()),
            (7, 6, "daemon".into()),
        ]
    }

    fn labels(
        rows: &[(u32, u32, String)],
        opts: RenderOpts,
    ) -> std::collections::HashMap<u32, String> {
        rows.iter()
            .map(|(p, _pp, c)| (*p, make_label(*p, c, None, opts)))
            .collect()
    }

    #[test]
    fn plain_compacted_forest_with_orphan() {
        let r = fixture();
        let opts = RenderOpts::default();
        assert_eq!(
            render_forest(&r, &labels(&r, opts), opts),
            vec![
                "init-+-bash---2*[sleep]".to_string(),
                "     `-cron".to_string(),
                "orphan---daemon".to_string(),
            ]
        );
    }

    #[test]
    fn pids_uncompacted_alpha_order() {
        let r = fixture();
        let opts = RenderOpts {
            show_pids: true,
            ..Default::default()
        };
        assert_eq!(
            render_forest(&r, &labels(&r, opts), opts),
            vec![
                "init(1)-+-bash(2)-+-sleep(3)".to_string(),
                "        |         `-sleep(4)".to_string(),
                "        `-cron(5)".to_string(),
                "orphan(6)---daemon(7)".to_string(),
            ]
        );
    }

    #[test]
    fn numeric_sort_orders_by_pid() {
        let r = vec![
            (1, 0, "init".into()),
            (8, 1, "aaa".into()),
            (2, 1, "zeta".into()),
        ];
        let alpha = RenderOpts {
            show_pids: true,
            ..Default::default()
        };
        assert_eq!(
            render_forest(&r, &labels(&r, alpha), alpha),
            vec![
                "init(1)-+-aaa(8)".to_string(),
                "        `-zeta(2)".to_string(),
            ]
        );
        let num = RenderOpts {
            numeric_sort: true,
            ..alpha
        };
        assert_eq!(
            render_forest(&r, &labels(&r, num), num),
            vec![
                "init(1)-+-zeta(2)".to_string(),
                "        `-aaa(8)".to_string(),
            ]
        );
    }

    #[test]
    fn subtree_root_renders_only_descendants() {
        let r = fixture();
        let opts = RenderOpts::default();
        assert_eq!(
            render_subtree(&r, &labels(&r, opts), opts, 2),
            vec!["bash---2*[sleep]".to_string()]
        );
        assert!(render_subtree(&r, &labels(&r, opts), opts, 999999).is_empty());
    }

    #[test]
    fn arguments_labels_and_layout() {
        let r: Vec<(u32, u32, String)> = vec![
            (1, 0, "bash".into()),
            (2, 1, "sleep".into()),
            (3, 1, "sleep".into()),
        ];
        let opts = RenderOpts {
            show_pids: true,
            arguments: true,
            ..Default::default()
        };
        let full: std::collections::HashMap<u32, String> = [
            (1, "bash -c...".to_string()),
            (2, "sleep 71".to_string()),
            (3, "sleep 71".to_string()),
        ]
        .into_iter()
        .collect();
        let labs: std::collections::HashMap<u32, String> = r
            .iter()
            .map(|(p, _pp, c)| (*p, make_label(*p, c, full.get(p).map(|s| s.as_str()), opts)))
            .collect();
        assert_eq!(labs[&1], "bash,1 -c...");
        assert_eq!(labs[&2], "sleep,2 71");
        assert_eq!(
            render_forest(&r, &labs, opts),
            vec![
                "bash,1 -c...".to_string(),
                "  |-sleep,2 71".to_string(),
                "  `-sleep,3 71".to_string(),
            ]
        );
    }

    #[test]
    fn arguments_nested_single_child_not_inline() {
        let r: Vec<(u32, u32, String)> = vec![
            (1, 0, "bash".into()),
            (2, 1, "bash".into()),
            (3, 2, "sleep".into()),
        ];
        let opts = RenderOpts {
            show_pids: true,
            arguments: true,
            ..Default::default()
        };
        let full: std::collections::HashMap<u32, String> = [
            (1, "bash -c".to_string()),
            (2, "bash -c x".to_string()),
            (3, "sleep 71".to_string()),
        ]
        .into_iter()
        .collect();
        let labs: std::collections::HashMap<u32, String> = r
            .iter()
            .map(|(p, _pp, c)| (*p, make_label(*p, c, full.get(p).map(|s| s.as_str()), opts)))
            .collect();
        assert_eq!(
            render_forest(&r, &labs, opts),
            vec![
                "bash,1 -c".to_string(),
                "  `-bash,2 -c x".to_string(),
                "      `-sleep,3 71".to_string(),
            ]
        );
    }

    #[test]
    fn cycle_in_ppid_map_terminates_and_covers_all() {
        let r = vec![(1, 2, "aaa".into()), (2, 1, "bbb".into())];
        let opts = RenderOpts::default();
        let out = render_forest(&r, &labels(&r, opts), opts);
        let joined = out.join("\n");
        assert_eq!(joined.matches("aaa").count(), 1, "{joined}");
        assert_eq!(joined.matches("bbb").count(), 1, "{joined}");
    }

    #[test]
    fn build_children_adjacency() {
        let r = fixture();
        let ch = build_children(&r);
        assert_eq!(ch.get(&2), Some(&vec![3, 4]));
        assert_eq!(ch.get(&1), Some(&vec![2, 5]));
        assert_eq!(ch.get(&99), Some(&vec![6]));
    }

    #[test]
    fn error_paths_match_oracle() {
        assert_eq!(execute(&["--bogus".into()]), 1);
        assert_eq!(execute(&["-Z".into()]), 1);
        assert_eq!(execute(&["frobnicateuserzz".into()]), 1);
        assert_eq!(execute(&["1".into(), "2".into()]), 1);
        // psmisc: no-such pid is silent empty output, exit 0.
        assert_eq!(execute(&["999999".into()]), 0);
        assert_eq!(execute(&["-p".into(), "999999".into()]), 0);
        assert_eq!(execute(&["--version".into()]), 0);
        assert_eq!(execute(&["-V".into()]), 0);
    }

    /// Sacrificial sleeper: re-exec'd as a child (env set) it loops;
    /// as a normal test it returns instantly.
    #[test]
    fn sacrificial_sleeper() {
        if std::env::var_os("PSTREEFOX_SACRIFICIAL").is_none() {
            return;
        }
        loop {
            std::thread::sleep(std::time::Duration::from_secs(30));
        }
    }

    fn spawn_token_child(token: &str) -> (std::process::Child, std::path::PathBuf) {
        let exe_name = if cfg!(windows) {
            format!("{token}.exe")
        } else {
            token.to_string()
        };
        let copy = std::env::temp_dir().join(exe_name);
        std::fs::copy(std::env::current_exe().expect("current exe"), &copy)
            .expect("copy sacrificial exe");
        let child = std::process::Command::new(&copy)
            .env("PSTREEFOX_SACRIFICIAL", "1")
            .args(["sacrificial_sleeper", "--nocapture", "--test-threads=1"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn sacrificial");
        (child, copy)
    }

    #[test]
    fn live_children_appear_under_test_process() {
        let tag = format!("pstreefox-sac-{}-a", std::process::id());
        let tag2 = format!("pstreefox-sac-{}-b", std::process::id());
        let (mut c1, p1) = spawn_token_child(&tag);
        let (mut c2, p2) = spawn_token_child(&tag2);
        std::thread::sleep(std::time::Duration::from_millis(300));
        let rc = std::panic::catch_unwind(|| {
            let rows = crate::builtins::ps::enumerate();
            let opts = RenderOpts {
                show_pids: true,
                ..Default::default()
            };
            let labs = labels(&rows, opts);
            let lines = render_subtree(&rows, &labs, opts, std::process::id());
            let joined = lines.join("\n");
            (joined.contains(&tag), joined.contains(&tag2), lines)
        });
        for c in [&mut c1, &mut c2] {
            let _ = crate::signals::delivery::kill_pid(c.id() as i32, 9);
            let _ = c.wait();
        }
        let _ = std::fs::remove_file(&p1);
        let _ = std::fs::remove_file(&p2);
        let (has1, has2, lines) = rc.expect("live render must not panic");
        assert!(
            has1,
            "token child 1 in subtree render:\n{}",
            lines.join("\n")
        );
        assert!(
            has2,
            "token child 2 in subtree render:\n{}",
            lines.join("\n")
        );
    }
}

//! Settle-time descendant-tree reap.
//!
//! Live incident 2026-12-14: forkless.exe as omp `shellPath` spawned a
//! `bash` chain 3436 deep, each `bash.exe` with exactly one `bash`
//! child. Governor lineage bounds same-build chains (depth cap), but
//! the chain ran through a governor-blind `bash.exe` copy on PATH
//! (older build, lineage resets per hop), and nothing reaped the tree
//! when a forkless invocation settled: children were spawned with no
//! containment (no job object / process group) and the binary exit
//! path in `main.rs` killed nothing, so orphans kept spawning after
//! their parent settled or died.
//!
//! [`kill_descendant_tree`] is the settle containment: terminate every
//! live descendant of a root pid, deepest first, then wait for exit.
//! Waits are event-driven (Windows: `WaitForSingleObject` on process
//! handles) — no polling loops. Semantics are deliberately
//! ppid-reachability only: a detached descendant whose intermediate
//! parent already died is unreachable from the root in a live
//! snapshot and survives, preserving the pinned GNU gate
//! (`tests/proc_kill_tree_regressions.rs`:
//! `detached_ping_survives_shell_exit`).

use std::collections::{HashMap, HashSet};

/// Hard bound on snapshot→kill passes. Each pass terminates every
/// live descendant found; a tree that keeps spawning newborns under
/// still-live parents converges as parents die. The cap bounds
/// pathological cases without ever polling.
const MAX_PASSES: usize = 4;

/// Pids whose subtrees the settle walk spares: output process
/// substitution consumers (`>(...)` bodies spawned detached) and the
/// detached persistent-body finishers (`--internal-procsub-body`).
/// GNU forks those as independent substitution readers (subst.c
/// `process_substitute` / `procsub_add` — deliberately off the job
/// list): they outlive the shell by construction and deliver their
/// output after its exit (#4252/#4296). The ppid-reachability walk
/// cannot tell them from a backgrounded job tree, so the spawn
/// sites register them here; the walk neither terminates an exempt
/// pid nor descends into its subtree. Registration is by pid only
/// and consulted against the live snapshot, so a recycled pid
/// spares at most a process that is itself a live descendant of the
/// settle root.
fn settle_exempt_pids() -> &'static std::sync::Mutex<HashSet<u32>> {
    static EXEMPT: std::sync::OnceLock<std::sync::Mutex<HashSet<u32>>> = std::sync::OnceLock::new();
    EXEMPT.get_or_init(|| std::sync::Mutex::new(HashSet::new()))
}

/// Spare `pid` (and its subtree) from [`kill_descendant_tree`].
/// Called by the output-procsub spawn sites with the consumer
/// child's pid once the spawn lands.
pub fn register_settle_exempt(pid: u32) {
    if pid == 0 {
        return;
    }
    let mut guard = match settle_exempt_pids().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard.insert(pid);
}

fn settle_exempt_snapshot() -> HashSet<u32> {
    match settle_exempt_pids().lock() {
        Ok(guard) => guard.clone(),
        Err(poisoned) => poisoned.into_inner().clone(),
    }
}

/// Terminate every live descendant of `root_pid` (excluding the root
/// itself), deepest first, waiting event-driven for each to exit.
/// Returns the number of processes terminated.
///
/// Callers: the binary settle path in `main.rs` (one-shot `-c`/script
/// invocations only — persistent interactive sessions keep GNU
/// background-job semantics) and the `timeout` face on expiry (where
/// `Child::kill` alone leaves grandchildren holding the pumped pipes).
pub fn kill_descendant_tree(root_pid: u32) -> usize {
    if root_pid == 0 {
        return 0;
    }
    let exempt = settle_exempt_snapshot();
    let mut total = 0;
    for _ in 0..MAX_PASSES {
        let targets = collect_descendants(&snapshot(), root_pid, &exempt);
        if targets.is_empty() {
            break;
        }
        total += terminate_and_wait(&targets);
    }
    total
}

/// Live `(pid, ppid)` rows for the whole process table.
#[cfg(windows)]
fn snapshot() -> Vec<(u32, u32)> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    let mut rows = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap as isize == -1 {
            return rows;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                rows.push((entry.th32ProcessID, entry.th32ParentProcessID));
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    rows
}

#[cfg(unix)]
fn snapshot() -> Vec<(u32, u32)> {
    crate::builtins::ps::enumerate()
        .into_iter()
        .map(|(pid, ppid, _comm)| (pid, ppid))
        .collect()
}

#[cfg(not(any(windows, unix)))]
fn snapshot() -> Vec<(u32, u32)> {
    Vec::new()
}

/// All descendants of `root` reachable through live ppid links,
/// deepest first (ties by pid for determinism). The root itself and
/// ppid-cycle repeats are excluded; orphans whose parent pid is
/// absent from the snapshot are unreachable by construction. A pid
/// in `exempt` is marked visited but neither collected nor descended
/// into — its whole subtree is spared (see `register_settle_exempt`).
fn collect_descendants(rows: &[(u32, u32)], root: u32, exempt: &HashSet<u32>) -> Vec<u32> {
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for &(pid, ppid) in rows {
        children.entry(ppid).or_default().push(pid);
    }
    let mut visited: HashSet<u32> = HashSet::new();
    visited.insert(root);
    let mut found: Vec<(u32, usize)> = Vec::new();
    let mut frontier = vec![root];
    let mut depth = 0usize;
    while !frontier.is_empty() {
        depth += 1;
        let mut next = Vec::new();
        for parent in &frontier {
            if let Some(kids) = children.get(parent) {
                for &kid in kids {
                    if visited.insert(kid) && !exempt.contains(&kid) {
                        found.push((kid, depth));
                        next.push(kid);
                    }
                }
            }
        }
        frontier = next;
    }
    found.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    found.into_iter().map(|(pid, _depth)| pid).collect()
}

/// Terminate each pid (already deepest-first) and wait for exit.
/// Windows waits are kernel events (`WaitForSingleObject` INFINITE on
/// handles opened before termination); TerminateProcess cannot be
/// ignored by the target, so the waits return promptly. Unix has no
/// waitable handle for non-children, so it signals only.
#[cfg(windows)]
fn terminate_and_wait(pids: &[u32]) -> usize {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, TerminateProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    };
    const INFINITE_WAIT: u32 = 0xFFFF_FFFF;
    let mut handles = Vec::new();
    for &pid in pids {
        let handle = unsafe { OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, 0, pid) };
        if !handle.is_null() {
            unsafe {
                TerminateProcess(handle, 1);
            }
            handles.push(handle);
        }
    }
    let count = handles.len();
    for handle in handles {
        unsafe {
            WaitForSingleObject(handle, INFINITE_WAIT);
            CloseHandle(handle);
        }
    }
    count
}

#[cfg(unix)]
fn terminate_and_wait(pids: &[u32]) -> usize {
    let mut count = 0;
    for &pid in pids {
        if pid > 0 && unsafe { libc::kill(pid as i32, libc::SIGKILL) } == 0 {
            count += 1;
        }
    }
    count
}

#[cfg(not(any(windows, unix)))]
fn terminate_and_wait(_pids: &[u32]) -> usize {
    0
}

#[cfg(test)]
mod tests {
    use super::collect_descendants;
    use std::collections::HashSet;

    #[test]
    fn deepest_first_and_root_excluded() {
        // 10 -> 11 -> 12 -> 13 chain, plus 11 -> 14 leaf.
        let rows = [(10, 1), (11, 10), (12, 11), (13, 12), (14, 11), (99, 1)];
        assert_eq!(
            collect_descendants(&rows, 10, &HashSet::new()),
            vec![13, 12, 14, 11]
        );
    }

    #[test]
    fn detached_orphan_unreachable() {
        // 21's parent 20 is dead/absent from the snapshot: the pinned
        // detached-survivor shape. Root 10's live child 11 is reached;
        // 21 is not.
        let rows = [(10, 1), (11, 10), (21, 20)];
        assert_eq!(collect_descendants(&rows, 10, &HashSet::new()), vec![11]);
    }

    #[test]
    fn ppid_cycle_terminates() {
        let rows = [(10, 11), (11, 10), (12, 11)];
        assert_eq!(
            collect_descendants(&rows, 10, &HashSet::new()),
            vec![12, 11]
        );
    }

    #[test]
    fn no_descendants_empty() {
        let rows = [(10, 1), (11, 1)];
        assert!(collect_descendants(&rows, 10, &HashSet::new()).is_empty());
        assert!(collect_descendants(&rows, 0, &HashSet::new()).is_empty());
    }

    #[test]
    fn exempt_subtree_spared() {
        // 10 -> 11 (exempt procsub consumer) -> 12; 10 -> 13 job tree.
        // The exempt pid and its whole subtree are neither collected
        // nor descended into; the sibling job tree still is.
        let rows = [(10, 1), (11, 10), (12, 11), (13, 10), (14, 13)];
        let exempt: HashSet<u32> = [11].into_iter().collect();
        assert_eq!(collect_descendants(&rows, 10, &exempt), vec![14, 13]);
    }
}

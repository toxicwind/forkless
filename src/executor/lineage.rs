//! Lineage spawn budget — the mutated fork-bomb defense (2026-12-13).
//!
//! Why this replaces the depth-only guard: the December 2026 permission
//! literature names three flaws in self-enforced static caps.
//! (1) The metric is agent-controlled: an env-var counter is Execution
//! Environment data the agent (or a buggy script) can unset or forge —
//! enforcement must sit on the trusted side (Refusal Loop, arXiv:2612.01151:
//! verify by trusted-side comparison, never by the acting party's claim).
//! (2) Depth measures one dimension while the exercised effect is breadth
//! × rate × lifetime: a depth-1 fan-out of 1,000 siblings is invisible to a
//! depth cap (OverReach, arXiv:2612.04826: measure the backend effect, not
//! the request shape; PermProbe systematization, arXiv:2612.08592:
//! behavior-only metrics on the wrong axis understate latent privilege).
//! (3) A prompt/env rule decays with context distance and compaction
//! ("I Told You Not To…", arXiv:2612.09551: rules in context break in
//! 33–38% of runs) — the bound must live outside the agent's context.
//!
//! Design (three channels, one policy — cf. TagOut, arXiv:2612.04470):
//! - **Hard ceiling (OS-enforced)**: the lineage root creates a named
//!   Windows Job Object with `JOB_OBJECT_LIMIT_ACTIVE_PROCESS` =
//!   [`HARD_ACTIVE_PROCESS_CAP`]. The kernel refuses spawns past it
//!   regardless of env tampering (EpochGate, OpenAlex
//!   doi:10.5281/zenodo.25095992: monotonic static ceiling beneath
//!   reversible epoch planes; TriSovereign-ZT lineage non-amplification,
//!   Frontiers 2026: child authority ⊆ parent authority).
//! - **Admission (effect-metered)**: [`admit_spawn`] queries the job's
//!   *active* process count (backend effect, not requested depth) and a
//!   sliding-window aggregate ledger count. Either over budget ⇒ refuse
//!   with a redirect diagnostic at the caller, never a silent deny.
//! - **Ledger (signal, not verdict)**: append-only per-lineage spawn log
//!   in `%TEMP%/forkless-lineage/`. This is the Execution-Environment
//!   signal a host coordinator (kilo/squawk presence, lease epochs per
//!   SnapClaw arXiv:2612.16134 stepwise revoke-before-activate) can price
//!   and revoke against; locally it bounds spawn *rate*.
//!
//! The wrap-depth counter in `path.rs` and the in-process depth guard in
//! `external_finish.rs` remain as *liveness* signals only: they bound
//! stack nesting (the in-process spinner creates no new processes, so no
//! OS counter can see it), but spawn authority comes from here. GNU bounds
//! its re-entry by construction — a forked child per level
//! (`execute_cmd.c:6237-6260`, `shell_execve` at `execute_cmd.c:6126`) —
//! this module is the Windows-native analogue for the process-tree axis.

use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// Env marker carrying the lineage job name root → descendants. Advisory
/// identity only (a script can strip it): the hard cap is the job object
/// itself, and descendants already inside a job fail assignment and skip
/// creation, so stripping the marker cannot reset the ancestor's cap.
pub(crate) const LINEAGE_JOB_ENV: &str = "FORKLESS_LINEAGE_JOB";
/// OS-enforced active-process ceiling for one lineage job.
pub(crate) const HARD_ACTIVE_PROCESS_CAP: u32 = 64;
/// Admission soft budget: concurrent active processes in the job.
pub(crate) const SOFT_ACTIVE_BUDGET: u32 = 16;
/// Admission aggregate budget: spawn events per [`WINDOW_SECS`] window.
pub(crate) const WINDOW_SPAWN_BUDGET: usize = 48;
pub(crate) const WINDOW_SECS: u64 = 60;

fn lineage_name() -> Option<String> {
    std::env::var(LINEAGE_JOB_ENV)
        .ok()
        .filter(|value| !value.is_empty())
}

fn sanitize(name: &str) -> String {
    name.chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.' {
                ch
            } else {
                '-'
            }
        })
        .collect()
}

fn ledger_path_for(name: &str) -> PathBuf {
    std::env::temp_dir()
        .join("forkless-lineage")
        .join(format!("{}.ledger", sanitize(name)))
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|dur| dur.as_secs())
        .unwrap_or(0)
}

/// Count ledger events inside the sliding window ending at `now`.
/// Lines are `"<epoch_secs> <pid> <kind> active=<n>"`; unparseable lines
/// are ignored (the ledger is a signal, never the enforcement itself).
fn window_count(path: &std::path::Path, now: u64) -> usize {
    let Ok(file) = std::fs::File::open(path) else {
        return 0;
    };
    let floor = now.saturating_sub(WINDOW_SECS);
    let mut count = 0usize;
    for line in BufReader::new(file).lines() {
        let Ok(line) = line else { break };
        let mut fields = line.split_whitespace();
        if let Some(first) = fields.next() {
            if let Ok(ts) = first.parse::<u64>() {
                if ts > floor {
                    count += 1;
                }
            }
        }
        // Counting stops mattering past the budget: any larger count has
        // the identical admission outcome, and refusing to read an
        // unbounded bomb-grown ledger is itself part of the bound.
        if count > WINDOW_SPAWN_BUDGET {
            break;
        }
    }
    count
}

fn is_over_budget(window_events: usize, active: Option<u32>) -> bool {
    window_events >= WINDOW_SPAWN_BUDGET || active.map(|n| n >= SOFT_ACTIVE_BUDGET).unwrap_or(false)
}

fn record_event(path: &std::path::Path, kind: &str, active: Option<u32>) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) else {
        return;
    };
    let _ = writeln!(
        file,
        "{} {} {} active={}",
        now_secs(),
        std::process::id(),
        kind,
        active.map(|n| n.to_string()).unwrap_or_else(|| "-".into())
    );
}

/// Admission decision for one shell-wrap / direct-script spawn.
/// Returns true (and records the event) when the lineage budget allows
/// the spawn; false when over budget (refusal recorded). Outside a
/// lineage job (unit tests, library hosts) admission is unconstrained —
/// the per-process depth guards still apply there.
pub(crate) fn admit_spawn(kind: &str) -> bool {
    let Some(name) = lineage_name() else {
        return true;
    };
    let active = active_processes(&name);
    let path = ledger_path_for(&name);
    let events = window_count(&path, now_secs());
    if is_over_budget(events, active) {
        record_event(&path, &format!("refused-{kind}"), active);
        return false;
    }
    record_event(&path, kind, active);
    true
}

/// Create the lineage Job Object for this process (root invocation only)
/// and publish its name to descendants via the environment. Failures are
/// silent-degrading by design: if the host already confines this process
/// in a job (kilo/VS Code), assignment fails and the ancestor job's own
/// limits govern. The handle is intentionally leaked for the process
/// lifetime — closing it would destroy the named job mid-lineage.
#[cfg(windows)]
pub fn ensure_lineage_job() {
    if lineage_name().is_some() {
        return;
    }
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|dur| dur.as_nanos() as u64 ^ ((pid as u64) << 32))
        .unwrap_or(0);
    let name = format!("ForklessLineage-{pid}-{nanos:x}");
    let Some(job) = create_lineage_job(&name, HARD_ACTIVE_PROCESS_CAP) else {
        return;
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let assigned = unsafe { AssignProcessToJobObject(job, GetCurrentProcess()) } != 0;
    if !assigned {
        unsafe {
            CloseHandle(job);
        }
        return;
    }
    static JOB_HANDLE: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let _ = JOB_HANDLE.set(job as usize);
    std::env::set_var(LINEAGE_JOB_ENV, &name);
}

#[cfg(not(windows))]
pub fn ensure_lineage_job() {}

#[cfg(windows)]
fn create_lineage_job(name: &str, active_cap: u32) -> Option<HANDLE> {
    use windows_sys::Win32::System::JobObjects::{
        CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_ACTIVE_PROCESS,
    };
    let mut wide: Vec<u16> = name.encode_utf16().collect();
    wide.push(0);
    let job = unsafe { CreateJobObjectW(std::ptr::null(), wide.as_ptr()) };
    if job.is_null() {
        return None;
    }
    let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
    info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
    info.BasicLimitInformation.ActiveProcessLimit = active_cap;
    let ok = unsafe {
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const std::ffi::c_void,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
    };
    if ok == 0 {
        unsafe {
            CloseHandle(job);
        }
        return None;
    }
    Some(job)
}

#[cfg(windows)]
fn active_processes(name: &str) -> Option<u32> {
    use windows_sys::Win32::System::JobObjects::{
        JobObjectBasicAccountingInformation, OpenJobObjectW, QueryInformationJobObject,
        JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
    };
    // JOB_OBJECT_QUERY access right (winnt.h: 0x0004); windows-sys 0.61
    // does not export it from JobObjects, so spell the value with its name.
    const JOB_OBJECT_QUERY: u32 = 0x0004;
    let mut wide: Vec<u16> = name.encode_utf16().collect();
    wide.push(0);
    let job = unsafe { OpenJobObjectW(JOB_OBJECT_QUERY, 0, wide.as_ptr()) };
    if job.is_null() {
        return None;
    }
    let mut accounting: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = unsafe { std::mem::zeroed() };
    let ok = unsafe {
        QueryInformationJobObject(
            job,
            JobObjectBasicAccountingInformation,
            &mut accounting as *mut _ as *mut std::ffi::c_void,
            std::mem::size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
            std::ptr::null_mut(),
        )
    };
    unsafe {
        CloseHandle(job);
    }
    if ok == 0 {
        None
    } else {
        Some(accounting.ActiveProcesses)
    }
}

#[cfg(windows)]
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
#[cfg(windows)]
use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_budget_counts_and_expires() {
        let name = format!("ForklessLineage-test-{}", std::process::id());
        let path = ledger_path_for(&name);
        let _ = std::fs::remove_file(&path);
        let now = 1_000_000u64;
        // Two in-window events (explicit timestamps via direct writes).
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(
            &path,
            format!(
                "{} 1 wrap active=1\n{} 1 wrap active=1\n{} 1 wrap active=1\n",
                now - 10,
                now - 59,
                now - 61
            ),
        )
        .expect("write ledger fixture");
        assert_eq!(window_count(&path, now), 2);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn over_budget_predicate() {
        assert!(!is_over_budget(WINDOW_SPAWN_BUDGET - 1, Some(1)));
        assert!(is_over_budget(WINDOW_SPAWN_BUDGET, Some(1)));
        assert!(is_over_budget(0, Some(SOFT_ACTIVE_BUDGET)));
        assert!(!is_over_budget(0, None));
    }

    #[cfg(windows)]
    #[test]
    fn job_limit_roundtrips() {
        use windows_sys::Win32::System::JobObjects::{
            JobObjectExtendedLimitInformation, QueryInformationJobObject,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        };
        let name = format!("ForklessLineage-test-prec-{}", std::process::id());
        let job = create_lineage_job(&name, 7).expect("job creates");
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        let ok = unsafe {
            QueryInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &mut info as *mut _ as *mut std::ffi::c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                std::ptr::null_mut(),
            )
        };
        assert_ne!(ok, 0);
        assert_eq!(info.BasicLimitInformation.ActiveProcessLimit, 7);
        // Name opens again for accounting (the descendant path).
        assert_eq!(active_processes(&name), Some(0));
        unsafe {
            CloseHandle(job);
        }
    }
}

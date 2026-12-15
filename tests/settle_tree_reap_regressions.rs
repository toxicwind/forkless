//! Regression: forkless must reap its whole descendant tree when a
//! one-shot (`-c`) invocation settles (exits), not just when a `kill`
//! builtin targets a job.
//!
//! Live incident 2026-12-14: forkless.exe as omp `shellPath` spawned a
//! `bash` chain 3436 deep (each `bash.exe` exactly one `bash` child).
//! The chain persisted because forkless spawned children with no
//! containment and its exit path killed nothing: descendants orphaned
//! and kept spawning after the parent settled/died. Governor lineage
//! bounds same-build chains (depth cap), but a governor-blind
//! `bash.exe` copy on PATH resets lineage per hop — settle-time tree
//! reap is the containment that holds regardless of child build.
//!
//! Shape mirrors tests/proc_kill_tree_regressions.rs (cmd.exe -> ping.exe
//! alive chain, output to /dev/null so a RED failure cannot block on
//! pipe EOF). The pinned gate there — a *detached* ping whose
//! intermediate parent already died survives shell exit — is untouched:
//! the settle walk follows live ppid chains only, so an orphan whose
//! parent pid is gone from the snapshot stays unreachable by design.
//!
//! All waits are event-driven (WaitForSingleObject on process handles);
//! no polling anywhere in this file.

#![cfg(windows)]

use std::collections::HashSet;
use std::process::Command;
use std::time::Instant;

fn ping_pids() -> HashSet<u32> {
    let output = Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq ping.exe", "/FO", "CSV", "/NH"])
        .output()
        .expect("spawn tasklist");
    let text = String::from_utf8_lossy(&output.stdout);
    let mut pids = HashSet::new();
    for line in text.lines() {
        let mut fields = line.split(',');
        let _image = fields.next();
        if let Some(pid_field) = fields.next() {
            if let Ok(pid) = pid_field.trim().trim_matches('"').parse::<u32>() {
                pids.insert(pid);
            }
        }
    }
    pids
}

fn kill_pids(pids: &HashSet<u32>) {
    for pid in pids {
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/F", "/T"])
            .output();
    }
}

/// Event-driven liveness probe: open the pid with SYNCHRONIZE and wait
/// up to `ms` for the kernel to signal process exit. Returns true iff
/// the process exited within the bound (WAIT_OBJECT_0) or the pid no
/// longer exists at all (OpenProcess fails ERROR_INVALID_PARAMETER —
/// the already-reaped shape), false on timeout or other errors.
fn pid_exited_within(pid: u32, ms: u32) -> bool {
    const SYNCHRONIZE: u32 = 0x0010_0000;
    const WAIT_OBJECT_0: u32 = 0;
    const ERROR_INVALID_PARAMETER: u32 = 87;
    extern "system" {
        fn OpenProcess(
            access: u32,
            inherit: i32,
            pid: u32,
        ) -> *mut std::ffi::c_void;
        fn WaitForSingleObject(handle: *mut std::ffi::c_void, ms: u32) -> u32;
        fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
        fn GetLastError() -> u32;
    }
    unsafe {
        let handle = OpenProcess(SYNCHRONIZE, 0, pid);
        if handle.is_null() {
            return GetLastError() == ERROR_INVALID_PARAMETER;
        }
        let waited = WaitForSingleObject(handle, ms);
        CloseHandle(handle);
        waited == WAIT_OBJECT_0
    }
}

fn run_forkless(script: &str) -> (String, String, i32, std::time::Duration) {
    let started = Instant::now();
    let output = Command::new(env!("CARGO_BIN_EXE_forkless"))
        .args(["-c", script])
        .output()
        .expect("spawn forkless");
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
        output.status.code().unwrap_or(-1),
        started.elapsed(),
    )
}

/// One-shot settle reaps a backgrounded nested shell tree:
/// forkless -> cmd.exe -> ping.exe, all alive and parent-linked when
/// the `-c` script ends. After forkless exits, zero new ping
/// survivors may remain.
#[test]
fn settle_kills_backgrounded_nested_tree() {
    let before = ping_pids();
    let (out, err, rc, elapsed) = run_forkless(
        "cmd.exe /d /c 'ping -n 31 127.0.0.1 >nul' > /dev/null 2>&1 & echo started",
    );
    let survivors: HashSet<u32> = ping_pids().difference(&before).copied().collect();
    kill_pids(&survivors);
    assert_eq!(rc, 0, "forkless rc={rc}\nstdout={out:?}\nstderr={err:?}");
    assert!(out.contains("started"), "stdout={out:?}");
    assert!(
        elapsed < std::time::Duration::from_secs(4),
        "one-shot forkless must settle promptly, took {elapsed:?}"
    );
    assert!(
        survivors.is_empty(),
        "nested tree survived settle: {survivors:?}\nstdout={out:?}\nstderr={err:?}"
    );
}

/// Deeper shape from the live incident: forkless -> forkless ->
/// forkless -> cmd.exe -> ping.exe. The middle forkless pid is
/// captured synchronously by the subject shell (`$!` before exit);
/// the leaf ping is asserted via the process census. Both must be
/// gone once the subject settles.
#[test]
fn settle_kills_nested_forkless_tree() {
    let exe = env!("CARGO_BIN_EXE_forkless").replace('\\', "/");
    let base = std::env::temp_dir().join(format!(
        "forkless-settle-tree-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).expect("create scratch dir");
    let mid_pidfile = base.join("mid.pid");
    let mid_pidfile_shell = mid_pidfile.to_string_lossy().replace('\\', "/");

    // Innermost forkless blocks on a foreground ping; the middle
    // forkless backgrounds it and waits; the subject backgrounds the
    // middle, records its pid, echoes, and settles.
    let inner = format!("{exe} -c 'cmd.exe /d /c ping -n 31 127.0.0.1 >/dev/null 2>&1'");
    let middle = format!("{exe} -c '{inner} & wait'");
    let script = format!("{middle} >/dev/null 2>&1 & echo $! > {mid_pidfile_shell}; echo started");

    let before = ping_pids();
    let (out, err, rc, elapsed) = run_forkless(&script);

    let mid_pid: u32 = std::fs::read_to_string(&mid_pidfile)
        .expect("middle forkless pidfile written by subject shell")
        .trim()
        .parse()
        .expect("middle pid parses");
    let mid_exited = pid_exited_within(mid_pid, 2000);
    if !mid_exited {
        let _ = Command::new("taskkill")
            .args(["/PID", &mid_pid.to_string(), "/F", "/T"])
            .output();
    }
    let survivors: HashSet<u32> = ping_pids().difference(&before).copied().collect();
    kill_pids(&survivors);
    let _ = std::fs::remove_dir_all(&base);

    assert_eq!(rc, 0, "forkless rc={rc}\nstdout={out:?}\nstderr={err:?}");
    assert!(out.contains("started"), "stdout={out:?}");
    assert!(
        elapsed < std::time::Duration::from_secs(4),
        "one-shot forkless must settle promptly, took {elapsed:?}"
    );
    assert!(
        mid_exited,
        "middle forkless pid {mid_pid} survived settle\nstdout={out:?}\nstderr={err:?}"
    );
    assert!(
        survivors.is_empty(),
        "leaf ping survived settle: {survivors:?}\nstdout={out:?}\nstderr={err:?}"
    );
}

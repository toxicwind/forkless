//! Regression: Windows `kill $!` on a wrapper job must stop its grandchild.
//!
//! sill `proc-kill-tree` (tests/conformance/sill/cases.py:169): the recorded
//! job pid is `cmd.exe`; `ping` is its child. GNU jobs.c:3961 `kill_pid`
//! delivers to the whole job (killpg jobs.c:4008 / pipeline walk
//! jobs.c:3994-4004) and jobs.c:1740 `terminate_current_pipeline` kills the
//! whole pipeline group. Windows `signal_process` terminated only the
//! recorded pid, so `ping` survived holding the harness pipe.
//!
//! The job's stdout/stderr are redirected to /dev/null so RED fails on the
//! grandchild-alive assertion in ~3s instead of blocking ~41s on pipe EOF;
//! the tree shape (forkless -> cmd.exe -> ping.exe) is unchanged.

#![cfg(windows)]

use std::collections::HashSet;
use std::process::Command;
use std::time::Duration;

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
            .args(["/PID", &pid.to_string(), "/F"])
            .output();
    }
}

fn run_forkless(script: &str) -> (String, String, i32) {
    let output = Command::new(env!("CARGO_BIN_EXE_forkless"))
        .args(["-c", script])
        .output()
        .expect("spawn forkless");
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
        output.status.code().unwrap_or(-1),
    )
}

#[test]
fn kill_background_wrapper_kills_ping_grandchild() {
    let before = ping_pids();
    let (out, err, rc) = run_forkless(
        "cmd.exe /d /c 'ping -n 41 127.0.0.1 >nul' > /dev/null 2>&1 & \
         sleep 1; kill $!; sleep 1; echo done",
    );
    let survivors: HashSet<u32> = ping_pids().difference(&before).copied().collect();
    kill_pids(&survivors);
    assert_eq!(rc, 0, "forkless rc={rc}\nstdout={out:?}\nstderr={err:?}");
    assert!(out.contains("done"), "echo done missing: stdout={out:?}");
    assert!(
        survivors.is_empty(),
        "ping grandchild survived kill $!: {survivors:?}\nstdout={out:?}\nstderr={err:?}"
    );
}

/// Gate guard (sill `proc-detached-survives`, cases.py:181): with no kill
/// issued, a deliberately started ping keeps running after the shell exits.
/// The tree-kill gate lives only in the kill path — never at shell exit —
/// so this must keep passing; the test cleans the ping up itself.
#[test]
fn detached_ping_survives_shell_exit() {
    let before = ping_pids();
    let (out, err, rc) = run_forkless(
        "cmd.exe /d /c 'start /b ping -n 44 127.0.0.1 >nul 2>&1' \
         > /dev/null 2>&1; echo started",
    );
    std::thread::sleep(Duration::from_millis(500));
    let detached: HashSet<u32> = ping_pids().difference(&before).copied().collect();
    kill_pids(&detached);
    assert_eq!(rc, 0, "forkless rc={rc}\nstdout={out:?}\nstderr={err:?}");
    assert!(out.contains("started"), "stdout={out:?}");
    assert!(
        !detached.is_empty(),
        "detached ping should survive shell exit: stdout={out:?} stderr={err:?}"
    );
}

//! Wait-status decoding for reaped children.
//!
//! GNU jobs.c:2958 process_exit_status: WIFSIGNALED -> 128 + WTERMSIG,
//! otherwise WEXITSTATUS. The WIFSTOPPED arm is unreachable through Rust's
//! Child::wait (it waits without WUNTRACED, so a stopped child simply keeps
//! the caller waiting). On Windows the raw exit code is the entire status:
//! rubash's own TerminateProcess kills already encode 128+signal
//! (builtins/kill.rs signal_process), so `code()` is the faithful decode —
//! with one exception (O7): MSYS/Cygwin children killed by a signal report
//! the wait-status-shaped code `signal << 8` to a native parent (both Git's
//! and coreutils' `yes.exe` return 3328 = 13<<8 on a closed pipe), so that
//! form decodes back to 128 + signal here, the single place a future
//! NTSTATUS -> signal mapping would land. The decode accepts only
//! low-byte-zero codes whose high byte is a modelled signal (1..=64);
//! a natural exit code in that shape reads as a signal death, the same
//! accepted ambiguity as the 128+signal decode in `exit_code_signal`.
//!
//! O17 (miscfox): beyond the MSYS-shaped codes, every other raw
//! native DWORD folds into the GNU vocabulary by
//! [`map_native_exit_code`] — 0..=255 identity, wider natural exits
//! truncated to their low byte (the WEXITSTATUS analog; WSL GNU
//! probe: `exit 300` -> 44), NTSTATUS severity-error faults decoded
//! to their signal deaths (0xC0000005 -> 139), unknown NTSTATUS to
//! generic failure 1. Raw native codes never reach `$?`.

/// MSYS2/Cygwin runtime encodes a child's `SIGPIPE` termination as `13 << 8`
/// (`3328`, `0x0D00`) in the Win32 exit code when reaped by a non-Cygwin parent
/// (rubash#4478). Decode that wait-status code to the POSIX shell convention
/// `128 + SIGPIPE` (`141`), leaving all normal exit codes and unrelated Win32
/// status codes intact.
#[cfg(any(not(unix), test))]
const MSYS_SIGPIPE_EXIT_CODE: i32 = 13 << 8;

#[cfg(any(not(unix), test))]
const POSIX_SIGPIPE_EXIT_STATUS: i32 = 128 + 13;

#[cfg(any(not(unix), test))]
pub(crate) fn decode_windows_exit_code(code: i32) -> i32 {
    if code == MSYS_SIGPIPE_EXIT_CODE {
        POSIX_SIGPIPE_EXIT_STATUS
    } else {
        code
    }
}

pub(crate) fn process_exit_status(status: &std::process::ExitStatus) -> i32 {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return 128 + signal;
        }
        return status.code().unwrap_or(1);
    }
    #[cfg(not(unix))]
    {
        decode_windows_exit_code(status.code().unwrap_or(1))
    };
    #[cfg(windows)]
    {
        if let Some(code) = status.code() {
            if code > 0 && code % 256 == 0 {
                let signal = code / 256;
                if (1..=64).contains(&signal) {
                    return 128 + signal;
                }
            }
            return map_native_exit_code(code as u32);
        }
    }
    status.code().unwrap_or(1)
}

/// The signal a native NTSTATUS fault decodes to, in the Linux
/// numbering the Windows mailbox wire format speaks (SIGSEGV=11,
/// SIGILL=4, SIGFPE=8): Linux faults these identically and GNU
/// reports the 128+signal form (WSL probe: SIGSEGV death -> 139).
#[cfg(not(unix))]
fn ntstatus_signal(raw: u32) -> Option<i32> {
    match raw {
        0xC000_0005 | 0xC000_00FD => Some(11), // ACCESS_VIOLATION, STACK_OVERFLOW
        0xC000_001D => Some(4),                // ILLEGAL_INSTRUCTION
        0xC000_0094 | 0xC000_0095 => Some(8),  // INTEGER_DIVIDE_BY_ZERO, INTEGER_OVERFLOW
        _ => None,
    }
}

/// Fold one raw native exit DWORD into the GNU 0..=255 wait-status
/// vocabulary `$?` speaks (jobs.c:2958 `process_exit_status` ->
/// WEXITSTATUS, posixwait.h:64). Never returns a raw NTSTATUS.
#[cfg(not(unix))]
fn map_native_exit_code(raw: u32) -> i32 {
    if raw & 0xC000_0000 == 0xC000_0000 {
        // NTSTATUS severity-error: a fault death, not an exit code.
        return match ntstatus_signal(raw) {
            Some(signal) => 128 + signal,
            None => 1,
        };
    }
    if raw <= 0xFF {
        raw as i32
    } else {
        (raw & 0xFF) as i32
    }
}

/// WTERMSIG of a reaped child, or None when it exited normally. This is the
/// cfg bridge for `ExitStatus::signal` (a unix-only trait method) so callers
/// like the rubash#229 signal-death notices stay cross-platform.
pub(crate) fn exit_status_signal(
    #[cfg_attr(not(unix), allow(unused_variables))] status: &std::process::ExitStatus,
) -> Option<i32> {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        status.signal()
    }
    #[cfg(not(unix))]
    {
        None
    }
}

/// The 128+signal exit-code decode of a reaped child, or None.
///
/// Windows-only in effect (unix returns None: the kernel wait status
/// is authoritative there). Windows has no WTERMSIG, but rubash's own
/// kills already encode 128+signal in the exit code
/// (builtins/kill.rs `signal_process` → TerminateProcess(128+signal)),
/// and the boundary reap already decodes exactly this convention
/// (job_builtins.rs `apply_job_completion`: `status > 128` →
/// `status - 128`). A `wait` that reaps the child itself needs the same
/// decode (rubash#3803): the immediate-wait face
/// (`sleep 30 & kill -9 %1; wait %1`) loses the race in the boundary
/// sweep — the sweep's `try_wait` runs microseconds after the kill, the
/// poll loop below does the reap — and with `exit_status_signal`
/// returning None on Windows the notice was never queued, so `wait`
/// printed nothing while GNU prints the death notice (jobs.c:3385
/// `wait_for` → `notify_and_cleanup`, jobs.c:4625
/// `notify_of_job_status`).
///
/// Deliberately NOT folded into `exit_status_signal`: the other
/// callers of that helper (jobs-table `term_signal`, the SIGINT-unwind
/// sites, the #1604 `fresh_fatal` gate) must keep seeing None on
/// Windows — their Windows wording/timing faces are separate issues,
/// and decoding there would silently re-render the jobs table
/// (`Exit 137` → `Killed`) and re-time the #1604 stash. Only the
/// wait-reap notice path uses this decode, mirroring the boundary
/// reap's already-established convention — including its accepted
/// ambiguity (a natural `exit 137` reads as signal 9, exactly as the
/// boundary reap already reports it).
pub(crate) fn exit_code_signal(status: &std::process::ExitStatus) -> Option<i32> {
    #[cfg(unix)]
    {
        let _ = status;
        None
    }
    #[cfg(not(unix))]
    {
        let code = status.code()?;
        // NTSTATUS fault deaths decode to their signal (O17).
        if let Some(signal) = ntstatus_signal(code as u32) {
            return Some(signal);
        }
        // MSYS/Cygwin wait-status-shaped codes (signal << 8) decode
        // exactly as `process_exit_status` reads them.
        if code > 0 && code % 256 == 0 {
            let signal = code / 256;
            if (1..=64).contains(&signal) {
                return Some(signal);
            }
        }
        // Rubash's TerminateProcess(128+signal) convention, bounded
        // to real signal numbers: a wide natural exit (300) is not
        // a signal death.
        if (129..=192).contains(&code) {
            let code = decode_windows_exit_code(code);
            Some(code - 128)
        } else {
            None
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn run_sh(script: &str) -> std::process::ExitStatus {
        std::process::Command::new("sh")
            .arg("-c")
            .arg(script)
            .status()
            .expect("spawn sh")
    }

    #[test]
    fn signaled_child_reports_128_plus_signal() {
        let status = run_sh("kill -TERM $$");
        assert_eq!(process_exit_status(&status), 128 + libc::SIGTERM);
    }

    #[test]
    fn exited_child_reports_its_code() {
        let status = run_sh("exit 42");
        assert_eq!(process_exit_status(&status), 42);
    }
}

/// O17 (miscfox): a native Windows child's raw exit DWORD is NOT a GNU
/// wait status. GNU jobs.c:2958 `process_exit_status` returns
/// `128 + WTERMSIG` for signal deaths and `WEXITSTATUS` (8-bit,
/// posixwait.h:64 `(s) >> 8`) otherwise — probe (WSL GNU bash 5.3):
/// `exit 300` -> 44, `exit 256` -> 0, SIGSEGV death -> 139. The raw
/// DWORD (`exit 300`, NTSTATUS `0xC0000005`) must map into that
/// vocabulary here, the single `process_exit_status` owner, never
/// leak into `$?`.
#[cfg(all(test, windows))]
mod windows_mapping_tests {
    use super::*;
    use std::os::windows::process::ExitStatusExt;

    fn status_from(code: u32) -> std::process::ExitStatus {
        std::process::ExitStatus::from_raw(code)
    }

    #[test]
    fn native_codes_map_into_gnu_range() {
        assert_eq!(process_exit_status(&status_from(0)), 0);
        assert_eq!(process_exit_status(&status_from(1)), 1);
        assert_eq!(process_exit_status(&status_from(255)), 255);
        assert_eq!(process_exit_status(&status_from(300)), 44);
        // 256 is MSYS-shaped (1 << 8): the shaped-code decode grafted
        // beside this mapping reads it as SIGHUP death (129) — the
        // accepted ambiguity for low-byte-zero codes, captain-flagged
        // in the miscfox report. A GNU parent reads `exit 256` as 0.
        assert_eq!(process_exit_status(&status_from(256)), 129);
        // rubash's TerminateProcess(128+signal) convention stays identity.
        assert_eq!(process_exit_status(&status_from(128 + 15)), 143);
        assert_eq!(process_exit_status(&status_from(128 + 9)), 137);
    }

    #[test]
    fn ntstatus_faults_map_to_signal_deaths() {
        // STATUS_ACCESS_VIOLATION -> SIGSEGV, ILLEGAL_INSTRUCTION ->
        // SIGILL, INTEGER_DIVIDE_BY_ZERO -> SIGFPE, STACK_OVERFLOW ->
        // SIGSEGV (Linux faults these the same way; GNU prints 139/132/136).
        assert_eq!(process_exit_status(&status_from(0xC000_0005)), 139);
        assert_eq!(process_exit_status(&status_from(0xC000_001D)), 132);
        assert_eq!(process_exit_status(&status_from(0xC000_0094)), 136);
        assert_eq!(process_exit_status(&status_from(0xC000_0095)), 136);
        assert_eq!(process_exit_status(&status_from(0xC000_00FD)), 139);
        // Unknown severity-error NTSTATUS: generic failure, never raw.
        assert_eq!(process_exit_status(&status_from(0xC000_9999)), 1);
    }

    #[test]
    fn exit_code_signal_decodes_only_signal_conventions() {
        assert_eq!(exit_code_signal(&status_from(128 + 9)), Some(9));
        assert_eq!(exit_code_signal(&status_from(13 << 8)), Some(13));
        assert_eq!(exit_code_signal(&status_from(0xC000_0005)), Some(11));
        assert_eq!(exit_code_signal(&status_from(300)), None);
        assert_eq!(exit_code_signal(&status_from(42)), None);
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;
    use std::os::windows::process::ExitStatusExt;

    /// O7: an MSYS/Cygwin child killed by SIGPIPE reports the Win32 exit
    /// code `13 << 8` (3328) to a native parent — observed live: both
    /// Git's and coreutils' `yes.exe` return 3328 when their pipe closes.
    /// GNU jobs.c:2958 process_exit_status decodes a signal death as
    /// 128 + WTERMSIG, so PIPESTATUS must read 141, never the raw 3328.
    #[test]
    fn msys_sigpipe_encoded_exit_reports_128_plus_sigpipe() {
        let status = std::process::ExitStatus::from_raw(13 << 8);
        assert_eq!(process_exit_status(&status), 128 + 13);
    }

    #[test]
    fn plain_exit_codes_pass_through() {
        for code in [0u32, 1, 42, 141] {
            let status = std::process::ExitStatus::from_raw(code);
            assert_eq!(process_exit_status(&status), code as i32, "code {code}");
        }
        // O17 (miscfox): wide natural exits truncate to the GNU
        // WEXITSTATUS byte (WSL GNU probe `exit 300` -> 44), composed
        // after the MSYS-shaped decode above — 300 is not shaped, so
        // it reaches the O17 mapping.
        let status = std::process::ExitStatus::from_raw(300);
        assert_eq!(process_exit_status(&status), 44);
    }
}
#[cfg(test)]
mod windows_decode_tests {
    use super::decode_windows_exit_code;

    #[test]
    fn decodes_msys_sigpipe_wait_status_to_141() {
        assert_eq!(decode_windows_exit_code(13 << 8), 141);
        assert_eq!(decode_windows_exit_code(3328), 141);
    }

    #[test]
    fn preserves_normal_and_unrelated_exit_codes() {
        for code in [0, 1, 2, 42, 126, 127, 130, 137, 141, 143, 255, 256] {
            assert_eq!(decode_windows_exit_code(code), code);
        }
        let ctrl_c_ntstatus = 0xC000_013A_u32 as i32;
        assert_eq!(decode_windows_exit_code(ctrl_c_ntstatus), ctrl_c_ntstatus);
    }
}

//! Pooled Windows Job Objects for `fd::spawn_whitelisted` (SEEDJOB steps 1-2).
//!
//! One fresh unnamed job per whitelisted spawn, configured with
//! `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` only — deliberately no
//! `BREAKAWAY_OK`/`SILENT_BREAKAWAY_OK`, so children (and their children)
//! stay in the job and a tree kill is one `TerminateJobObject` call.
//! Jobs are pooled for reuse: `acquire` pops a reaped job or creates one,
//! `release` returns a reaped job to the pool (closing it past the cap).
//! Note the kill-on-close consequence: dropping a job handle over live
//! processes terminates them, so release is only for reaped children.
//! `acquire` returning `None` (creation/config failure) degrades the
//! caller to the pre-SEEDJOB jobless spawn instead of failing it.

use std::sync::{Mutex, OnceLock};
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::JobObjects::{
    CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
};

use crate::fd::windows_impl::HANDLE;
use crate::win32_ffi::{local_handle, sys_handle};

const MAX_POOLED_JOBS: usize = 32;

fn pool() -> &'static Mutex<Vec<HANDLE>> {
    static POOL: OnceLock<Mutex<Vec<HANDLE>>> = OnceLock::new();
    POOL.get_or_init(|| Mutex::new(Vec::new()))
}

fn with_pool<R>(f: impl FnOnce(&mut Vec<HANDLE>) -> R) -> R {
    match pool().lock() {
        Ok(mut guard) => f(&mut guard),
        Err(poisoned) => f(&mut poisoned.into_inner()),
    }
}

fn create_job() -> Option<HANDLE> {
    let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
    if job.is_null() {
        return None;
    }
    let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    let ok = unsafe {
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION as *const std::ffi::c_void,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
    };
    if ok == 0 {
        unsafe {
            CloseHandle(job);
        }
        return None;
    }
    Some(local_handle(job))
}

/// Take a job for one spawn: a pooled reaped job if available, else a
/// freshly created one. `None` means degrade to a jobless spawn.
pub fn acquire() -> Option<std::os::windows::io::OwnedHandle> {
    use std::os::windows::io::FromRawHandle;
    let raw = with_pool(|jobs| jobs.pop()).or_else(create_job)?;
    Some(unsafe {
        std::os::windows::io::OwnedHandle::from_raw_handle(
            raw as std::os::windows::io::RawHandle,
        )
    })
}

/// Return a reaped child's job to the pool for reuse. The caller must
/// guarantee no live processes remain in the job (reap observed first);
/// past the pool cap the handle is closed instead.
pub fn release(job: std::os::windows::io::OwnedHandle) {
    use std::os::windows::io::IntoRawHandle;
    let raw = job.into_raw_handle() as HANDLE;
    let pooled = with_pool(|jobs| {
        if jobs.len() < MAX_POOLED_JOBS {
            jobs.push(raw);
            true
        } else {
            false
        }
    });
    if !pooled {
        unsafe {
            CloseHandle(sys_handle(raw));
        }
    }
}

#[cfg(test)]
pub fn pooled_count() -> usize {
    with_pool(|jobs| jobs.len())
}

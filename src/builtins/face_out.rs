//! Capture-aware stdout/stderr for emulated-external faces.
//!
//! Faces (head/tail/lsblk/timeout/nohup/setsid/userland/doctor) write
//! through here instead of println!/eprintln! so pipeline-stage capture,
//! command substitution, and redirects apply exactly like real builtins
//! (2026-12-13: direct println! bypassed begin_stdout_capture and
//! pipeline output was swallowed).

use std::io::Write;

pub fn out_line(s: &str) {
    let _ = crate::executor::write_global_stdout(s.as_bytes());
    let _ = crate::executor::write_global_stdout(b"\n");
}

pub fn out_str(s: &str) {
    let _ = crate::executor::write_global_stdout(s.as_bytes());
}

pub fn err_line(s: &str) {
    let _ = crate::executor::write_global_stderr(s.as_bytes());
    let _ = crate::executor::write_global_stderr(b"\n");
}

pub fn err_str(s: &str) {
    let _ = crate::executor::write_global_stderr(s.as_bytes());
}

/// Writer adapter for `write!(out, ...)` call sites.
pub struct FaceOut;
impl Write for FaceOut {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        crate::executor::write_global_stdout(buf)?;
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

//! fd layer dispatcher (Q12, docs/TASKBOARD Q12).
//!
//! Two engine landings behind one consumer surface:
//!   - `windows_impl`: the raw-HANDLE table (governance doc 3.6, layer 3).
//!     HANDLE = win32 handle; handle inheritance is opt-in per handle.
//!   - `unix`: POSIX translation. HANDLE = RawFd; fork inherits everything,
//!     `dup` shares the open file description, so the table's core invariant
//!     ("duplicate shares the file offset") is kernel-native.
//!
//! Consumers import `crate::fd::*` unchanged on both platforms.
//!
//! `producer_class` is platform-independent: capture compensation
//! keys on the producer tag (O8/S2), and the governor re-exports the
//! type so leases and capture seams share one definition.

pub mod producer_class;

pub use producer_class::{
    ProducerClass, current_producer, note_producer, producer_for_image, producer_for_program,
    self_image_name,
};

#[cfg(windows)]
#[allow(dead_code)] // Refs #4206: the FdTable harness + Windows-only helpers; separate slice
pub(crate) mod windows_impl;

#[cfg(windows)]
pub use windows_impl::*;

#[cfg(windows)]
#[allow(dead_code)] // SEEDJOB pool: acquire/release from windows_impl spawns
pub(crate) mod job_pool;

#[cfg(unix)]
pub(crate) mod unix;

#[cfg(unix)]
pub use unix::*;

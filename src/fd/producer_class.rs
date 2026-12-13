//! Producer tagging at the fd spawn seam (O8/S2, windows-LF plan
//! §3.1): capture compensation keys on WHO produced the bytes, never
//! on content shape. The classification itself lives with the spawn
//! governor (`crate::governor::ProducerClass` — S1 lane owns the
//! type, its `for_spawn_with_self` core, and the lease field); this
//! module is the fd layer's adapter so spawn sites here
//! (`spawn_whitelisted`, `SpawnedChild`) tag children without
//! importing governor internals.
//!
//! GNU owners: `subst.c:6682 read_comsub` (strip trailing `\n`,
//! subst.c:6775; `\r` pop only under `__MSYS__`, subst.c:6788-6797 —
//! the producer-dialect branch this tag mirrors), `subst.c:7143
//! command_substitute` (the producer child is forked there).

use std::path::Path;

use crate::governor::SpawnKind;

pub use crate::governor::ProducerClass;

/// Classify a spawnable program path against this process's own exe
/// (the fd spawn seam: `spawn_whitelisted` tags the child here).
pub fn producer_for_program(program: &Path) -> ProducerClass {
    let self_image = self_image_name();
    ProducerClass::for_spawn_with_self(
        SpawnKind::External,
        &program.to_string_lossy(),
        self_image.as_deref(),
    )
}

/// Classify a spawned image string (callers that hold only the name
/// a governor lease was admitted under).
pub fn producer_for_image(image: &str) -> ProducerClass {
    let self_image = self_image_name();
    ProducerClass::for_spawn_with_self(SpawnKind::External, image, self_image.as_deref())
}

/// This binary's file name, for self-image comparison.
pub fn self_image_name() -> Option<String> {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.file_name().map(|n| n.to_string_lossy().into_owned()))
}

/// The producer class of the most recent admission on this thread
/// (governor-owned storage; verbatim ForklessChild default).
pub fn current_producer() -> ProducerClass {
    crate::governor::current_producer_class()
}

/// Stamp an in-process producer (builtin output produced without a
/// spawn lease) as this thread's current producer.
pub fn note_producer(producer: ProducerClass) {
    crate::governor::note_producer_class(producer);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn program_image_classification() {
        assert_eq!(
            ProducerClass::for_spawn_with_self(
                SpawnKind::External,
                "C:/tools/gawk.exe",
                None
            ),
            ProducerClass::Native
        );
        assert_eq!(
            ProducerClass::for_spawn_with_self(
                SpawnKind::External,
                "C:/bin/forkless.exe",
                Some("forkless.exe")
            ),
            ProducerClass::ForklessChild
        );
        assert_eq!(
            ProducerClass::for_spawn_with_self(SpawnKind::External, "script.sh", None),
            ProducerClass::Script
        );
    }

    #[test]
    fn only_native_compensates() {
        assert!(ProducerClass::Native.compensates_crlf_pair() == cfg!(windows));
        assert!(!ProducerClass::ForklessChild.compensates_crlf_pair());
        assert!(!ProducerClass::Script.compensates_crlf_pair());
    }
}

//! ssh guard — reroute bare-ssh misuse to the sanctioned rsh transport.
//!
//! The fleet's only sanctioned ssh transport is `rsh` (~/.local/bin/rsh):
//! quote-safe (base64 argv), bounded (ConnectTimeout), prologue-aware.
//! Bare `ssh pens ...` from an agent shell reliably breaks in three ways:
//! (1) local Windows paths fed to remote interpreters
//!     (`ssh pens 'python3 -' < C:/.../script.py` — the `<` is local, the
//!     path string is remote, file-not-found on pens);
//! (2) quoting re-splits at the local shell boundary;
//! (3) unbounded hangs (no ConnectTimeout/ServerAlive).
//!
//! This is a pre-check interception (like sudo's host-capability arm in
//! command_dispatch_primary.rs), NOT a registry claim: `type ssh` keeps
//! reporting the external. Behavior:
//! - `ssh pens|pc <remote-cmd>`      -> execute via rsh -c (same argv tail)
//! - `ssh pens 'python3 -' < local`  -> stdin already local; rsh stdin mode
//! - bare `ssh <other-host> ...`     -> pass through unchanged (not fleet)
//! - `FORKLESS_SSH_PASSTHROUGH=1`    -> pass through unchanged (escape hatch)
//! No refusal path: every shape either reroutes or passes through.

use std::process::Command;

const FLEET_HOSTS: &[&str] = &["pens", "pc"];

pub fn enabled() -> bool {
    match std::env::var("FORKLESS_SSH_PASSTHROUGH").ok().as_deref() {
        Some("1") | Some("on") => false,
        _ => true,
    }
}

/// Returns Some(rsh argv tail) when this ssh invocation should reroute,
/// None to pass through to the real ssh binary.
pub fn reroute_args(args: &[String]) -> Option<Vec<String>> {
    if !enabled() || args.is_empty() {
        return None;
    }
    // ssh [options] host [command...] — find the host operand (first
    // non-option token; options with values are skipped conservatively:
    // any -o/-p/-i/-l/-F/-J/-W/-L/-R/-D present -> pass through, rsh has
    // its own -h/-p and the shape is deliberate).
    let mut i = 0usize;
    while i < args.len() {
        let a = &args[i];
        if a == "--" {
            i += 1;
            break;
        }
        if a.starts_with('-') && a.len() > 1 {
            // value-taking options: bail to passthrough (deliberate shape)
            let opt = &a[1..2];
            if matches!(
                opt,
                "o" | "p" | "i" | "l" | "F" | "J" | "W" | "L" | "R" | "D" | "b" | "c" | "e" | "m"
            ) {
                return None;
            }
            i += 1;
            continue;
        }
        break;
    }
    let host = args.get(i)?;
    let bare_host = host.rsplit('@').next().unwrap_or(host.as_str());
    if !FLEET_HOSTS.contains(&bare_host) {
        return None;
    }
    let tail: Vec<String> = args[i + 1..].to_vec();
    Some(tail)
}

/// Execute the rerouted invocation through rsh. Returns the child exit
/// code, or None when passthrough is required (caller runs real ssh).
pub fn execute_rerouted(args: &[String]) -> Option<i32> {
    let tail = reroute_args(args)?;
    let rsh = resolve_rsh()?;
    let mut cmd = Command::new(&rsh);
    if tail.is_empty() {
        // interactive-ish login shape: rsh with no stdin script runs
        // ~/.local/bin/rcmd semantics; closest safe equivalent.
        cmd.arg("-c").arg("exec bash -l");
    } else {
        cmd.arg("-c").arg(tail.join(" "));
    }
    // Governor admission (funnel completion): deny/wait declines
    // the reroute (None) — the caller's real-ssh passthrough still
    // leases at the external funnel, so no ungoverned spawn path
    // opens on this side.
    let gov_lease = match crate::governor::admit_verdict(
        crate::governor::SpawnKind::External,
        &rsh.to_string_lossy(),
        &crate::governor::current_lineage(),
    ) {
        crate::governor::AdmitVerdict::Ready(lease) => lease,
        crate::governor::AdmitVerdict::Waiting {
            kind,
            retry_after_ms,
            obligation,
        } => {
            crate::builtins::face_out::err_line(&format!(
                "[forkless ssh_guard: governor waiting ({kind}, retry_after_ms={retry_after_ms}, obligation={obligation})]"
            ));
            return None;
        }
        crate::governor::AdmitVerdict::Forbidden(reason) => {
            crate::builtins::face_out::err_line(&format!(
                "[forkless ssh_guard: governor denied spawn ({})]",
                reason.as_str()
            ));
            return None;
        }
    };
    cmd.env(crate::governor::GOV_TOKEN_ENV, gov_lease.token());
    match cmd.status() {
        // O17 (miscfox2): route through the wait-status owner —
        // raw native DWORDs (wide exits, NTSTATUS) never surface.
        Ok(status) => {
            crate::governor::mark_executed(&gov_lease);
            Some(crate::executor::wait_status::process_exit_status(&status))
        }
        Err(e) => {
            crate::builtins::face_out::err_line(&format!(
                "[forkless ssh_guard: rsh spawn failed ({e})]"
            ));
            None
        }
    }
}

fn resolve_rsh() -> Option<std::path::PathBuf> {
    if let Ok(v) = std::env::var("RSH") {
        let p = std::path::PathBuf::from(v);
        if p.exists() {
            return Some(p);
        }
    }
    // Extensionless scripts cannot be CreateProcess'd directly: invoke
    // through this very binary (`forkless <rsh-path>`), same pattern as
    // fluxling_hook. Existence check on ~/.local/bin/rsh.
    let home = std::env::var("HOME").unwrap_or_default();
    let p = std::path::PathBuf::from(home)
        .join(".local")
        .join("bin")
        .join("rsh");
    p.exists().then_some(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fleet_host_reroutes() {
        std::env::remove_var("FORKLESS_SSH_PASSTHROUGH");
        let a: Vec<String> = ["pens", "hostname"].iter().map(|s| s.to_string()).collect();
        assert_eq!(reroute_args(&a), Some(vec!["hostname".to_string()]));
        let a: Vec<String> = ["toxic@pens", "ls"].iter().map(|s| s.to_string()).collect();
        assert!(reroute_args(&a).is_some());
    }

    #[test]
    fn foreign_host_passes_through() {
        let a: Vec<String> = ["example.com", "ls"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(reroute_args(&a), None);
    }

    #[test]
    fn deliberate_options_pass_through() {
        let a: Vec<String> = ["-p", "2222", "pens", "ls"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(reroute_args(&a), None);
        let a: Vec<String> = ["-o", "BatchMode=yes", "pens", "ls"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(reroute_args(&a), None);
    }
}

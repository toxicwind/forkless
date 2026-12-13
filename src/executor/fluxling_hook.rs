//! fluxling failure hook — architectural auto-step on command failure.
//!
//! When a simple command fails to resolve or spawn (127/126 class),
//! instead of the shell silently reporting not-found, this hook asks
//! Pens fluxling (canonical: ~/pens/flux/product/fluxling over rsh) for
//! the closest viable command via its index — the same smartapply
//! lineage used for patch rebasing, here used as a *suggestion* channel.
//! The agent receives candidates on stderr (never stdout data), plus
//! the exact command to retry. Nothing auto-executes.
//!
//! Opt-outs: FORKLESS_NO_FLUXLING=1, non-interactive batch with
//! FORKLESS_FLUXLING=0. Fail-open: any hook error returns None and the
//! normal 127 path proceeds unchanged.

use std::process::Command;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct Suggestion {
    pub command: String,
    pub score: f32,
    pub reason: String,
}

/// Re-entry depth of the suggestion hook. The hook spawns this very
/// binary (`forkless <rsh>`) to reach Pens fluxling; without a guard,
/// any failed lookup inside that inner shell re-triggers the hook and
/// spawns again — an unbounded linear self-spawn chain (228-deep
/// forkless.exe chain observed 2026-12-13, precheckcf hang-roots).
/// The child is spawned with depth+1; at depth >= 1 the hook is
/// disabled outright (fail-open to the normal 127 path).
fn hook_depth() -> u32 {
    std::env::var("FORKLESS_FLUXLING_HOOK_DEPTH")
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0)
}

pub fn enabled() -> bool {
    // Governor lineage supersedes the legacy depth env: a hook-lookup
    // lease at depth >= 1 in the causal chain means we are already
    // inside a hook-spawned shell. Depth env kept as compat floor
    // for parents spawned by pre-governor binaries.
    if crate::governor::current_lineage().depth >= 1 {
        return false;
    }
    if hook_depth() >= 1 {
        return false;
    }
    if std::env::var_os("FORKLESS_NO_FLUXLING").is_some() {
        return false;
    }
    match std::env::var("FORKLESS_FLUXLING").ok().as_deref() {
        Some("0") | Some("off") => false,
        _ => true,
    }
}

/// Ask Pens fluxling for candidates for a failed command name.
/// Returns at most 3 suggestions; empty on any failure (fail-open).
pub fn suggest(failed: &str) -> Vec<Suggestion> {
    if !enabled() || failed.is_empty() {
        return Vec::new();
    }
    // Fluxling lives on pens; candidate scoring runs there via the
    // sanctioned rsh transport (base64 stdin script — quote-safe).
    // Scoring is edit-distance over the known face/userland registry
    // (fluxling's strength is fuzzy matching, not a search_index API —
    // verified absent on pens 2026-12-13, core.py has no such function).
    let script = format!(
        "#!/bin/bash\n/home/toxic/fluxling-venv/bin/python3 - <<'PY'\n\
import difflib\nfailed={failed:?}\n\
cands=set()\n\
import os, glob\n\
for d in [os.path.expanduser('~/.local/bin'), '/home/toxic/pens/flux/product/fluxling']:\n    for p in glob.glob(d+'/*'):\n        cands.add(os.path.basename(p))\n\
for c in 'head tail timeout nohup setsid lsblk pgrep pkill killall ps pstree w userland doctor grep find cat ls echo cd pwd'.split():\n    cands.add(c)\n\
scored=[]\n\
for c in cands:\n    r=difflib.SequenceMatcher(None, failed, c).ratio()\n    if r>0.6: scored.append((r,c))\n\
scored.sort(reverse=True)\n\
for r,c in scored[:3]:\n    print(f\"{{r:.3f}}\\t{{c}}\\tsimilar-name\")\n\
PY\n"
    );
    // Spawn rsh by absolute path: bare `rsh` is an extensionless script
    // CreateProcess cannot resolve on Windows (WinError 2) — the hook
    // silently failed every time before this (2026-12-13 live proof:
    // `hed` produced no suggestions). Resolution order: RSH env override,
    // ~/.local/bin/rsh, then bare name as last resort.
    let rsh_prog = std::env::var("RSH").ok().filter(|s| !s.is_empty()).map(std::path::PathBuf::from)
        .filter(|p| p.exists())
        .or_else(|| {
            let p = std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default())
                .join(".local").join("bin").join("rsh");
            p.exists().then_some(p)
        });
    // Extensionless scripts cannot be CreateProcess'd on Windows; run
    // rsh through this very forkless binary (`forkless rsh`) so its
    // script resolution applies. Falls back to bare rsh name.
    let mut cmd = match &rsh_prog {
        Some(p) => {
            let selfexe = std::env::current_exe().unwrap_or_default();
            let mut c = Command::new(selfexe);
            c.arg(p.to_string_lossy().into_owned());
            c
        }
        None => Command::new("rsh"),
    };
    // Governor lease (mutated plan): the hook spawn propagates a
    // causal lineage token; admission denies chaining outright
    // (HookLookup depth cap 1 + cycle check), so the inner shell's
    // own failed lookups take the plain 127 path. Legacy depth env
    // written alongside for pre-governor parent/child pairs.
    let lineage = crate::governor::current_lineage();
    let lease = match crate::governor::admit(
        crate::governor::SpawnKind::HookLookup,
        "rsh-suggest",
        &lineage,
    ) {
        Ok(lease) => lease,
        Err(_) => return Vec::new(),
    };
    cmd.env(crate::governor::GOV_TOKEN_ENV, lease.token());
    cmd.env("FORKLESS_FLUXLING_HOOK_DEPTH", lease.depth().to_string());
    let out = cmd
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .and_then(|mut child| {
            crate::governor::mark_executed(&lease);
            use std::io::Write;
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(script.as_bytes());
            }
            let mut buf = Vec::new();
            let mut stdout = child.stdout.take().unwrap();
            use std::io::Read;
            let _ = stdout.read_to_end(&mut buf);
            let status = child.wait()?;
            if status.success() {
                Ok(buf)
            } else {
                Err(std::io::Error::new(std::io::ErrorKind::Other, "rsh failed"))
            }
        });
    let Ok(bytes) = out else { return Vec::new() };
    let text = String::from_utf8_lossy(&bytes);
    let mut sugg = Vec::new();
    for line in text.lines().take(3) {
        let mut parts = line.splitn(3, '\t');
        let (Some(score_s), Some(cmd), reason) = (parts.next(), parts.next(), parts.next().unwrap_or("")) else {
            continue;
        };
        let score: f32 = score_s.parse().unwrap_or(0.0);
        if !cmd.is_empty() {
            sugg.push(Suggestion {
                command: cmd.to_string(),
                score,
                reason: reason.to_string(),
            });
        }
    }
    sugg
}

/// Render suggestions for the agent on stderr (data channel stays pure).
pub fn render(failed: &str, sugg: &[Suggestion]) -> String {
    let mut s = format!("[fluxling: '{failed}' not found — close matches:]\n");
    for g in sugg {
        s.push_str(&format!("  {} (score {:.2}) {}\n", g.command, g.score, g.reason));
    }
    s.push_str("[fluxling: retry with the exact command above; nothing was auto-run]\n");
    s
}

/// Auto-step entry: called at every CommandNotFound (127) site.
/// Prints close matches to stderr only; never executes anything;
/// fail-open (any error = normal 127 path unchanged).
pub fn notify_failed(failed: &str) {
    if !enabled() || failed.len() < 3 || failed.contains('/') {
        return;
    }
    let sugg = suggest(failed);
    if !sugg.is_empty() {
        eprint!("{}", render(failed, &sugg));
    }
}

pub fn hook_timeout() -> Duration {
    Duration::from_secs(8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hook_depth_guard_disables_reentry() {
        // Inner hook-spawned shell (depth>=1) must never re-trigger the
        // hook — that re-entry was the 228-deep self-spawn chain.
        std::env::set_var("FORKLESS_FLUXLING_HOOK_DEPTH", "1");
        assert!(!enabled());
        assert!(suggest("hed").is_empty());
        std::env::set_var("FORKLESS_FLUXLING_HOOK_DEPTH", "99");
        assert!(!enabled());
        std::env::remove_var("FORKLESS_FLUXLING_HOOK_DEPTH");
        assert_eq!(hook_depth(), 0);
    }

    #[test]
    fn disabled_by_env() {
        std::env::set_var("FORKLESS_NO_FLUXLING", "1");
        assert!(!enabled());
        std::env::remove_var("FORKLESS_NO_FLUXLING");
    }

    #[test]
    fn render_shapes() {
        let s = render("hed", &[Suggestion { command: "head".into(), score: 0.91, reason: "edit distance".into() }]);
        assert!(s.contains("head"));
        assert!(s.contains("nothing was auto-run"));
    }
}

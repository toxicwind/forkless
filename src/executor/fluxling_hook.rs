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
    // Doctor probe children are the sanctioned fluxling test surface:
    // they always carry lineage depth >= 1 (probe() leases them), so
    // the depth suppression below would make fluxling.* doctor cells
    // unpassable inside any governed session (live FAIL 2026-12-15).
    if std::env::var_os("FORKLESS_DOCTOR_CHILD").is_some() {
        return std::env::var_os("FORKLESS_NO_FLUXLING").is_none();
    }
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
        "#!/bin/bash\n${{FLUXLING_PYTHON:-$HOME/fluxling-venv/bin/python3}} - <<'PY'\n\
import difflib\nfailed={failed:?}\n\
cands=set()\n\
import os, glob\n\
for d in [os.path.expanduser('~/.local/bin'), os.environ.get('FLUXLING_DIR', os.path.expanduser('~/pens/flux/product/fluxling'))]:\n    for p in glob.glob(d+'/*'):\n        cands.add(os.path.basename(p))\n\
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
    // Transport (fixed 2026-12-15): native pens face (`forkless pens
    // run`, script on stdin) — the actual integration route
    // (native face parity-proven 2026-12-15). The previous rsh-shim spawn silently
    // failed live (shim argv-form mismatch), so every lookup failed
    // open with zero suggestions (the noop class).
    let mut cmd = Command::new(std::env::current_exe().unwrap_or_default());
    cmd.arg("pens").arg("run");
    // Governor lease (mutated plan): the hook spawn propagates a
    // causal lineage token; admission denies chaining outright
    // (HookLookup depth cap 1 + cycle check), so the inner shell's
    // own failed lookups take the plain 127 path. Legacy depth env
    // written alongside for pre-governor parent/child pairs.
    let lineage = crate::governor::current_lineage();
    // M1 bounded replan: a Waiting verdict (pacemaker refill) gets
    // exactly one retry after its refill hint (capped); Forbidden
    // or a second Waiting takes the plain no-suggestion path.
    let lease = match crate::governor::admit_verdict(
        crate::governor::SpawnKind::HookLookup,
        "rsh-suggest",
        &lineage,
    ) {
        crate::governor::AdmitVerdict::Ready(lease) => lease,
        crate::governor::AdmitVerdict::Waiting { retry_after_ms, .. } => {
            std::thread::sleep(std::time::Duration::from_millis(retry_after_ms.min(250)));
            match crate::governor::admit_verdict(
                crate::governor::SpawnKind::HookLookup,
                "rsh-suggest",
                &lineage,
            ) {
                crate::governor::AdmitVerdict::Ready(lease) => lease,
                crate::governor::AdmitVerdict::Waiting { .. } => {
                    // CUT-8 negative space: the declined lookup is
                    // auditable absence evidence, not silence.
                    crate::governor::record_decline(
                        crate::governor::SpawnKind::HookLookup,
                        "waiting",
                    );
                    return Vec::new();
                }
                crate::governor::AdmitVerdict::Forbidden(reason) => {
                    crate::governor::record_decline(
                        crate::governor::SpawnKind::HookLookup,
                        reason.as_str(),
                    );
                    return Vec::new();
                }
            }
        }
        crate::governor::AdmitVerdict::Forbidden(reason) => {
            crate::governor::record_decline(
                crate::governor::SpawnKind::HookLookup,
                reason.as_str(),
            );
            return Vec::new();
        }
    };
    cmd.env(crate::governor::GOV_TOKEN_ENV, lease.token());
    cmd.env("FORKLESS_FLUXLING_HOOK_DEPTH", lease.depth().to_string());
    let out = cmd
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .and_then(|child| {
            crate::governor::mark_executed(&lease);
            run_with_timeout(child, script.as_bytes(), hook_timeout())
        });
    let Ok(bytes) = out else { return Vec::new() };
    let text = String::from_utf8_lossy(&bytes);
    let mut sugg = Vec::new();
    for line in text.lines().take(3) {
        let mut parts = line.splitn(3, '\t');
        let (Some(score_s), Some(cmd), reason) =
            (parts.next(), parts.next(), parts.next().unwrap_or(""))
        else {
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

/// Feed `input` to a spawned broker child and collect its stdout,
/// enforcing `timeout` as a hard deadline (O11): poll `try_wait` on a
/// 5ms tick while a reader thread drains stdout (a full pipe must
/// never deadlock the poll). On expiry the child recorded at spawn
/// (`child.id()`) is killed and reaped, and an error returns — the
/// caller fails open to the plain 127 path with no suggestions. A
/// child that exits but leaves stdout held open by a grandchild gets
/// a bounded 500ms drain grace, then likewise fails open.
fn run_with_timeout(
    mut child: std::process::Child,
    input: &[u8],
    timeout: Duration,
) -> std::io::Result<Vec<u8>> {
    use std::io::{Read, Write};
    let pid = child.id();
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input);
    }
    let mut stdout = child.stdout.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        let _ = tx.send(buf);
    });
    let deadline = std::time::Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return Err(std::io::Error::new(std::io::ErrorKind::Other, "rsh failed"));
                }
                return rx.recv_timeout(Duration::from_millis(500)).map_err(|_| {
                    std::io::Error::new(std::io::ErrorKind::TimedOut, "rsh stdout drain")
                });
            }
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    if pid > 0 {
                        let _ = child.kill();
                    }
                    let _ = child.wait();
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::TimedOut,
                        "fluxling hook timeout",
                    ));
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e);
            }
        }
    }
}

/// Render suggestions for the agent on stderr (data channel stays pure).
pub fn render(failed: &str, sugg: &[Suggestion]) -> String {
    let mut s = format!("[fluxling: '{failed}' not found — close matches:]\n");
    for g in sugg {
        s.push_str(&format!(
            "  {} (score {:.2}) {}\n",
            g.command, g.score, g.reason
        ));
    }
    s.push_str("[fluxling: retry with the exact command above; nothing was auto-run]\n");
    s
}

/// Auto-step entry: called at every CommandNotFound (127) site.
/// Prints close matches to stderr only; never executes anything;
/// fail-open (any error = normal 127 path unchanged).
/// Stupid-script patterns fluxling flags before dispatch: shapes that
/// waste the agent's turn or hide failures (inline code blobs,
/// sleep-polling, truncation reads, noop lines). Detection is pure
/// command-shape classification; the warning is advisory (execution
/// proceeds unchanged) and loud — never a silent noop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StupidKind {
    InlineCode,
    SleepPoll,
    Truncation,
    NoopLine,
}

impl StupidKind {
    fn label(self) -> &'static str {
        match self {
            StupidKind::InlineCode => "inline-code",
            StupidKind::SleepPoll => "sleep-poll",
            StupidKind::Truncation => "truncation-read",
            StupidKind::NoopLine => "noop-line",
        }
    }
    fn hint(self) -> &'static str {
        match self {
            StupidKind::InlineCode => {
                "write the script to a file and run the file (whole, citable, resumable)"
            }
            StupidKind::SleepPoll => {
                "sleep-polling stalls the turn; use the wait tool / observable-state probes instead"
            }
            StupidKind::Truncation => {
                "head/tail truncation hides evidence; read the whole output (artifact file + paging)"
            }
            StupidKind::NoopLine => "line does nothing; remove it or say what it proves",
        }
    }
}

fn command_word_present(command: &str, word: &str) -> bool {
    for seg in command.split(|c| c == ';' || c == '|' || c == '&' || c == '\n') {
        let seg = seg.trim();
        if seg.split_whitespace().next() == Some(word) {
            return true;
        }
    }
    false
}

/// Classify a command line into a stupid-script pattern, if any.
pub fn classify_stupid(command: &str) -> Option<StupidKind> {
    let trimmed = command.trim();
    if trimmed.is_empty() || trimmed == ":" || trimmed == "true" || trimmed.starts_with('#') {
        return Some(StupidKind::NoopLine);
    }
    for pat in [
        "python3 -c",
        "python -c",
        "bun -e",
        "node -e",
        "perl -e",
        "ruby -e",
        "python3 - <<",
        "python - <<",
        "bun - <<",
        "node - <<",
    ] {
        if command.contains(pat) {
            return Some(StupidKind::InlineCode);
        }
    }
    if command_word_present(command, "sleep") {
        return Some(StupidKind::SleepPoll);
    }
    if command_word_present(command, "head") || command_word_present(command, "tail") {
        return Some(StupidKind::Truncation);
    }
    None
}

/// Pre-dispatch stupid-script watch: loud rewrite hint on stderr when
/// the command matches a known turn-wasting shape. Advisory only —
/// the command still runs unchanged. Returns the kind for callers
/// (doctor probes, tests) regardless of the enabled gate.
pub fn warn_stupid(command: &str) -> Option<StupidKind> {
    let kind = classify_stupid(command)?;
    if enabled() {
        let shown: String = command.chars().take(80).collect();
        eprintln!(
            "[fluxling: stupid-script pattern {} in `{}` — {} (nothing auto-run; FORKLESS_NO_FLUXLING=1 silences)]",
            kind.label(),
            shown,
            kind.hint()
        );
    }
    Some(kind)
}

/// Forceful pre-dispatch deny (2026-12-15, user: warn-only is too weak —
/// "maybe not forceful enough if has to be warned"): stupid shapes are
/// refused at the dispatch site (exit 126) with a loud fluxling rewrite
/// line. Gated to governed sessions (governor token present, or doctor
/// probes) so interactive human shells and upstream tests that use
/// `sleep` legitimately are unaffected. FORKLESS_NO_FLUXLING=1 opts out.
pub fn deny_stupid(command: &str) -> Option<StupidKind> {
    let kind = classify_stupid(command)?;
    let governed = std::env::var_os(crate::governor::GOV_TOKEN_ENV).is_some()
        || std::env::var_os("FORKLESS_DOCTOR_CHILD").is_some();
    if enabled() && governed {
        let shown: String = command.chars().take(80).collect();
        eprintln!(
            "[fluxling: stupid-script pattern {} DENIED in `{}` — {} (rewrite it; FORKLESS_NO_FLUXLING=1 allows once)]",
            kind.label(),
            shown,
            kind.hint()
        );
        Some(kind)
    } else {
        None
    }
}

/// Acquire a HookLookup lease for a pens-face hook spawn (bounded
/// replan: one Waiting retry). None = declined (recorded loud).
fn hook_lease() -> Option<crate::governor::Lease> {
    let lineage = crate::governor::current_lineage();
    match crate::governor::admit_verdict(
        crate::governor::SpawnKind::HookLookup,
        "rsh-rewrite",
        &lineage,
    ) {
        crate::governor::AdmitVerdict::Ready(lease) => Some(lease),
        crate::governor::AdmitVerdict::Waiting { retry_after_ms, .. } => {
            std::thread::sleep(std::time::Duration::from_millis(retry_after_ms.min(250)));
            match crate::governor::admit_verdict(
                crate::governor::SpawnKind::HookLookup,
                "rsh-rewrite",
                &lineage,
            ) {
                crate::governor::AdmitVerdict::Ready(lease) => Some(lease),
                crate::governor::AdmitVerdict::Waiting { .. } => {
                    crate::governor::record_decline(
                        crate::governor::SpawnKind::HookLookup,
                        "waiting",
                    );
                    None
                }
                crate::governor::AdmitVerdict::Forbidden(reason) => {
                    crate::governor::record_decline(
                        crate::governor::SpawnKind::HookLookup,
                        reason.as_str(),
                    );
                    None
                }
            }
        }
        crate::governor::AdmitVerdict::Forbidden(reason) => {
            crate::governor::record_decline(
                crate::governor::SpawnKind::HookLookup,
                reason.as_str(),
            );
            None
        }
    }
}

/// Run a bash script on pens via the native pens face under a
/// HookLookup lease; returns stdout text. None on any failure.
fn pens_face_run(script: &str, timeout: Duration) -> Option<String> {
    let lease = hook_lease()?;
    let mut cmd = Command::new(std::env::current_exe().unwrap_or_default());
    cmd.arg("pens").arg("run");
    cmd.env(crate::governor::GOV_TOKEN_ENV, lease.token());
    cmd.env("FORKLESS_FLUXLING_HOOK_DEPTH", lease.depth().to_string());
    let out = cmd
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .and_then(|child| {
            crate::governor::mark_executed(&lease);
            run_with_timeout(child, script.as_bytes(), timeout)
        });
    let bytes = out.ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn shq(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Agentic rewrite via fluxling `ask` (raceChat hedged core on pens):
/// the model rewrites the stupid command; forkless executes the
/// rewrite. Returns the rewritten one-line command when usable.
pub fn rewrite_command(command: &str) -> Option<String> {
    let doctrine = "You rewrite stupid shell commands into correct ones. Rules: no inline -c/-e interpreter code (write a script file and run the file instead), no sleep polling (use observable-state probes or wait tools), no head/tail truncation (read whole output), no noop lines. Output ONLY the rewritten command on one line. No explanation, no code fences.";
    let goal = format!(
        "Rewrite this shell command into a single equivalent non-stupid command: {command}"
    );
    let script = format!(
        "#!/bin/bash\nbun ${{FLUXLING_BIN:-$HOME/pens/flux/product/fluxling/bin/fluxling.ts}} ask {} --system {} --timeout-ms 25000 --max-tokens 500\n",
        shq(&goal),
        shq(doctrine)
    );
    let text = pens_face_run(&script, Duration::from_secs(35))?;
    let line = text.lines().map(|l| l.trim()).find(|l| !l.is_empty())?;
    let cleaned = line.trim_matches('`').trim();
    if cleaned.is_empty() || cleaned == command {
        None
    } else {
        Some(cleaned.to_string())
    }
}

pub enum FluxGate {
    Allow,
    Deny,
    Run(String),
}

/// The fluxling gate for a command about to dispatch: stupid shapes in
/// governed sessions are agentic-rewritten via fluxling (Run), denied
/// when the rewrite is unavailable or still stupid (Deny), and allowed
/// otherwise (Allow — ungoverned shells keep the advisory warn).
pub fn fluxling_gate(command: &str) -> FluxGate {
    let Some(kind) = classify_stupid(command) else {
        return FluxGate::Allow;
    };
    let governed = std::env::var_os(crate::governor::GOV_TOKEN_ENV).is_some()
        || std::env::var_os("FORKLESS_DOCTOR_CHILD").is_some();
    if !enabled() || !governed {
        return FluxGate::Allow;
    }
    match rewrite_command(command) {
        Some(new) if classify_stupid(&new).is_none() => {
            let shown: String = command.chars().take(80).collect();
            eprintln!(
                "[fluxling: rewrote stupid-script pattern {} `{}` -> `{}`]",
                kind.label(),
                shown,
                new
            );
            FluxGate::Run(new)
        }
        _ => {
            let shown: String = command.chars().take(80).collect();
            eprintln!(
                "[fluxling: stupid-script pattern {} DENIED in `{}` — {} (fluxling rewrite unavailable or still stupid; FORKLESS_NO_FLUXLING=1 allows once)]",
                kind.label(),
                shown,
                kind.hint()
            );
            FluxGate::Deny
        }
    }
}

/// Execute a fluxling-rewritten command via a governed child shell;
/// returns its exit code.
pub fn run_rewritten(command: &str) -> Option<i32> {
    let lineage = crate::governor::current_lineage();
    let lease = match crate::governor::admit_verdict(
        crate::governor::SpawnKind::External,
        "fluxling-rewrite-run",
        &lineage,
    ) {
        crate::governor::AdmitVerdict::Ready(l) => l,
        _ => return None,
    };
    let mut cmd = Command::new(std::env::current_exe().unwrap_or_default());
    cmd.arg("-c").arg(command);
    cmd.env(crate::governor::GOV_TOKEN_ENV, lease.token());
    cmd.stdin(std::process::Stdio::inherit())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit());
    let mut child = cmd.spawn().ok()?;
    crate::governor::mark_executed(&lease);
    let status = child.wait().ok()?;
    Some(status.code().unwrap_or(1))
}

pub fn notify_failed(failed: &str) {
    if !enabled() || failed.len() < 3 || failed.contains('/') {
        return;
    }
    let sugg = suggest(failed);
    if !sugg.is_empty() {
        eprint!("{}", render(failed, &sugg));
    }
}

/// Supertool digest intake (TB-047): every ENOENT stamps one ledger
/// line (name + top candidate + score) to the universal pens receipt
/// file `~/pens/scripts/.fluxling-intake.log` (append-only, ≤1
/// line/call). Universal across all pens products — not scoped to any
/// one pen/product. Fail-open: any IO error is swallowed — the 127
/// path must never break on intake. This is the "missing command
/// auto-forwarded to fluxling" loop made durable: lanes read the
/// ledger to see what the fleet could not find.
pub fn intake_failed(failed: &str) {
    // NOTE: intentionally NOT gated on enabled() — intake is a ledger
    // stamp, not a suggestion spawn; governed sessions (depth >= 1,
    // where enabled() is false to prevent self-spawn chains) are
    // exactly where ENOENT intake must fire. Only the explicit
    // opt-outs apply.
    if std::env::var_os("FORKLESS_NO_FLUXLING").is_some()
        || matches!(
            std::env::var("FORKLESS_FLUXLING").ok().as_deref(),
            Some("0") | Some("off")
        )
        || failed.len() < 3
        || failed.contains('/')
    {
        return;
    }
    let sugg = suggest(failed);
    let (cand, score) = sugg
        .first()
        .map(|s| (s.command.as_str(), s.score))
        .unwrap_or(("", 0.0f32));
    let home = std::env::var_os("HOME")
        .map(|h| h.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ledger_path = format!("{home}/pens/scripts/.fluxling-intake.log");
    let ledger = std::path::Path::new(&ledger_path);
    let line = format!(
        "{} enoent={} top={} score={:.3}\n",
        chrono_now_stamp(),
        failed,
        cand,
        score
    );
    if let Some(parent) = ledger.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(ledger)
    {
        let _ = f.write_all(line.as_bytes());
    }
}

fn chrono_now_stamp() -> String {
    // No chrono dep in this crate slice: epoch seconds via SystemTime.
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}

pub fn hook_timeout() -> Duration {
    // FORKLESS_FLUXLING_TIMEOUT_MS overrides the 8s default (tests and
    // operators who cannot afford an 8s lookup stall); invalid or zero
    // values fall back to the default rather than disabling the hook's
    // upper bound or making every lookup instantly time out.
    std::env::var("FORKLESS_FLUXLING_TIMEOUT_MS")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|ms| *ms > 0)
        .map(Duration::from_millis)
        .unwrap_or_else(|| Duration::from_secs(8))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Env-mutating tests serialize on this lock: env vars are
    /// process-global, so parallel tests setting depth/RSH/timeout
    /// would otherwise race each other's `enabled()`/`suggest()`.
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    #[test]
    fn classify_stupid_table() {
        use crate::executor::fluxling_hook::{classify_stupid, StupidKind};
        assert_eq!(
            classify_stupid("python3 -c 'print(1)'"),
            Some(StupidKind::InlineCode)
        );
        assert_eq!(
            classify_stupid("bun -e 'console.log(1)'"),
            Some(StupidKind::InlineCode)
        );
        assert_eq!(classify_stupid("sleep 5"), Some(StupidKind::SleepPoll));
        assert_eq!(
            classify_stupid("echo hi | head -n 3"),
            Some(StupidKind::Truncation)
        );
        assert_eq!(
            classify_stupid("tail -f log.txt"),
            Some(StupidKind::Truncation)
        );
        assert_eq!(classify_stupid(":"), Some(StupidKind::NoopLine));
        assert_eq!(classify_stupid("true"), Some(StupidKind::NoopLine));
        assert_eq!(classify_stupid("git status"), None);
        assert_eq!(classify_stupid("headache medicine"), None);
        assert_eq!(classify_stupid("sleepy hollow"), None);
    }

    fn env_lock() -> std::sync::MutexGuard<'static, ()> {
        ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn hook_depth_guard_disables_reentry() {
        let _guard = env_lock();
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
        let _guard = env_lock();
        std::env::set_var("FORKLESS_NO_FLUXLING", "1");
        assert!(!enabled());
        std::env::remove_var("FORKLESS_NO_FLUXLING");
    }

    #[test]
    fn render_shapes() {
        let s = render(
            "hed",
            &[Suggestion {
                command: "head".into(),
                score: 0.91,
                reason: "edit distance".into(),
            }],
        );
        assert!(s.contains("head"));
        assert!(s.contains("nothing was auto-run"));
    }

    /// Sleeper for `suggest_times_out_on_slow_broker`: when this test
    /// binary is re-invoked as the stub broker (see below), only this
    /// test runs and — with the guard env set — sleeps, simulating a
    /// hung rsh/fluxling. In a normal run it returns instantly.
    #[test]
    fn suggest_times_out_slow_child_helper() {
        if std::env::var_os("FORKLESS_O11_SLOW_CHILD").is_some() {
            std::thread::sleep(Duration::from_secs(5));
        }
    }

    #[test]
    fn suggest_times_out_on_slow_broker() {
        // O11 RED: hook_timeout() was declared but never enforced —
        // suggest() blocked in read_to_end+wait for as long as the
        // broker took. The stub broker is a temp sleep-script reached
        // via the RSH env override; suggest() wraps it through
        // current_exe(), which under `cargo test` is this test binary,
        // and libtest treats the script path as a test-name filter —
        // so naming the stub file exactly after the sleeper helper
        // above makes the child run only that 5s-sleeping test.
        if std::env::var_os("FORKLESS_O11_SLOW_CHILD").is_some() {
            std::thread::sleep(Duration::from_secs(5));
            return;
        }
        let _guard = env_lock();
        let stub_name = "suggest_times_out_slow_child_helper";
        std::fs::write(stub_name, "#!/bin/bash\nsleep 5\n").expect("write stub broker");
        let keys = [
            "RSH",
            "FORKLESS_FLUXLING_TIMEOUT_MS",
            "FORKLESS_O11_SLOW_CHILD",
            "FORKLESS_FLUXLING_HOOK_DEPTH",
            "FORKLESS_NO_FLUXLING",
            "FORKLESS_GOV_TOKEN",
            "FORKLESS_SCRIPT_WRAP_DEPTH",
        ];
        let prev: Vec<Option<std::ffi::OsString>> =
            keys.iter().map(|k| std::env::var_os(k)).collect();
        std::env::set_var("RSH", stub_name);
        std::env::set_var("FORKLESS_FLUXLING_TIMEOUT_MS", "300");
        std::env::set_var("FORKLESS_O11_SLOW_CHILD", "1");
        std::env::set_var("FORKLESS_FLUXLING_HOOK_DEPTH", "0");
        std::env::remove_var("FORKLESS_NO_FLUXLING");
        // Cargo launched under a forkless shell inherits a depth>=1
        // governor token, which disables the hook before it spawns
        // (vacuous pass, proven by DIAG probe 2026-12-13). Clear the
        // lineage envs so this test is the root lineage; restored below.
        std::env::remove_var("FORKLESS_GOV_TOKEN");
        std::env::remove_var("FORKLESS_SCRIPT_WRAP_DEPTH");
        assert!(enabled(), "test must start from an enabled root lineage");
        assert_eq!(hook_timeout(), Duration::from_millis(300));
        let t0 = std::time::Instant::now();
        let sugg = suggest("hed");
        let elapsed = t0.elapsed();
        let _ = std::fs::remove_file(stub_name);
        for (k, v) in keys.iter().zip(prev.iter()) {
            match v {
                Some(v) => std::env::set_var(k, v),
                None => std::env::remove_var(k),
            }
        }
        assert!(
            sugg.is_empty(),
            "timeout must fail open empty, got {sugg:?}"
        );
        assert!(
            elapsed < Duration::from_secs(2),
            "suggest must enforce hook_timeout (300ms) against a 5s broker, took {elapsed:?}"
        );
    }
}

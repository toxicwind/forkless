//! Spawn governor — the agentic-runtime contract for every process this
//! shell creates (mutated plan 2026-12-13; see
//! docs/governor-mutation-2026-12-13.md).
//!
//! Why this exists (the 2008 shape it replaces): the previous guards
//! were per-symptom env-var counters (FORKLESS_FLUXLING_HOOK_DEPTH,
//! FORKLESS_SCRIPT_WRAP_DEPTH) — ambient, spoofable, resettable by any
//! child, and blind to in-process re-entry. December-2026 agentic
//! governance work converges on a different shape: typed bounded
//! actions (arXiv:2612.11301), causally-linked event provenance
//! (arXiv:2612.07772 Plasmod), claim leases (arXiv:2612.16914
//! StackEvolve), and presence/propagation/execution as distinct,
//! separately-metered phases (arXiv:2612.04649). This module is that
//! shape at shell scale:
//!
//! - Every spawn funnel (external exec, internal pipeline stage,
//!   shell-wrap respawn, suggestion-hook lookup, ENOEXEC in-process
//!   re-entry) must first obtain a LEASE via [`admit`].
//! - A lease carries a lineage token: depth + a hash chain of the
//!   causal parent events. The token travels in the child env
//!   (FORKLESS_GOV_TOKEN) — depth counters alone are deprecated.
//! - Admission denies on: depth cap per budget class, causal CYCLE
//!   (the same (kind, image) event repeating in the ancestor chain —
//!   the signature of both the 228-deep fluxling self-spawn and the
//!   `"$0"` in-process recursion), or pacemaker budget exhaustion.
//! - Phases are metered separately: a request that is present but
//!   never propagated, or propagated but never executed, is visible
//!   in [`stats`] — execution without propagation is impossible by
//!   construction (the lease is the only path to spawn).
//! - The governor optionally appends every event as one JSON line to
//!   FORKLESS_GOV_LEDGER (the swarm-visible heartbeat: tail it from
//!   squawk/rig tooling; counts are the pacemaker's public face).
//!
//! The governor never kills. Reaping by recorded lease lineage is the
//! operator/host's job; the governor's job is to make unbounded
//! multiplication unrepresentable.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Lineage token env carried into every spawned child. Format:
/// `v1:<depth>:<head-event-hash-hex>:<ancestor-hash-csv-u64>`
/// (ancestor hashes, most-recent last, capped at [`CHAIN_CAP`]).
pub const GOV_TOKEN_ENV: &str = "FORKLESS_GOV_TOKEN";
/// Legacy depth envs (kept readable for mixed-version lineages during
/// the mutation window; governor-issued tokens supersede them).
pub const LEGACY_HOOK_DEPTH_ENV: &str = "FORKLESS_FLUXLING_HOOK_DEPTH";
pub const LEGACY_WRAP_DEPTH_ENV: &str = "FORKLESS_SCRIPT_WRAP_DEPTH";
/// Optional JSONL causal-event ledger path (swarm heartbeat surface).
pub const GOV_LEDGER_ENV: &str = "FORKLESS_GOV_LEDGER";

/// Ancestor hashes retained in the token chain.
const CHAIN_CAP: usize = 8;
/// Hard lineage depth ceiling for re-entry classes (matches the
/// incumbent wrap cap; budget classes may lower it).
const HARD_DEPTH_CAP: usize = 8;

/// What is being spawned. Each funnel declares its class; classes
/// carry different depth caps and pacemaker weights.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpawnKind {
    /// A normal external command.
    External,
    /// An internal pipeline stage (the shell re-entered as a filter).
    InternalStage,
    /// Shell-script respawn through a shell processor (wrap path).
    ShellWrap,
    /// Suggestion-hook broker lookup (fluxling).
    HookLookup,
    /// ENOEXEC in-process re-entry as a fresh shell (same pid!).
    EnoexecReentry,
}

impl SpawnKind {
    pub fn as_str(self) -> &'static str {
        match self {
            SpawnKind::External => "external",
            SpawnKind::InternalStage => "internal-stage",
            SpawnKind::ShellWrap => "shell-wrap",
            SpawnKind::HookLookup => "hook-lookup",
            SpawnKind::EnoexecReentry => "enoexec-reentry",
        }
    }
    /// Depth ceiling for this class (lineage depth of the child).
    fn depth_cap(self) -> usize {
        match self {
            // The hook may never chain: parent lookup -> child is the
            // whole legitimate shape (the 228-chain was depth 228).
            SpawnKind::HookLookup => 1,
            // In-process re-entry: a script may legitimately be run by
            // an ENOEXEC shell which itself ENOEXECs a nested script
            // once or twice; self-recursion repeats the image and is
            // caught as a cycle long before the cap.
            SpawnKind::EnoexecReentry => 4,
            SpawnKind::ShellWrap => HARD_DEPTH_CAP,
            SpawnKind::External | SpawnKind::InternalStage => HARD_DEPTH_CAP,
        }
    }
    /// Pacemaker weight (spawn tokens consumed per admission).
    fn weight(self) -> u64 {
        match self {
            SpawnKind::HookLookup => 4,
            SpawnKind::EnoexecReentry => 2,
            SpawnKind::ShellWrap | SpawnKind::InternalStage => 2,
            SpawnKind::External => 1,
        }
    }
    /// Re-entry classes participate in cycle detection (same image
    /// repeating in the ancestor chain = self-spawn signature).
    fn cycle_checked(self) -> bool {
        matches!(
            self,
            SpawnKind::HookLookup
                | SpawnKind::ShellWrap
                | SpawnKind::EnoexecReentry
                | SpawnKind::InternalStage
        )
    }
}

/// Who produced a spawn's output bytes — the CR-compensation key
/// (O8-S2). Compensation is a property of the PRODUCER, not of the
/// platform: a Windows-native `.exe` writes through CRT text mode
/// (`\n` arrives as `\r\n`, so the `\r` of a CRLF pair is translation
/// noise — GNU subst.c:6788-6797 `__MSYS__` pop, niubash #120), while
/// forkless's own children and scripts are LF-canonical already, so
/// every CR in their output is data (GNU subst.c:6775 strips trailing
/// `'\n'` only; subst.c:7143 `command_substitute`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProducerClass {
    /// An external native image (`.exe`): CRLF-pair compensation applies.
    Native,
    /// Forkless itself re-entered (internal pipeline stage, hook, or a
    /// respawn of this very binary): output verbatim. Default when no
    /// spawn has been admitted yet on this thread.
    #[default]
    ForklessChild,
    /// A script run by a shell (wrap / ENOEXEC re-entry / non-`.exe`
    /// external image): output verbatim.
    Script,
}

fn image_basename(image: &str) -> &str {
    image.rsplit(['/', '\\']).next().unwrap_or(image)
}

/// Strip a trailing `.exe` (any case) with zero index slicing:
/// walk the last four chars and `split_at` the byte boundary
/// (ASCII suffix ⇒ the split point is always a char boundary).
fn strip_exe_suffix_ci(base: &str) -> Option<&str> {
    let mut back = base.chars().rev();
    let last: Vec<char> = back.by_ref().take(4).collect();
    if last.len() < 4 {
        return None;
    }
    let mut want = ".exe".chars().rev();
    if last
        .iter()
        .zip(want.by_ref())
        .all(|(got, want)| got.eq_ignore_ascii_case(&want))
    {
        let (head, _tail) = base.split_at(base.len() - 4);
        Some(head)
    } else {
        None
    }
}

fn image_is_native_exe(image: &str) -> bool {
    strip_exe_suffix_ci(image_basename(image)).is_some()
}

fn image_stem(image: &str) -> &str {
    let base = image_basename(image);
    strip_exe_suffix_ci(base).unwrap_or(base)
}

impl ProducerClass {
    /// Classify a spawn about to be admitted, resolving forkless's own
    /// image against the running binary.
    pub fn for_spawn(kind: SpawnKind, image: &str) -> Self {
        let self_image = std::env::current_exe()
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()));
        Self::for_spawn_with_self(kind, image, self_image.as_deref())
    }

    /// Pure classification core (`self_image` = this binary's file name,
    /// when known): internal stages and hook lookups are forkless
    /// speaking to itself; shell-wrap/ENOEXEC spawns run scripts;
    /// an external spawn is Native iff its image is a `.exe` that is
    /// not forkless itself, and Script otherwise (verbatim is the safe
    /// default — compensation must never eat data on a guess).
    pub fn for_spawn_with_self(kind: SpawnKind, image: &str, self_image: Option<&str>) -> Self {
        match kind {
            SpawnKind::InternalStage | SpawnKind::HookLookup => ProducerClass::ForklessChild,
            SpawnKind::ShellWrap | SpawnKind::EnoexecReentry => ProducerClass::Script,
            SpawnKind::External => {
                let is_self = self_image
                    .is_some_and(|s| image_stem(image).eq_ignore_ascii_case(image_stem(s)));
                if is_self {
                    ProducerClass::ForklessChild
                } else if image_is_native_exe(image) {
                    ProducerClass::Native
                } else {
                    ProducerClass::Script
                }
            }
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            ProducerClass::Native => "native",
            ProducerClass::ForklessChild => "forkless-child",
            ProducerClass::Script => "script",
        }
    }

    /// The `__MSYS__` CRLF-pair pop (subst.c:6788-6797) applies only
    /// to Native producers, and only on Windows — off Windows there is
    /// no CRT text-mode translation to compensate, so even a Native
    /// producer's CR is data (GNU baseline, subst.c:6775).
    pub fn compensates_crlf_pair(self) -> bool {
        matches!(self, ProducerClass::Native) && cfg!(windows)
    }
}

/// The producer class of the most recently admitted spawn on this
/// thread (the synchronous executor's last-spawned producer), or the
/// verbatim default ([`ProducerClass::ForklessChild`]) when nothing
/// has been admitted yet. Capture/read trims consult this when a call
/// site has no lease in hand; the lease itself remains the record.
pub fn current_producer_class() -> ProducerClass {
    GOVERNOR
        .try_with(|g| {
            g.try_borrow()
                .ok()
                .and_then(|b| b.last_producer)
                .unwrap_or_default()
        })
        .unwrap_or_default()
}

/// Stamp an in-process producer (builtin / substitution-child output
/// produced without a spawn lease) as this thread's current producer.
pub fn note_producer_class(producer: ProducerClass) {
    let _ = GOVERNOR.try_with(|g| {
        if let Ok(mut b) = g.try_borrow_mut() {
            b.last_producer = Some(producer);
        }
    });
}

/// Why an admission was refused. Typed, never a bare string: callers
/// render it, the swarm ledger records it verbatim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DenyReason {
    /// Internal admission failure (thread-local re-entry). Fail-closed:
    /// the spawn is denied, never permitted-on-error.
    Internal,
    /// Causal cycle: (kind, image) already an ancestor event.
    Cycle { kind: &'static str, image: String },
    /// Lineage depth would exceed the class cap.
    DepthCap {
        kind: &'static str,
        depth: usize,
        cap: usize,
    },
    /// Pacemaker token bucket empty (swarm-wide spawn-rate shaping).
    BudgetExhausted { kind: &'static str },
    /// Epoch-fenced lane lease stale (squawk LeaseStore shape,
    /// token-walked from drill_leasestore_epoch.py: claim epoch=1,
    /// recover bumps to 2, stale-epoch writes refused
    /// LEASE_STALE_EPOCH): the admitting lane's epoch was superseded
    /// by a newer claim, so this spawn belongs to a fenced-off
    /// generation. Terminal — the lane must re-claim and replan.
    StaleEpoch {
        lane: String,
        epoch: u64,
        current: u64,
    },
    /// Governor disabled by FORKLESS_NO_GOVERNOR (escape hatch for
    /// embedders; the env is read once, deliberately — a child cannot
    /// toggle its own governor mid-lineage by editing its env copy
    /// after first admission... it CAN, which is why this is an
    /// embedder opt-out, not a runtime control).
    Disabled,
    /// Proof-carrying divergence (B1): the presented parent lineage
    /// and the live in-process stack lineage disagree at equal depth
    /// (same depth, different causal head) — forged token or
    /// shared-evidence split. Terminal.
    LineageDivergence { kind: &'static str },
}

impl DenyReason {
    pub fn as_str(&self) -> &'static str {
        match self {
            DenyReason::Cycle { .. } => "cycle",
            DenyReason::DepthCap { .. } => "depth-cap",
            DenyReason::BudgetExhausted { .. } => "budget-exhausted",
            DenyReason::Disabled => "disabled",
            DenyReason::LineageDivergence { .. } => "lineage-divergence",
            DenyReason::Internal => "internal",
            DenyReason::StaleEpoch { .. } => "stale-epoch",
        }
    }

    /// CUT-4 proof-carrying deny: the minimal portable counter-proof
    /// a third party needs to re-verify this denial without the
    /// live governor. Ledger lines carry it as `"proof"`; auditors
    /// (and CUT-7 replay) consume it directly. Site-rich proofs
    /// (hashes, heads) are appended at the emit sites.
    pub fn proof(&self) -> String {
        match self {
            DenyReason::Cycle { kind, image } => {
                format!("cycle:{kind}:img#{:x}", image_hash(image))
            }
            DenyReason::DepthCap { kind, depth, cap } => {
                format!("depth:{depth}>=cap:{cap}:{kind}")
            }
            DenyReason::BudgetExhausted { kind } => format!("bucket:empty:{kind}"),
            DenyReason::Disabled => "disabled:env".to_string(),
            DenyReason::LineageDivergence { kind } => format!("head-mismatch:{kind}"),
            DenyReason::Internal => "internal:reentry".to_string(),
            DenyReason::StaleEpoch {
                lane,
                epoch,
                current,
            } => format!("epoch:{epoch}!=current:{current}:{lane}"),
        }
    }
}

/// Three-valued admission verdict (M1, 2026-12-13 mutation after
/// SecureGARD arXiv:2611.06682): binary allow/deny is the 2008 shape.
/// `Waiting` names a recoverable obligation (pacemaker refill) the
/// caller may bounded-replan against without any authorization
/// expansion; `Forbidden` is terminal. `admit()` remains as the
/// compat wrapper mapping Waiting→`DenyReason::BudgetExhausted`.
#[derive(Debug, Clone)]
pub enum AdmitVerdict {
    Ready(Lease),
    Waiting {
        kind: &'static str,
        retry_after_ms: u64,
        obligation: &'static str,
    },
    Forbidden(DenyReason),
}

/// A granted spawn lease. The child's lineage token is
/// `lease.token()`; event hash chains every admission to its causal
/// parent (Plasmod-shaped: events, not counters).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lease {
    pub seq: u64,
    pub kind: SpawnKind,
    pub image: String,
    /// Output-producer class for this spawn (O8-S2, derived from
    /// kind+image at admission): Native producers get CRLF-pair
    /// compensation at capture/read boundaries; forkless-child and
    /// script output is verbatim.
    pub producer: ProducerClass,
    pub depth: usize,
    pub event_hash: u64,
    /// Lane epoch this lease was admitted under (G1 epoch fencing):
    /// `Some((lane, epoch))` via `admit_with_lane`, `None` for plain
    /// `admit` callers. A descendant presenting a superseded epoch is
    /// fenced at its next lane admission (StaleEpoch), mirroring the
    /// squawk lease drill (stale alice epoch=1 refused after bob's
    /// recover to epoch=2).
    pub lane_epoch: Option<(String, u64)>,
    /// CUT-10 inherited pacemaker obligation: deficit observed at
    /// an upstream Waiting, carried down the lineage. In-process
    /// stack lineages only (v1 token carries no debt field).
    pub debt: u64,
    ancestors: Vec<u64>,
    ancestor_images: Vec<String>,
}

fn image_hash(image: &str) -> u64 {
    fnv1a(image.as_bytes(), 0x9e37_79b9_7f4a_7c15)
}

/// True when `image` is this process's own executable. InternalStage
/// spawns re-enter forkless by design (timeout self-dispatch, doctor
/// probes, pipeline stages), so the self image legitimately repeats
/// in ancestor chains — repetition there is architecture, not a
/// causal cycle. True loops still die at the depth cap.
fn is_self_image(image: &str) -> bool {
    let Ok(self_exe) = std::env::current_exe() else {
        return false;
    };
    let self_str = self_exe.to_string_lossy();
    image == self_str || (cfg!(windows) && image.eq_ignore_ascii_case(&self_str))
}

impl Lease {
    /// Token value for FORKLESS_GOV_TOKEN in the child env.
    /// `v1:<depth>:<head>:<eventhash.imagehash,eventhash.imagehash,...>`
    /// — image hashes let a descendant detect causal cycles
    /// (a->b->a) across process boundaries without a shared registry.
    pub fn token(&self) -> String {
        // Ancestor images arriving via parse_token are already
        // "#<imagehash>" placeholders (the raw string is lost across
        // the env boundary); re-hashing them would double-hash and
        // break cross-process cycle detection at hop 3 (O5/O10).
        fn ancestor_image_hash(i: &str) -> u64 {
            match i.strip_prefix('#').and_then(|n| n.parse::<u64>().ok()) {
                Some(v) => v,
                None => image_hash(i),
            }
        }
        let mut pairs: Vec<(u64, u64)> = self
            .ancestors
            .iter()
            .cloned()
            .zip(self.ancestor_images.iter().map(|i| ancestor_image_hash(i)))
            .collect();
        pairs.push((self.event_hash, image_hash(&self.image)));
        if pairs.len() > CHAIN_CAP {
            pairs.drain(..pairs.len() - CHAIN_CAP);
        }
        let csv = pairs
            .iter()
            .map(|(h, ih)| format!("{h}.{ih}"))
            .collect::<Vec<_>>()
            .join(",");
        format!("v1:{}:{}:{}", self.depth, self.event_hash, csv)
    }
    /// Legacy-compatible depth (old binaries in the chain read the
    /// depth envs; the governor writes both during the window).
    pub fn depth(&self) -> usize {
        self.depth
    }
}

/// Parsed lineage carried by an incoming token (ours or a legacy
/// env depth from a mixed-version ancestor).
#[derive(Debug, Clone, Default)]
pub struct Lineage {
    pub depth: usize,
    pub head_hash: u64,
    pub ancestors: Vec<u64>,
    pub ancestor_images: Vec<String>,
    /// CUT-10 obligation inherited from the parent lease (0 for
    /// token-parsed lineages in v1 — debt is stack-local).
    pub debt: u64,
    /// G1 epoch inherited from the parent lease (stack lineages only;
    /// v1 env tokens carry no lane field). Plain `admit()` descendants
    /// of a lane lease inherit fencing through this field — hop-2+
    /// spawns cannot shed a superseded epoch by switching entry point.
    pub lane_epoch: Option<(String, u64)>,
}

fn fnv1a(bytes: &[u8], mut hash: u64) -> u64 {
    const PRIME: u64 = 0x100_0000_01b3;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(PRIME);
    }
    hash
}

fn event_hash(parent_hash: u64, kind: SpawnKind, image: &str, seq: u64) -> u64 {
    let mut h = fnv1a(b"forkless-gov-v1", 0xcbf2_9ce4_8422_2325);
    h = fnv1a(&parent_hash.to_le_bytes(), h);
    h = fnv1a(kind.as_str().as_bytes(), h);
    h = fnv1a(image.as_bytes(), h);
    fnv1a(&seq.to_le_bytes(), h)
}

/// Push a lease as the live in-process parent (ENOEXEC re-entry).
pub fn push_current(lease: Lease) {
    let _ = with_governor(|g| g.stack.push(lease));
}

/// Pop the live in-process parent after re-entry completes.
pub fn pop_current() {
    let _ = with_governor(|g| {
        g.stack.pop();
    });
}

/// RAII pop: bind beside a `push_current` at a choke point whose
/// body has many return paths; drop restores the parent lineage.
pub struct LineagePopGuard;
impl Drop for LineagePopGuard {
    fn drop(&mut self) {
        pop_current();
    }
}
pub fn pop_guard() -> LineagePopGuard {
    LineagePopGuard
}

fn stack_lineage() -> Option<Lineage> {
    with_governor(|g| {
        g.stack.last().map(|top| {
            let mut ancestors = top.ancestors.clone();
            ancestors.push(top.event_hash);
            let mut ancestor_images = top.ancestor_images.clone();
            ancestor_images.push(top.image.clone());
            Lineage {
                depth: top.depth,
                head_hash: top.event_hash,
                ancestors,
                ancestor_images,
                debt: top.debt,
                lane_epoch: top.lane_epoch.clone(),
            }
        })
    })
    .flatten()
}

/// Read the current process lineage: in-process stack first (live
/// re-entry chain), governor token env second, legacy depth envs as
/// a compat floor.
pub fn current_lineage() -> Lineage {
    if let Some(lin) = stack_lineage() {
        return lin;
    }
    if let Ok(token) = std::env::var(GOV_TOKEN_ENV) {
        if let Some(lin) = parse_token(&token) {
            return lin;
        }
    }
    let legacy = [LEGACY_HOOK_DEPTH_ENV, LEGACY_WRAP_DEPTH_ENV]
        .iter()
        .filter_map(|k| std::env::var(k).ok())
        .filter_map(|v| v.trim().parse::<usize>().ok())
        .max()
        .unwrap_or(0);
    Lineage {
        depth: legacy,
        ..Lineage::default()
    }
}

pub fn parse_token(token: &str) -> Option<Lineage> {
    let mut it = token.splitn(4, ':');
    if it.next()? != "v1" {
        return None;
    }
    let depth: usize = it.next()?.parse().ok()?;
    let head_hash: u64 = it.next()?.parse().ok()?;
    let csv = it.next().unwrap_or("");
    let mut ancestors: Vec<u64> = Vec::new();
    let mut ancestor_images: Vec<String> = Vec::new();
    if !csv.is_empty() {
        for entry in csv.split(',') {
            // v1 pair form `eventhash.imagehash`; bare hash (legacy
            // intra-window tokens) keeps the hash, image unknown.
            if let Some((h, ih)) = entry.split_once('.') {
                if let (Ok(hv), Ok(ihv)) = (h.parse::<u64>(), ih.parse::<u64>()) {
                    ancestors.push(hv);
                    ancestor_images.push(format!("#{ihv}"));
                }
            } else if let Ok(hv) = entry.parse::<u64>() {
                ancestors.push(hv);
            }
        }
    }
    Some(Lineage {
        depth,
        head_hash,
        ancestors,
        ancestor_images,
        debt: 0,
        // v1 env tokens carry no lane field: cross-process descendants
        // re-fence only via explicit admit_with_lane (documented limit).
        lane_epoch: None,
    })
}

/// Which side of a hedge won commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HedgeWinner {
    Primary,
    Fallback,
}

impl HedgeWinner {
    pub fn as_str(self) -> &'static str {
        match self {
            HedgeWinner::Primary => "primary",
            HedgeWinner::Fallback => "fallback",
        }
    }
}

/// Why a hedge commit was refused. Typed like `DenyReason`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HedgeCommitError {
    /// No hedge with this id (never admitted, or test reset).
    UnknownHedge { id: u64 },
    /// Hedge already committed (first-valid-wins is terminal;
    /// fluxling losers abort, they do not re-decide).
    AlreadyCommitted { id: u64, winner: HedgeWinner },
    /// Winner side has no lease (e.g. commit Primary when the
    /// primary admission was Waiting and only the fallback was
    /// pre-propagated).
    NoLeaseOnSide { id: u64, winner: HedgeWinner },
    /// Fallback commit needs bucket tokens it does not have yet;
    /// the hedge stays open and the caller may retry after the
    /// refill hint (bounded replan, no authorization expansion).
    Waiting { id: u64, retry_after_ms: u64 },
    /// Governor unavailable on this thread (fail-closed).
    Internal,
}

#[derive(Debug, Clone)]
struct HedgeRecord {
    lane: String,
    epoch: u64,
    kind: SpawnKind,
    primary: Option<Lease>,
    fallback: Option<Lease>,
    committed: Option<HedgeWinner>,
}

/// A speculative hedged admission (GMAX): the primary lease is
/// charged and ready now; the fallback lease is PRE-PROPAGATED
/// (depth/cycle checked, token minted) but uncharged and
/// unexecuted until `hedge_commit(Fallback)`. Mirrors the
/// fluxling hedge contract (fluxling_model_new.ts:5-10,71-103):
/// healthy primary costs exactly one completion; slow/dead
/// primary is bounded by the backup already in flight; first
/// valid completion wins and losers abort. `primary` is `None`
/// when its admission was `Waiting` (budget) — the fallback is
/// still pre-propagated so failover needs no second admission
/// round-trip.
#[derive(Debug, Clone)]
pub struct HedgeLease {
    pub id: u64,
    pub lane: String,
    pub epoch: u64,
    pub primary: Option<Lease>,
    pub fallback: Option<Lease>,
}

#[derive(Debug)]
pub struct Governor {
    seq: u64,
    present: std::collections::HashSet<(u64, u64)>,
    requested: u64,
    propagated: u64,
    executed: u64,
    denied_cycle: u64,
    denied_depth: u64,
    denied_budget: u64,
    denied_stale_epoch: u64,
    /// Current epoch per lane (G1 fencing registry; squawk
    /// LeaseStore claims shape). Bumped only by `claim_lane`.
    lane_epochs: HashMap<String, u64>,
    /// Open/committed hedge records by hedge id (GMAX layer).
    hedges: HashMap<u64, HedgeRecord>,
    /// Hedge id allocator (separate from lease seq space).
    hedge_seq: u64,
    images_by_hash: HashMap<u64, String>,
    bucket_tokens: i64,
    bucket_last_ms: u64,
    /// Test-only freeze (see `freeze_budget_exhausted_for_test`):
    /// when set, the pacemaker never refills, so a budget deny in a
    /// test is deterministic instead of racing the refill rate.
    /// Always false outside tests.
    bucket_frozen: bool,
    /// Producer class of the most recently admitted spawn (O8-S2);
    /// `None` until the first admission on this thread.
    last_producer: Option<ProducerClass>,
    /// Live in-process lineage stack (ENOEXEC re-entry chain).
    stack: Vec<Lease>,
    /// B2 bandit stats per SpawnKind index: (scans, hits) of the
    /// expensive ancestor-image scan. Script-producer kinds are
    /// seeded (64,64) — their prior says the scan always pays.
    scan_stats: [(u64, u64); 5],
    /// CUT-3 waiting-market escrow: donated execution credit,
    /// spendable against pacemaker deficits (market-clear).
    escrow_tokens: u64,
    /// Total escrow ever credited (donation double-spend guard:
    /// credit is capped by executed spawns minus prior donations).
    escrow_credited: u64,
    /// CUT-10: deficit from the most recent Waiting verdict;
    /// consumed by the next Ready lease as inherited debt.
    last_deficit: u64,
    /// CUT-6 reputation: executed-history per image (+2 per
    /// executed lease). Images below 3 stay probationary-shallow.
    image_rep: HashMap<String, u64>,
}

impl Default for Governor {
    fn default() -> Self {
        Governor {
            seq: 0,
            present: std::collections::HashSet::new(),
            requested: 0,
            propagated: 0,
            executed: 0,
            denied_cycle: 0,
            denied_depth: 0,
            denied_budget: 0,
            denied_stale_epoch: 0,
            lane_epochs: HashMap::new(),
            hedges: HashMap::new(),
            hedge_seq: 0,
            images_by_hash: HashMap::new(),
            bucket_tokens: BUCKET_CAPACITY,
            bucket_last_ms: 0,
            bucket_frozen: false,
            last_producer: None,
            stack: Vec::new(),
            // Index order: External, InternalStage, ShellWrap,
            // HookLookup, EnoexecReentry. ShellWrap/EnoexecReentry
            // are Script producers — seeded always-scan priors.
            scan_stats: [(0, 0), (0, 0), (64, 64), (0, 0), (64, 64)],
            escrow_tokens: 0,
            escrow_credited: 0,
            last_deficit: 0,
            image_rep: HashMap::new(),
        }
    }
}

thread_local! {
    /// The process governor. Lock-free by doctrine (forkless
    /// deprecates lock-based coordination): one Governor per thread
    /// behind a RefCell — shell execution is single-threaded per
    /// executor, admissions never re-enter the governor, and the
    /// swarm-wide bucket is a phase-2 daemon concern, not a lock.
    /// Per-thread storage also isolates parallel unit tests without
    /// any serialization lock.
    static GOVERNOR: std::cell::RefCell<Governor> =
        std::cell::RefCell::new(Governor::default());
}

/// Fail-closed governor access (O14 maximal refactor): re-entry or
/// thread-local teardown yields `None` — never a panic. Callers map
/// `None` to their safe default: fire-and-forget ops skip, lineage
/// falls back to env token, stats read zeros. `admit` layers its
/// typed `DenyReason::Internal` on top of this same primitive.
fn with_governor<R>(f: impl FnOnce(&mut Governor) -> R) -> Option<R> {
    GOVERNOR
        .try_with(|g| g.try_borrow_mut().ok().map(|mut guard| f(&mut guard)))
        .ok()
        .flatten()
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Pacemaker parameters: burst + sustained rate across ALL classes in
/// this process lineage (the swarm daemon phase-2 makes the bucket
/// host-wide; in-process is the honest slice-1 shape).
const BUCKET_CAPACITY: i64 = 256;
const BUCKET_REFILL_PER_SEC: i64 = 64;

/// Pacemaker charge: `Ok(())` spent, `Err(deficit)` = tokens short.
/// The deficit feeds `AdmitVerdict::Waiting` retry hints (M1).
fn pacemaker_try(st: &mut Governor, weight: u64) -> Result<(), u64> {
    let now = now_ms();
    if st.bucket_last_ms == 0 {
        st.bucket_tokens = BUCKET_CAPACITY;
        st.bucket_last_ms = now;
    }
    let elapsed_ms = now.saturating_sub(st.bucket_last_ms);
    if !st.bucket_frozen && elapsed_ms > 0 {
        let refill = (elapsed_ms as i64 * BUCKET_REFILL_PER_SEC) / 1000;
        if refill > 0 {
            st.bucket_tokens = (st.bucket_tokens + refill).min(BUCKET_CAPACITY);
            st.bucket_last_ms = now;
        }
    }
    if st.bucket_tokens >= weight as i64 {
        st.bucket_tokens -= weight as i64;
        Ok(())
    } else {
        let deficit = (weight as i64 - st.bucket_tokens).max(0) as u64;
        // CUT-3 waiting-market: escrowed execution credit clears
        // the deficit (market-clear) without widening any bound.
        if deficit > 0 && st.escrow_tokens >= deficit {
            st.escrow_tokens -= deficit;
            st.bucket_tokens = 0;
            ledger_append(&format!(
                "{{\"event\":\"market-clear\",\"kind\":\"escrow\",\"tokens\":{deficit}}}"
            ));
            return Ok(());
        }
        Err(deficit)
    }
}

fn pacemaker_admit(st: &mut Governor, weight: u64) -> bool {
    pacemaker_try(st, weight).is_ok()
}

fn kind_index(kind: SpawnKind) -> usize {
    match kind {
        SpawnKind::External => 0,
        SpawnKind::InternalStage => 1,
        SpawnKind::ShellWrap => 2,
        SpawnKind::HookLookup => 3,
        SpawnKind::EnoexecReentry => 4,
    }
}

/// B2 adaptive verification (bandit): scan while exploring (first
/// 64 admissions per kind), then exploit only when measured scan
/// yield is at least 1/16 — checks ranked by expected error
/// reduction from observed outcomes, not by a static class list
/// (arXiv:2611.28173). Script kinds carry seeded always-scan
/// priors in `Governor::default`.
fn scan_decision(st: &Governor, kind: SpawnKind) -> bool {
    let (scans, hits) = st.scan_stats[kind_index(kind)];
    scans < 64 || hits.saturating_mul(16) >= scans
}

fn scan_record(st: &mut Governor, kind: SpawnKind, hit: bool) {
    let slot = &mut st.scan_stats[kind_index(kind)];
    slot.0 += 1;
    if hit {
        slot.1 += 1;
    }
}

/// Milliseconds until `deficit` tokens refill at the sustained rate
/// (ceil). The Waiting obligation's replan hint (SecureGARD shape:
/// recoverable obligation, bounded replan, no boundary expansion).
fn retry_after_ms(deficit: u64) -> u64 {
    let rate = BUCKET_REFILL_PER_SEC as u64;
    (deficit * 1000 + rate - 1) / rate
}

fn ledger_append(line: &str) {
    if let Ok(path) = std::env::var(GOV_LEDGER_ENV) {
        if !path.is_empty() {
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
            {
                let _ = writeln!(f, "{line}");
            }
        }
    }
}

/// M2 dead-letter quarantine: on a terminal deny (Forbidden, never
/// Waiting), capture the denied spawn as a replayable artifact JSON
/// under FORKLESS_GOV_QUARANTINE (one file per deny: pid-requested-
/// reason). The chaos battery (N8) replays these artifacts under
/// fresh epochs to prove fencing still holds on real deny shapes
/// instead of synthetic cases. No-op when the env is unset/empty.
fn quarantine_deny(
    st: &mut Governor,
    kind: SpawnKind,
    image: Option<&str>,
    reason: &str,
    depth: usize,
) {
    let Ok(dir) = std::env::var("FORKLESS_GOV_QUARANTINE") else {
        return;
    };
    if dir.is_empty() {
        return;
    }
    let name = format!("{}-{}-{}.json", std::process::id(), st.requested, reason);
    let body = format!(
        "{{\"kind\":\"{}\",\"image\":\"{}\",\"reason\":\"{}\",\"depth\":{},\"seq\":{},\"ts_ms\":{}}}",
        kind.as_str(),
        image.unwrap_or("").replace('\\', "\\\\").replace('"', "\\\""),
        reason,
        depth,
        st.seq,
        now_ms()
    );
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(std::path::Path::new(&dir).join(name), body);
}

fn governor_disabled() -> bool {
    std::env::var_os("FORKLESS_NO_GOVERNOR").is_some()
}

/// Phase 1+2 admission: record presence, propagate (or deny) a lease
/// for spawning `image` of `kind` under `parent` lineage. On success
/// the caller MUST set the child env from the lease (`token()` plus
/// the legacy depth env for the compat window) and call
/// [`mark_executed`] once the child actually exists (spawn succeeded
/// or in-process re-entry begins) — execution without propagation is
/// unrepresentable because there is no other admission path.
///
/// Fail-closed (2026-12-13 mutation): `RefCell` re-entry — the one
/// internal error this thread-local state can produce — returns
/// `DenyReason::Internal` instead of panicking or permitting. A spawn
/// whose admission cannot be *recorded* must not happen: denial is the
/// observable contract, never a silent permit. The disabled governor
/// (`FORKLESS_NO_GOVERNOR`) is the embedder's explicit opt-out: presence
/// is still counted, but re-entry classes deny `Disabled` while plain
/// External spawns fall through to the pacemaker-only path in
/// `admit_inner` (rate shaping survives; lineage accounting does not).
pub fn admit_verdict(kind: SpawnKind, image: &str, parent: &Lineage) -> AdmitVerdict {
    // Fail-closed on re-entry (O14): try_borrow_mut, never panic —
    // a spawn whose admission cannot be recorded must not happen.
    match GOVERNOR.try_with(|g| match g.try_borrow_mut() {
        Ok(mut guard) => admit_inner_verdict(&mut guard, kind, image, parent, None),
        Err(_) => AdmitVerdict::Forbidden(DenyReason::Internal),
    }) {
        Ok(verdict) => verdict,
        Err(_) => AdmitVerdict::Forbidden(DenyReason::Internal),
    }
}

/// Compat wrapper: `Ready`→`Ok`, `Waiting`→`Err(BudgetExhausted)`,
/// `Forbidden(r)`→`Err(r)`. New choke points should consume
/// [`admit_verdict`] directly and bounded-replan on `Waiting`.
pub fn admit(kind: SpawnKind, image: &str, parent: &Lineage) -> Result<Lease, DenyReason> {
    match admit_verdict(kind, image, parent) {
        AdmitVerdict::Ready(lease) => Ok(lease),
        AdmitVerdict::Waiting { kind, .. } => Err(DenyReason::BudgetExhausted { kind }),
        AdmitVerdict::Forbidden(reason) => Err(reason),
    }
}

/// G1 lane claim (squawk LeaseStore shape, drill_leasestore_epoch.py
/// lines 25-47): first claim of a lane mints epoch 1
/// (`lease.claimed`); every later claim supersedes the previous
/// holder and bumps the epoch (`lease.recovered`) — the fencing
/// event that makes the old epoch's leases stale. Returns the new
/// epoch. Fail-closed: re-entry/unavailable governor returns 0,
/// which no admission will ever match (`admit_with_lane` denies).
pub fn claim_lane(lane: &str) -> u64 {
    with_governor(|st| {
        let entry = st.lane_epochs.entry(lane.to_string()).or_insert(0);
        *entry += 1;
        let epoch = *entry;
        let event = if epoch == 1 {
            "lease.claimed"
        } else {
            "lease.recovered"
        };
        ledger_append(&format!(
            "{{\"event\":\"{}\",\"lane\":\"{}\",\"epoch\":{}}}",
            event,
            lane.replace('\\', "\\\\").replace('"', "\\\""),
            epoch
        ));
        epoch
    })
    .unwrap_or(0)
}

/// Current epoch for a lane, `None` if never claimed on this thread.
pub fn current_lane_epoch(lane: &str) -> Option<u64> {
    with_governor(|st| st.lane_epochs.get(lane).copied()).flatten()
}

/// Renew check (drill step 3/4): true iff `epoch` is still the
/// lane's current epoch. Stale holders get `false` — the caller
/// must re-claim (new epoch) and replan, never spawn under the old.
pub fn renew_lane(lane: &str, epoch: u64) -> bool {
    current_lane_epoch(lane) == Some(epoch)
}

/// Stale-epoch denial count (separate from the frozen `stats()`
/// tuple arity; swarm heartbeat readers poll this alongside).
pub fn stale_epoch_denials() -> u64 {
    with_governor(|st| st.denied_stale_epoch).unwrap_or(0)
}

/// Number of lanes with a claimed epoch on this thread (N10
/// `--governor` surface; swarm heartbeat readers poll alongside).
pub fn lane_count() -> usize {
    with_governor(|st| st.lane_epochs.len()).unwrap_or(0)
}

/// Shared epoch-fence check (G1/GMAX): `Err(StaleEpoch)` when
/// `epoch` is not the lane's current epoch (counted + ledgered
/// here so every lane admission path fences identically).
fn lane_fence(
    st: &mut Governor,
    lane: &str,
    epoch: u64,
    kind: SpawnKind,
) -> Result<(), DenyReason> {
    let current = st.lane_epochs.get(lane).copied();
    if current == Some(epoch) {
        return Ok(());
    }
    st.denied_stale_epoch += 1;
    let cur = current.unwrap_or(0);
    ledger_append(&format!(
        "{{\"event\":\"deny\",\"reason\":\"stale-epoch\",\"kind\":\"{}\",\"lane\":\"{}\",\"epoch\":{},\"current\":{},\"proof\":\"epoch:{}!=current:{}\"}}",
        kind.as_str(),
        lane.replace('\\', "\\\\").replace('"', "\\\""),
        epoch,
        cur,
        epoch,
        cur
    ));
    quarantine_deny(st, kind, None, "stale-epoch", 0);
    Err(DenyReason::StaleEpoch {
        lane: lane.to_string(),
        epoch,
        current: cur,
    })
}

/// Lane-admission (G1): like [`admit_verdict`], but the spawn must
/// present the lane's CURRENT epoch. A superseded epoch (a newer
/// `claim_lane` fenced this generation — the zombie-lane shape
/// behind the 228-deep self-spawn: lane superseded, old generation
/// keeps spawning) is refused `StaleEpoch` BEFORE any bucket/depth
/// accounting, mirroring LeaseStore's stale-write refusal. Granted
/// leases carry `lane_epoch` for causal stamping downstream.
pub fn admit_with_lane_verdict(
    kind: SpawnKind,
    image: &str,
    parent: &Lineage,
    lane: &str,
    epoch: u64,
) -> AdmitVerdict {
    match GOVERNOR.try_with(|g| match g.try_borrow_mut() {
        Ok(mut guard) => {
            if let Err(reason) = lane_fence(&mut guard, lane, epoch, kind) {
                return AdmitVerdict::Forbidden(reason);
            }
            admit_inner_verdict(
                &mut guard,
                kind,
                image,
                parent,
                Some((lane.to_string(), epoch)),
            )
        }
        Err(_) => AdmitVerdict::Forbidden(DenyReason::Internal),
    }) {
        Ok(verdict) => verdict,
        Err(_) => AdmitVerdict::Forbidden(DenyReason::Internal),
    }
}

/// Compat wrapper over [`admit_with_lane_verdict`] (same mapping as
/// [`admit`]).
pub fn admit_with_lane(
    kind: SpawnKind,
    image: &str,
    parent: &Lineage,
    lane: &str,
    epoch: u64,
) -> Result<Lease, DenyReason> {
    match admit_with_lane_verdict(kind, image, parent, lane, epoch) {
        AdmitVerdict::Ready(lease) => Ok(lease),
        AdmitVerdict::Waiting { kind, .. } => Err(DenyReason::BudgetExhausted { kind }),
        AdmitVerdict::Forbidden(reason) => Err(reason),
    }
}

/// GMAX hedged admission: fence-check the lane epoch, admit the
/// primary now (charged), and PRE-PROPAGATE the fallback
/// (uncharged, unexecuted) so failover is a commit, not a second
/// admission. Primary `Waiting` (budget) yields `primary: None`
/// with the fallback still pre-propagated — the fluxling shape:
/// fallbacks launch on primary failure instead of queueing behind
/// it. `Forbidden` on the primary aborts the hedge (typed deny).
/// Fail-closed `Internal` on governor re-entry, like `admit`.
pub fn hedge_admit(
    kind: SpawnKind,
    primary_image: &str,
    fallback_image: Option<&str>,
    parent: &Lineage,
    lane: &str,
    epoch: u64,
) -> Result<HedgeLease, DenyReason> {
    let result = GOVERNOR.try_with(|g| match g.try_borrow_mut() {
        Ok(mut guard) => {
            let st = &mut guard;
            lane_fence(st, lane, epoch, kind)?;
            let lane_epoch = Some((lane.to_string(), epoch));
            let primary = match admit_inner_verdict_charged(
                st,
                kind,
                primary_image,
                parent,
                lane_epoch.clone(),
                true,
            ) {
                AdmitVerdict::Ready(lease) => Some(lease),
                // Budget-Waiting primary: hedge survives on the
                // pre-propagated fallback alone (no queueing).
                AdmitVerdict::Waiting { .. } => None,
                AdmitVerdict::Forbidden(reason) => return Err(reason),
            };
            let fallback = fallback_image.and_then(|img| {
                match admit_inner_verdict_charged(
                    st,
                    kind,
                    img,
                    parent,
                    lane_epoch.clone(),
                    false,
                ) {
                    AdmitVerdict::Ready(lease) => Some(lease),
                    AdmitVerdict::Waiting { .. } => None,
                    AdmitVerdict::Forbidden(reason) => {
                        ledger_append(&format!(
                            "{{\"event\":\"hedge.fallback-denied\",\"reason\":\"{}\",\"kind\":\"{}\",\"lane\":\"{}\"}}",
                            reason.as_str(),
                            kind.as_str(),
                            lane.replace('\\', "\\\\").replace('"', "\\\"")
                        ));
                        None
                    }
                }
            });
            st.hedge_seq += 1;
            let id = st.hedge_seq;
            st.hedges.insert(
                id,
                HedgeRecord {
                    lane: lane.to_string(),
                    epoch,
                    kind,
                    primary: primary.clone(),
                    fallback: fallback.clone(),
                    committed: None,
                },
            );
            ledger_append(&format!(
                "{{\"event\":\"hedge.admitted\",\"id\":{},\"lane\":\"{}\",\"epoch\":{},\"primary_seq\":{},\"fallback_seq\":{}}}",
                id,
                lane.replace('\\', "\\\\").replace('"', "\\\""),
                epoch,
                primary.as_ref().map(|l| l.seq).unwrap_or(0),
                fallback.as_ref().map(|l| l.seq).unwrap_or(0)
            ));
            Ok(HedgeLease {
                id,
                lane: lane.to_string(),
                epoch,
                primary,
                fallback,
            })
        }
        Err(_) => Err(DenyReason::Internal),
    });
    match result {
        Ok(r) => r,
        Err(_) => Err(DenyReason::Internal),
    }
}

/// GMAX hedge commit: first valid completion wins. Marks the
/// winner executed (charging the bucket NOW if the fallback won —
/// the speculative path was free until it became real), then
/// fences the loser generation by bumping the lane epoch
/// (squawk recover shape): every later admission under the old
/// epoch — including the loser's — is `StaleEpoch`. Returns the
/// lane's new current epoch (the winner generation continues
/// under it). Double-commit is refused; the hedge is terminal.
pub fn hedge_commit(id: u64, winner: HedgeWinner) -> Result<u64, HedgeCommitError> {
    let result = GOVERNOR.try_with(|g| match g.try_borrow_mut() {
        Ok(mut guard) => {
            let st = &mut guard;
            let (lane, kind, primary, fallback, committed) = {
                let rec = st.hedges.get(&id).ok_or(HedgeCommitError::UnknownHedge { id })?;
                (
                    rec.lane.clone(),
                    rec.kind,
                    rec.primary.clone(),
                    rec.fallback.clone(),
                    rec.committed,
                )
            };
            if let Some(prev) = committed {
                return Err(HedgeCommitError::AlreadyCommitted { id, winner: prev });
            }
            let (winner_lease, loser_seq) = match winner {
                HedgeWinner::Primary => (
                    primary
                        .clone()
                        .ok_or(HedgeCommitError::NoLeaseOnSide { id, winner })?,
                    fallback.as_ref().map(|l| l.seq),
                ),
                HedgeWinner::Fallback => (
                    fallback
                        .clone()
                        .ok_or(HedgeCommitError::NoLeaseOnSide { id, winner })?,
                    primary.as_ref().map(|l| l.seq),
                ),
            };
            if winner == HedgeWinner::Fallback {
                if let Err(deficit) = pacemaker_try(st, kind.weight()) {
                    st.last_deficit = deficit;
                    return Err(HedgeCommitError::Waiting {
                        id,
                        retry_after_ms: retry_after_ms(deficit),
                    });
                }
            }
            mark_executed_inner(st, &winner_lease);
            if let Some(rec) = st.hedges.get_mut(&id) {
                rec.committed = Some(winner);
            }
            // Fence the loser generation (recover-bump), and record
            // the boundary in the same audit vocabulary as claims.
            let new_epoch = {
                let entry = st.lane_epochs.entry(lane.clone()).or_insert(0);
                *entry += 1;
                *entry
            };
            ledger_append(&format!(
                "{{\"event\":\"hedge.committed\",\"id\":{},\"winner\":\"{}\",\"lane\":\"{}\",\"epoch\":{},\"current\":{}}}",
                id,
                winner.as_str(),
                lane.replace('\\', "\\\\").replace('"', "\\\""),
                winner_lease
                    .lane_epoch
                    .as_ref()
                    .map(|(_, e)| *e)
                    .unwrap_or(0),
                new_epoch
            ));
            ledger_append(&format!(
                "{{\"event\":\"hedge.fenced\",\"id\":{},\"loser_seq\":{},\"lane\":\"{}\",\"current\":{}}}",
                id,
                loser_seq.unwrap_or(0),
                lane.replace('\\', "\\\\").replace('"', "\\\""),
                new_epoch
            ));
            Ok(new_epoch)
        }
        Err(_) => Err(HedgeCommitError::Internal),
    });
    match result {
        Ok(r) => r,
        Err(_) => Err(HedgeCommitError::Internal),
    }
}

fn admit_inner_verdict(
    st: &mut Governor,
    kind: SpawnKind,
    image: &str,
    parent: &Lineage,
    lane_epoch: Option<(String, u64)>,
) -> AdmitVerdict {
    admit_inner_verdict_charged(st, kind, image, parent, lane_epoch, true)
}

/// `charge=false` is the GMAX hedge fallback path: depth/cycle
/// checks and lease minting run, but the pacemaker is NOT charged
/// (the fallback is speculative — fluxling backups in flight cost
/// nothing unless they win). Commit charges via `pacemaker_try`.
fn admit_inner_verdict_charged(
    st: &mut Governor,
    kind: SpawnKind,
    image: &str,
    parent: &Lineage,
    lane_epoch: Option<(String, u64)>,
    charge: bool,
) -> AdmitVerdict {
    st.requested += 1;
    // Inherited epoch fence (G1 hop-2+): a plain `admit()` descendant
    // of a lane lease inherits its parent lineage's epoch and fences
    // identically — switching entry points cannot shed a superseded
    // generation. Explicit-param callers were fenced at their entry
    // point already (no double-count).
    let effective_lane_epoch = lane_epoch.clone().or_else(|| parent.lane_epoch.clone());
    if lane_epoch.is_none() {
        if let Some((lane, epoch)) = &effective_lane_epoch {
            if let Err(reason) = lane_fence(st, lane, *epoch, kind) {
                return AdmitVerdict::Forbidden(reason);
            }
        }
    }
    if governor_disabled() {
        if kind == SpawnKind::External {
            // Pacemaker-only path (embedder opt-out): plain external
            // spawns keep rate shaping; lineage accounting is off.
            if let Err(deficit) = pacemaker_try(st, kind.weight() + parent.debt.min(4)) {
                st.denied_budget += 1;
                st.last_deficit = deficit;
                let wait = retry_after_ms(deficit);
                ledger_append(&format!(
                    "{{\"event\":\"waiting\",\"obligation\":\"pacemaker-bucket\",\"kind\":\"{}\",\"retry_after_ms\":{},\"disabled\":true}}",
                    kind.as_str(), wait
                ));
                return AdmitVerdict::Waiting {
                    kind: kind.as_str(),
                    retry_after_ms: wait,
                    obligation: "pacemaker-bucket",
                };
            }
            st.seq += 1;
            let seq = st.seq;
            let hash = event_hash(parent.head_hash, kind, image, seq);
            st.images_by_hash.insert(hash, image.to_string());
            st.propagated += 1;
            let producer = ProducerClass::for_spawn(kind, image);
            st.last_producer = Some(producer);
            let debt = parent.debt + std::mem::take(&mut st.last_deficit);
            return AdmitVerdict::Ready(Lease {
                seq,
                kind,
                image: image.to_string(),
                producer,
                depth: parent.depth + 1,
                event_hash: hash,
                lane_epoch: effective_lane_epoch.clone(),
                debt,
                ancestors: parent.ancestors.clone(),
                ancestor_images: parent.ancestor_images.clone(),
            });
        }
        st.denied_budget += 1;
        ledger_append(&format!(
            "{{\"event\":\"deny\",\"reason\":\"disabled\",\"kind\":\"{}\",\"proof\":\"disabled:env\" }}",
            kind.as_str()
        ));
        return AdmitVerdict::Forbidden(DenyReason::Disabled);
    }
    let depth = parent.depth + 1;
    if depth > kind.depth_cap() {
        st.denied_depth += 1;
        ledger_append(&format!(
            "{{\"event\":\"deny\",\"reason\":\"depth-cap\",\"kind\":\"{}\",\"depth\":{},\"cap\":{},\"proof\":\"depth:{}>=cap:{}\"}}",
            kind.as_str(),
            depth,
            kind.depth_cap(),
            depth,
            kind.depth_cap()
        ));
        quarantine_deny(st, kind, Some(image), "depth-cap", depth);
        return AdmitVerdict::Forbidden(DenyReason::DepthCap {
            kind: kind.as_str(),
            depth,
            cap: kind.depth_cap(),
        });
    }
    // B1 proof-carrying lineage: when an in-process stack exists,
    // the presented parent lineage must agree with the stack top.
    // Same depth with a different causal head = forged token or
    // shared-evidence split (the 2611.28173 failure shape). Fresh
    // processes (empty stack) verify against the token alone.
    if let Some(top) = st.stack.last() {
        if parent.depth == top.depth
            && parent.head_hash != 0
            && top.event_hash != 0
            && parent.head_hash != top.event_hash
        {
            ledger_append(&format!(
                "{{\"event\":\"deny\",\"reason\":\"lineage-divergence\",\"kind\":\"{}\",\"depth\":{},\"proof\":\"stack:{:x}!=parent:{:x}\"}}",
                kind.as_str(),
                depth,
                top.event_hash,
                parent.head_hash
            ));
            return AdmitVerdict::Forbidden(DenyReason::LineageDivergence {
                kind: kind.as_str(),
            });
        }
    }
    if kind.cycle_checked() {
        // B2 adaptive verification: the cheap ancestor-hash registry
        // check always runs; the expensive formatted image-list scan
        // runs when the per-kind bandit says it pays (explore first
        // 64, then yield >= 1/16; Script kinds seeded always-scan).
        let mut ancestor_hashes: Vec<u64> = parent.ancestors.clone();
        if parent.head_hash != 0 {
            ancestor_hashes.push(parent.head_hash);
        }
        let this_image_hash = image_hash(image);
        let cheap_hit = ancestor_hashes
            .iter()
            .any(|h| st.images_by_hash.get(h).is_some_and(|img| img == image));
        let scan_runs = scan_decision(st, kind);
        let scan_hit = scan_runs
            && parent
                .ancestor_images
                .iter()
                .any(|img| img == image || img == &format!("#{this_image_hash}"));
        if scan_runs {
            scan_record(st, kind, scan_hit);
        }
        let is_cycle = cheap_hit || scan_hit;
        // Self-reentry exemption (doctor shape.nested 2026-12-14):
        // a leased doctor probe running `timeout 2 lsblk` admits
        // (InternalStage, self) under an ancestor (InternalStage,
        // self) — by-design re-entry, not a loop. Depth cap (8) and
        // pacemaker still bound genuine self-spawn loops; non-self
        // repeats (wrap alternation, "$0" recursion) still deny.
        let is_self_reentry =
            kind == SpawnKind::InternalStage && is_self_image(image);
        if is_cycle && !is_self_reentry {
            st.denied_cycle += 1;
            ledger_append(&format!(
                "{{\"event\":\"deny\",\"reason\":\"cycle\",\"kind\":\"{}\",\"image\":\"{}\",\"depth\":{},\"proof\":\"ancestor:img#{:x}\"}}",
                kind.as_str(),
                image.replace('\\', "\\\\").replace('"', "\\\""),
                depth,
                this_image_hash
            ));
            quarantine_deny(st, kind, Some(image), "cycle", depth);
            return AdmitVerdict::Forbidden(DenyReason::Cycle {
                kind: kind.as_str(),
                image: image.to_string(),
            });
        }
    }
    // CUT-6 reputation quarantine: an image with <3 executed
    // reputation stays at depth <= 3 (cycle denies above win
    // first). Deep + unproven is the born-dangerous shape; shallow
    // executions earn deep admission.
    let rep = st.image_rep.get(image).copied().unwrap_or(0);
    if rep < 3 && depth > 3 {
        st.denied_depth += 1;
        ledger_append(&format!(
            "{{\"event\":\"deny\",\"reason\":\"depth-cap\",\"kind\":\"probation\",\"depth\":{},\"cap\":3,\"proof\":\"probation:rep<3 depth>3\"}}",
            depth
        ));
        return AdmitVerdict::Forbidden(DenyReason::DepthCap {
            kind: "probation",
            depth,
            cap: 3,
        });
    }
    if charge {
        if let Err(deficit) = pacemaker_try(st, kind.weight() + parent.debt.min(4)) {
            st.denied_budget += 1;
            st.last_deficit = deficit;
            let wait = retry_after_ms(deficit);
            ledger_append(&format!(
                "{{\"event\":\"waiting\",\"obligation\":\"pacemaker-bucket\",\"kind\":\"{}\",\"retry_after_ms\":{}}}",
                kind.as_str(), wait
            ));
            return AdmitVerdict::Waiting {
                kind: kind.as_str(),
                retry_after_ms: wait,
                obligation: "pacemaker-bucket",
            };
        }
    }
    st.seq += 1;
    let seq = st.seq;
    let hash = event_hash(parent.head_hash, kind, image, seq);
    st.images_by_hash.insert(hash, image.to_string());
    st.propagated += 1;
    // Lease invariant: ancestors/ancestor_images are the PARENT chain
    // excluding self, aligned (event_hash,image) pairs; token()
    // appends the self pair. Both Lineage producers already include
    // the head (parse_token: head is the last csv entry;
    // stack_lineage: ancestors+top.hash with images+top.image), so
    // pushing head/self-image here duplicated the head and misaligned
    // token()'s zip — ancestor "#ih" placeholders got re-hashed and
    // cross-process a->b->a cycles escaped detection (O5).
    let mut ancestors = parent.ancestors.clone();
    let mut ancestor_images = parent.ancestor_images.clone();
    if ancestors.len() > CHAIN_CAP {
        ancestors.drain(..ancestors.len() - CHAIN_CAP);
    }
    if ancestor_images.len() > CHAIN_CAP {
        ancestor_images.drain(..ancestor_images.len() - CHAIN_CAP);
    }
    let producer = ProducerClass::for_spawn(kind, image);
    st.last_producer = Some(producer);
    ledger_append(&format!(
        "{{\"event\":\"lease\",\"seq\":{},\"kind\":\"{}\",\"image\":\"{}\",\"producer\":\"{}\",\"depth\":{},\"hash\":{}}}",
        seq,
        kind.as_str(),
        image.replace('\\', "\\\\").replace('"', "\\\""),
        producer.as_str(),
        depth,
        hash
    ));
    let debt = parent.debt + std::mem::take(&mut st.last_deficit);
    AdmitVerdict::Ready(Lease {
        seq,
        kind,
        image: image.to_string(),
        producer,
        depth,
        event_hash: hash,
        lane_epoch: effective_lane_epoch,
        debt,
        ancestors,
        ancestor_images,
    })
}

/// Phase 3: record that a propagated lease actually executed.
/// Idempotent per lease seq (double-mark is a no-op).
/// CUT-8 negative-space governance: record a DECLINED spawn (a
/// choke point that looked and chose not to spawn). Absences become
/// auditable evidence — the dog that didn't bark is now in the
/// ledger beside the dogs that did. Append-only; no counters move.
pub fn record_decline(kind: SpawnKind, reason: &str) {
    ledger_append(&format!(
        "{{\"event\":\"declined\",\"kind\":\"{}\",\"reason\":\"{}\"}}",
        kind.as_str(),
        reason.replace('\\', "\\\\").replace('"', "\\\"")
    ));
}

/// CUT-3 waiting-market: bank execution credit into escrow.
/// Credit is capped by executed spawns minus prior donations
/// (no minting from nothing); returns the amount credited.
/// Escrow clears pacemaker deficits at admission (market-clear).
pub fn donate_tokens(n: u64) -> u64 {
    with_governor(|st| {
        let headroom = st.executed.saturating_sub(st.escrow_credited);
        let credit = n.min(headroom);
        st.escrow_credited += credit;
        st.escrow_tokens += credit;
        credit
    })
    .unwrap_or(0)
}

pub fn mark_executed(lease: &Lease) {
    // Fail-closed skip on re-entry: executed-phase accounting is
    // observability, never worth a panic (O14).
    let _ = with_governor(|st| mark_executed_inner(st, lease));
}

fn mark_executed_inner(st: &mut Governor, lease: &Lease) {
    let already = !st.present.insert((lease.seq, lease.event_hash));
    if !already {
        // Fenced-generation execution (hedge loser / superseded lane):
        // receipt loudly, credit nothing — no executed count, no
        // reputation. The spawn may have happened physically; the
        // accounting must not reward a fenced generation.
        if let Some((lane, epoch)) = &lease.lane_epoch {
            let current = st.lane_epochs.get(lane).copied();
            if current != Some(*epoch) {
                ledger_append(&format!(
                    "{{\"event\":\"executed-fenced\",\"seq\":{},\"kind\":\"{}\",\"lane\":\"{}\",\"epoch\":{},\"current\":{}}}",
                    lease.seq,
                    lease.kind.as_str(),
                    lane.replace('\\', "\\\\").replace('"', "\\\""),
                    epoch,
                    current.unwrap_or(0)
                ));
                return;
            }
        }
        st.executed += 1;
        // CUT-6 reputation: executed history per image (+2/lease).
        *st.image_rep.entry(lease.image.clone()).or_insert(0) += 2;
        ledger_append(&format!(
            "{{\"event\":\"executed\",\"seq\":{},\"kind\":\"{}\"}}",
            lease.seq,
            lease.kind.as_str()
        ));
    }
}

/// Phase counters for status surfaces (`forkless governor` verb,
/// swarm heartbeat readers). (requested, propagated, executed,
/// denied_cycle, denied_depth, denied_budget)
pub fn stats() -> (u64, u64, u64, u64, u64, u64) {
    with_governor(|st| {
        (
            st.requested,
            st.propagated,
            st.executed,
            st.denied_cycle,
            st.denied_depth,
            st.denied_budget,
        )
    })
    .unwrap_or_default()
}

/// M3 cumulative audit (EVOLVE shape, arXiv:2611.02516): aggregate
/// ledger refuse patterns into axiom candidates — counts upward
/// (`deny:<reason>:<kind>`, `waiting:<obligation>`), never raw
/// event floods (arXiv:2611.28173). Candidates are reviewed before
/// they may become admission rules; policy evolves from audited
/// evidence instead of arriving as per-incident patches.
pub fn audit_ledger_at(path: &std::path::Path) -> Vec<(String, u64)> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut counts: std::collections::BTreeMap<String, u64> = std::collections::BTreeMap::new();
    for line in text.lines() {
        if let Some(key) = audit_key(line) {
            *counts.entry(key).or_insert(0) += 1;
        }
    }
    counts.into_iter().collect()
}

fn audit_key(line: &str) -> Option<String> {
    // Ledger lines are governor-written JSON; parse by key split.
    if line.contains("\"event\":\"waiting\"") {
        let obligation = line.split("\"obligation\":\"").nth(1)?.split('"').next()?;
        return Some(format!("waiting:{obligation}"));
    }
    if !line.contains("\"event\":\"deny\"") {
        return None;
    }
    let reason = line.split("\"reason\":\"").nth(1)?.split('"').next()?;
    let kind = line.split("\"kind\":\"").nth(1)?.split('"').next()?;
    Some(format!("deny:{reason}:{kind}"))
}

/// Audit the configured ledger (`FORKLESS_GOV_LEDGER`); empty when
/// no ledger is configured or readable.
pub fn audit_ledger() -> Vec<(String, u64)> {
    match std::env::var(GOV_LEDGER_ENV) {
        Ok(p) if !p.is_empty() => audit_ledger_at(std::path::Path::new(&p)),
        _ => Vec::new(),
    }
}

/// B3 gossip digest: audit aggregates rendered as squawk-ready
/// axiom-candidate lines. The fleet IS the daemon (no central
/// process): any agent posts this digest; captains freeze reviewed
/// candidates into the axiom table (B4). Counts upward only —
/// raw ledger lines never flood the channel.
pub fn gossip_digest_at(path: &std::path::Path) -> Vec<String> {
    audit_ledger_at(path)
        .into_iter()
        .map(|(key, count)| format!("GOVERNOR-GOSSIP axiom-candidate {key} count={count}"))
        .collect()
}

/// CUT-2 ledger consensus head: FNV-1a-64 chain over ledger lines
/// (offset basis + per-line fold incl. LF). Append-only ledgers
/// share prefix heads; any tamper, reorder, or truncation diverges
/// the head — causal-fork detection across agents without a daemon.
/// LF-canonical: CRLF line endings fold identically to LF.
fn fnv1a_update(mut h: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x1000_0000_01b3);
    }
    h
}

pub fn ledger_head_at(path: &std::path::Path) -> (u64, String) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return (0, "cbf29ce484222325".to_string());
    };
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut lines = 0u64;
    for line in text.lines() {
        h = fnv1a_update(h, line.as_bytes());
        h = fnv1a_update(h, b"\n");
        lines += 1;
    }
    (lines, format!("{h:016x}"))
}

/// CUT-2 gossip line for the ledger head: post beside axiom
/// candidates; two agents whose heads differ at equal line counts
/// have forked causal histories (investigate before trusting
/// either ledger's denies).
pub fn consensus_digest_at(path: &std::path::Path) -> String {
    let (lines, head) = ledger_head_at(path);
    format!("GOVERNOR-GOSSIP ledger-head lines={lines} head={head}")
}

fn kind_from_name(s: &str) -> Option<SpawnKind> {
    match s {
        "external" => Some(SpawnKind::External),
        "internal-stage" => Some(SpawnKind::InternalStage),
        "shell-wrap" => Some(SpawnKind::ShellWrap),
        "hook-lookup" => Some(SpawnKind::HookLookup),
        "enoexec-reentry" => Some(SpawnKind::EnoexecReentry),
        _ => None,
    }
}

/// CUT-7 causal replay: re-simulate recorded denies under CURRENT
/// policy and report drift (denies today's axioms would not have
/// denied). Replayable predicate today: depth-cap (recorded depth
/// vs current per-kind cap). Drift lines are the policy-regression
/// corpus: a cap change that silently un-denies history shows up
/// here first. Returns (drift lines, denies replayed).
pub fn replay_ledger_at(path: &std::path::Path) -> (Vec<String>, u64) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return (Vec::new(), 0);
    };
    let mut drift = Vec::new();
    let mut replayed = 0u64;
    for line in text.lines() {
        if !line.contains("\"event\":\"deny\"") {
            continue;
        }
        replayed += 1;
        let Some(reason) = line
            .split("\"reason\":\"")
            .nth(1)
            .and_then(|r| r.split('"').next())
        else {
            continue;
        };
        if reason != "depth-cap" {
            continue;
        }
        let kind_s = line
            .split("\"kind\":\"")
            .nth(1)
            .and_then(|r| r.split('"').next())
            .unwrap_or("");
        let depth: Option<usize> = line
            .split("\"depth\":")
            .nth(1)
            .and_then(|r| r.split(|c: char| !c.is_ascii_digit()).next())
            .and_then(|d| d.parse().ok());
        if let (Some(kind), Some(depth)) = (kind_from_name(kind_s), depth) {
            let cap = kind.depth_cap();
            if depth <= cap {
                drift.push(format!(
                    "REPLAY-DRIFT depth-cap kind={kind_s} recorded_depth={depth} current_cap={cap}"
                ));
            }
        }
    }
    (drift, replayed)
}

const KIND_ORDER: [SpawnKind; 5] = [
    SpawnKind::External,
    SpawnKind::InternalStage,
    SpawnKind::ShellWrap,
    SpawnKind::HookLookup,
    SpawnKind::EnoexecReentry,
];

/// CUT-5 gossip bandit brain: per-kind scan-yield snapshot as
/// gossip lines. One agent's exploration pays for the fleet when
/// captains merge digests via [`merge_remote_scan_stats`].
pub fn scan_stats_digest() -> Vec<String> {
    let snap = with_governor(|st| st.scan_stats).unwrap_or_default();
    KIND_ORDER
        .iter()
        .zip(snap.iter())
        .map(|(k, (scans, hits))| {
            format!(
                "BANDIT-GOSSIP kind={} scans={} hits={}",
                k.as_str(),
                scans,
                hits
            )
        })
        .collect()
}

/// CUT-5 merge: fold a remote agent's bandit evidence (kind name,
/// scans, hits) into local stats — collective explore/exploit.
/// Unknown kind names are ignored (forward-compatible gossip).
pub fn merge_remote_scan_stats(entries: &[(&str, u64, u64)]) {
    let _ = with_governor(|st| {
        for (name, scans, hits) in entries {
            if let Some(kind) = kind_from_name(name) {
                let slot = &mut st.scan_stats[kind_index(kind)];
                slot.0 += scans;
                slot.1 += hits;
            }
        }
    });
}

/// Test-only reset of the process governor state.
#[cfg(test)]
pub fn reset_for_test() {
    let _ = with_governor(|st| *st = Governor::default());
}

/// Test-only counterpart of `freeze_budget_exhausted_for_test`:
/// refill to capacity and unfreeze (hedge fallback-commit path).
#[cfg(test)]
pub fn unfreeze_budget_for_test() {
    let _ = with_governor(|st| {
        st.bucket_tokens = BUCKET_CAPACITY;
        st.bucket_last_ms = now_ms();
        st.bucket_frozen = false;
    });
}

/// Test-only: freeze the pacemaker bucket at zero (and stop refill)
/// so a budget-exhausted deny is deterministic in tests instead of
/// racing the 64/s refill. Pair with `reset_for_test` to unfreeze.
#[cfg(test)]
pub fn freeze_budget_exhausted_for_test() {
    let _ = with_governor(|st| {
        st.bucket_tokens = 0;
        st.bucket_last_ms = now_ms();
        st.bucket_frozen = true;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budget_exhaustion_is_waiting_not_forbidden() {
        // M1: an empty pacemaker bucket is a recoverable obligation
        // (Waiting with a refill hint), not a terminal deny; the
        // compat wrapper still surfaces BudgetExhausted.
        reset_for_test();
        freeze_budget_exhausted_for_test();
        let parent = current_lineage();
        match admit_verdict(SpawnKind::External, "anything", &parent) {
            AdmitVerdict::Waiting {
                obligation,
                retry_after_ms,
                ..
            } => {
                assert_eq!(obligation, "pacemaker-bucket");
                assert!(retry_after_ms > 0, "refill hint must be positive");
            }
            other => panic!("expected Waiting, got {other:?}"),
        }
        assert!(matches!(
            admit(SpawnKind::External, "anything", &parent),
            Err(DenyReason::BudgetExhausted { .. })
        ));
        reset_for_test();
    }

    #[test]
    fn bandit_verification_explores_then_exploits_by_yield() {
        // B2: the expensive scan is bandit-gated. Script kinds carry
        // seeded always-scan priors; other kinds explore (scans run,
        // hits recorded), then exploit only at yield >= 1/16.
        reset_for_test();
        let parent = Lineage {
            depth: 1,
            head_hash: 0,
            debt: 0,
            ancestors: Vec::new(),
            ancestor_images: vec!["victim-image".to_string()],
            lane_epoch: None,
        };
        // ShellWrap prior: scan runs immediately -> cycle deny.
        assert!(matches!(
            admit_verdict(SpawnKind::ShellWrap, "victim-image", &parent),
            AdmitVerdict::Forbidden(DenyReason::Cycle { .. })
        ));
        // InternalStage exploration: first scans run and pay here.
        assert!(matches!(
            admit_verdict(SpawnKind::InternalStage, "victim-image", &parent),
            AdmitVerdict::Forbidden(DenyReason::Cycle { .. })
        ));
        reset_for_test();
        // 64 clean explorations (zero yield) -> exploit turns the
        // scan off: victim image now admits on the cheap check.
        let clean = Lineage {
            depth: 1,
            head_hash: 0,
            debt: 0,
            ancestors: Vec::new(),
            ancestor_images: Vec::new(),
            lane_epoch: None,
        };
        for i in 0..64 {
            let img = format!("clean-{i}");
            assert!(matches!(
                admit_verdict(SpawnKind::InternalStage, &img, &clean),
                AdmitVerdict::Ready(_)
            ));
        }
        assert!(matches!(
            admit_verdict(SpawnKind::InternalStage, "victim-image", &parent),
            AdmitVerdict::Ready(_)
        ));
        reset_for_test();
    }

    #[test]
    fn funnel_census_no_ungoverned_spawn_files() {
        // CUT-1 census gate: the funnel stays closed forever. Any
        // production .rs file whose pre-test region spawns processes
        // must also govern (admit marker present), or carry an
        // explicit allowlist rationale below. New ungoverned spawners
        // fail this test with the file list in the panic message.
        const ALLOWLIST: &[(&str, &str)] = &[
            // Governed-funnel primitives: admission lives in their
            // callers (external funnel + census batches 1-4).
            ("fd/unix.rs", "spawn_whitelisted primitive; callers lease"),
            (
                "fd/windows_impl.rs",
                "CreateProcessW seam primitive; callers lease",
            ),
            // Separate shim binary: forwards to a real shell process,
            // out of in-process governor reach by construction.
            ("bin/bash.rs", "shim binary main; see census rationale"),
            // The spawn choke itself: fault_injection::spawn_command
            // is the single spawn seam every governed site funnels
            // through; it cannot lease to itself.
            ("fault_injection.rs", "spawn_command choke definition"),
        ];
        // ".status()" alone is NOT a spawn marker: BuiltinDiag::status()
        // accessors share the substring across ~15 builtin files.
        // Command-status spawns are caught via "cmd.status()".
        const SPAWN_MARKERS: &[&str] = &["spawn_command(", ".spawn()", ".output()", "cmd.status()"];
        const GOVERN_MARKERS: &[&str] = &["admit_verdict", "governor::admit(", "hedge_admit("];
        fn collect_rs(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    collect_rs(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    out.push(path);
                }
            }
        }
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        collect_rs(&root, &mut files);
        let mut violations: Vec<String> = Vec::new();
        for path in &files {
            let rel = path
                .strip_prefix(&root)
                .unwrap_or(path)
                .to_string_lossy()
                .replace('\\', "/");
            if rel.contains("_tests") || rel.starts_with("bin/") && rel != "bin/bash.rs" {
                continue;
            }
            if ALLOWLIST.iter().any(|(p, _)| *p == rel) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(path) else {
                continue;
            };
            // Pre-test region: everything before the first test-config
            // module (house convention: tests live at file end;
            // cfg(test) / cfg(all(test, ...)) / cfg(any(test, ...))
            // forms all cut here).
            let cut = [
                "#[cfg(test",
                "#[cfg(all(test",
                "#[cfg(any(test",
                "#[cfg(all(any(test",
            ]
            .iter()
            .filter_map(|p| text.find(p))
            .min()
            .unwrap_or(text.len());
            let prod = &text[..cut];
            let spawns = SPAWN_MARKERS.iter().any(|m| prod.contains(m));
            let governs = GOVERN_MARKERS.iter().any(|m| prod.contains(m));
            if spawns && !governs {
                violations.push(rel);
            }
        }
        assert!(
            violations.is_empty(),
            "ungoverned spawn files (add governor admission or an ALLOWLIST rationale): {violations:?}"
        );
    }

    #[test]
    fn axiom_table_covers_all_deny_reasons() {
        // B4 freshness gate: every DenyReason::as_str token must
        // appear in the frozen axiom table, or the table is stale.
        let table = include_str!("../docs/axioms-2026-12-13.md");
        for token in [
            "cycle",
            "depth-cap",
            "lineage-divergence",
            "disabled",
            "internal",
            "budget-exhausted",
        ] {
            assert!(
                table.contains(token),
                "axiom table missing deny reason token: {token}"
            );
        }
    }

    #[test]
    fn deny_proofs_are_portable_counterproofs() {
        // CUT-4: every deny reason renders a self-contained proof a
        // third party can re-verify without the live governor.
        assert!(DenyReason::Cycle {
            kind: "shell-wrap",
            image: "victim".into(),
        }
        .proof()
        .starts_with("cycle:shell-wrap:img#"));
        assert_eq!(
            DenyReason::DepthCap {
                kind: "hook-lookup",
                depth: 2,
                cap: 1,
            }
            .proof(),
            "depth:2>=cap:1:hook-lookup"
        );
        assert_eq!(
            DenyReason::StaleEpoch {
                lane: "q-lane".into(),
                epoch: 1,
                current: 2,
            }
            .proof(),
            "epoch:1!=current:2:q-lane"
        );
        assert_eq!(
            DenyReason::LineageDivergence { kind: "external" }.proof(),
            "head-mismatch:external"
        );
        assert_eq!(DenyReason::Disabled.proof(), "disabled:env");
        assert_eq!(DenyReason::Internal.proof(), "internal:reentry");
    }

    #[test]
    fn ledger_head_detects_tamper_and_gossips() {
        // CUT-2: identical ledgers agree on the head; a single
        // tampered byte diverges it (causal-fork detection).
        let p1 = std::env::temp_dir().join("forkless-head-a-20261213.jsonl");
        let p2 = std::env::temp_dir().join("forkless-head-b-20261213.jsonl");
        let body = "{\"event\":\"deny\",\"reason\":\"cycle\",\"kind\":\"shell-wrap\"}\n\
                    {\"event\":\"waiting\",\"obligation\":\"pacemaker-bucket\",\"kind\":\"external\"}\n";
        std::fs::write(&p1, body).unwrap();
        std::fs::write(&p2, body).unwrap();
        let (n1, h1) = ledger_head_at(&p1);
        let (n2, h2) = ledger_head_at(&p2);
        assert_eq!(n1, 2);
        assert_eq!(h1, h2, "identical ledgers must agree on the head");
        assert!(consensus_digest_at(&p1).contains(&format!("lines=2 head={h1}")));
        // Tamper one byte in the copy: head must diverge.
        std::fs::write(&p2, body.replacen("\"cycle\"", "\"cycXe\"", 1)).unwrap();
        let (_, h2t) = ledger_head_at(&p2);
        assert_ne!(h1, h2t, "tampered ledger must diverge");
        // CRLF variant folds to the same head (LF doctrine).
        std::fs::write(&p2, body.replace('\n', "\r\n")).unwrap();
        let (_, h2c) = ledger_head_at(&p2);
        assert_eq!(h1, h2c, "CRLF and LF ledgers share the head");
        let _ = std::fs::remove_file(&p1);
        let _ = std::fs::remove_file(&p2);
    }

    #[test]
    fn replay_flags_policy_drift_and_heldout_keys_predict() {
        // CUT-7: recorded depth-cap denies re-simulated under
        // current caps. hook-lookup depth=2 still exceeds cap=1
        // (stable, silent); external depth=5 sits under today's
        // hard cap (drift — current policy would have admitted).
        let path = std::env::temp_dir().join("forkless-replay-20261213.jsonl");
        std::fs::write(
            &path,
            "{\"event\":\"deny\",\"reason\":\"depth-cap\",\"kind\":\"hook-lookup\",\"depth\":2,\"cap\":1}\n\
             {\"event\":\"deny\",\"reason\":\"depth-cap\",\"kind\":\"external\",\"depth\":5,\"cap\":99}\n",
        )
        .unwrap();
        let (drift, replayed) = replay_ledger_at(&path);
        assert_eq!(replayed, 2);
        assert_eq!(drift.len(), 1);
        assert!(drift[0].contains("kind=external"), "{}", drift[0]);
        let _ = std::fs::remove_file(&path);
        // Held-out shape: axiom keys mined from ledger-half A
        // predict ledger-half B (B introduces no unseen keys).
        let pa = std::env::temp_dir().join("forkless-heldout-a-20261213.jsonl");
        let pb = std::env::temp_dir().join("forkless-heldout-b-20261213.jsonl");
        std::fs::write(
            &pa,
            "{\"event\":\"deny\",\"reason\":\"cycle\",\"kind\":\"shell-wrap\"}\n\
             {\"event\":\"deny\",\"reason\":\"cycle\",\"kind\":\"shell-wrap\"}\n\
             {\"event\":\"deny\",\"reason\":\"depth-cap\",\"kind\":\"hook-lookup\"}\n\
             {\"event\":\"waiting\",\"obligation\":\"pacemaker-bucket\",\"kind\":\"external\"}\n",
        )
        .unwrap();
        std::fs::write(
            &pb,
            "{\"event\":\"deny\",\"reason\":\"cycle\",\"kind\":\"shell-wrap\"}\n\
             {\"event\":\"waiting\",\"obligation\":\"pacemaker-bucket\",\"kind\":\"internal-stage\"}\n",
        )
        .unwrap();
        let keys_a: Vec<String> = audit_ledger_at(&pa).into_iter().map(|(k, _)| k).collect();
        let keys_b: Vec<String> = audit_ledger_at(&pb).into_iter().map(|(k, _)| k).collect();
        assert!(
            keys_b.iter().all(|k| keys_a.contains(k)),
            "held-out keys {keys_b:?} not predicted by {keys_a:?}"
        );
        let _ = std::fs::remove_file(&pa);
        let _ = std::fs::remove_file(&pb);
    }

    #[test]
    fn gossip_bandit_merge_flips_local_decision() {
        // CUT-5: remote evidence merged locally turns the expensive
        // scan back ON for a kind whose local yield was zero.
        reset_for_test();
        let clean = Lineage {
            depth: 1,
            head_hash: 0,
            debt: 0,
            ancestors: Vec::new(),
            ancestor_images: Vec::new(),
            lane_epoch: None,
        };
        for i in 0..64 {
            let img = format!("clean-{i}");
            assert!(matches!(
                admit_verdict(SpawnKind::InternalStage, &img, &clean),
                AdmitVerdict::Ready(_)
            ));
        }
        let parent = Lineage {
            depth: 1,
            head_hash: 0,
            debt: 0,
            ancestors: Vec::new(),
            ancestor_images: vec!["victim-image".to_string()],
            lane_epoch: None,
        };
        // Local bandit exhausted: scan off, victim admits.
        assert!(matches!(
            admit_verdict(SpawnKind::InternalStage, "victim-image", &parent),
            AdmitVerdict::Ready(_)
        ));
        merge_remote_scan_stats(&[("internal-stage", 16, 16), ("bogus-kind", 9, 9)]);
        let digest = scan_stats_digest();
        assert!(
            digest
                .iter()
                .any(|l| l == "BANDIT-GOSSIP kind=internal-stage scans=80 hits=16"),
            "{digest:?}"
        );
        // Merged yield 16/80 >= 1/16: scan back on, victim denied.
        assert!(matches!(
            admit_verdict(SpawnKind::InternalStage, "victim-image", &parent),
            AdmitVerdict::Forbidden(DenyReason::Cycle { .. })
        ));
        reset_for_test();
    }

    #[test]
    fn escrow_market_clears_waiting_deficit() {
        // CUT-3: donated execution credit clears a pacemaker
        // deficit (market-clear); drained escrow reverts to Waiting.
        // Donation is capped by executed work (no minting).
        reset_for_test();
        let root = Lineage::default();
        let done = admit(SpawnKind::External, "worker", &root).unwrap();
        mark_executed(&done);
        assert_eq!(donate_tokens(5), 1, "credit capped by executed count");
        assert_eq!(donate_tokens(5), 0, "no double-spend of same work");
        freeze_budget_exhausted_for_test();
        assert!(matches!(
            admit_verdict(SpawnKind::External, "buyer", &root),
            AdmitVerdict::Ready(_)
        ));
        assert!(matches!(
            admit_verdict(SpawnKind::External, "buyer-2", &root),
            AdmitVerdict::Waiting { .. }
        ));
        reset_for_test();
    }

    #[test]
    fn waiting_deficit_inherits_as_lineage_debt() {
        // CUT-10: a Waiting deficit is remembered; the next Ready
        // lease inherits it, and descendants pay a surcharge
        // (min(debt,4)) on their pacemaker charge.
        reset_for_test();
        freeze_budget_exhausted_for_test();
        let root = Lineage::default();
        assert!(matches!(
            admit_verdict(SpawnKind::External, "waiter", &root),
            AdmitVerdict::Waiting { .. }
        ));
        let _ = with_governor(|st| {
            st.bucket_frozen = false;
            st.bucket_tokens = 10;
        });
        let lease = admit(SpawnKind::External, "debtor", &root).unwrap();
        assert_eq!(lease.debt, 1, "first Ready inherits the deficit");
        push_current(lease);
        let child = admit(SpawnKind::External, "debtor-child", &current_lineage()).unwrap();
        assert_eq!(child.debt, 1, "debt persists down the stack lineage");
        let tokens = with_governor(|st| st.bucket_tokens).unwrap_or(0);
        assert_eq!(tokens, 7, "1 (debtor) + 2 (child incl. surcharge) charged");
        pop_current();
        reset_for_test();
    }

    #[test]
    fn probation_quarantine_earns_deep_admission() {
        // CUT-6: unproven images stay shallow (depth <= 3);
        // executed reputation at shallow depth earns deep admission.
        reset_for_test();
        let deep = Lineage {
            depth: 3,
            head_hash: 0,
            debt: 0,
            ancestors: Vec::new(),
            ancestor_images: Vec::new(),
            lane_epoch: None,
        };
        assert!(matches!(
            admit_verdict(SpawnKind::External, "fresh-img", &deep),
            AdmitVerdict::Forbidden(DenyReason::DepthCap {
                kind: "probation",
                ..
            })
        ));
        let root = Lineage::default();
        for _ in 0..2 {
            let l = admit(SpawnKind::External, "fresh-img", &root).unwrap();
            mark_executed(&l);
        }
        assert!(matches!(
            admit_verdict(SpawnKind::External, "fresh-img", &deep),
            AdmitVerdict::Ready(_)
        ));
        reset_for_test();
    }

    #[test]
    fn gossip_digest_renders_axiom_candidates() {
        let path = std::env::temp_dir().join("forkless-gossip-test-20261213.jsonl");
        std::fs::write(
            &path,
            "{\"event\":\"deny\",\"reason\":\"lineage-divergence\",\"kind\":\"external\"}\n",
        )
        .unwrap();
        let lines = gossip_digest_at(&path);
        assert_eq!(
            lines,
            vec![
                "GOVERNOR-GOSSIP axiom-candidate deny:lineage-divergence:external count=1"
                    .to_string()
            ]
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn proof_carrying_lineage_divergence_is_forbidden() {
        // B1: presented lineage disagreeing with the live stack top
        // at equal depth (different causal head) is forbidden;
        // the honest stack-derived lineage admits.
        reset_for_test();
        let root = Lineage::default();
        let lease = admit(SpawnKind::External, "parent-image", &root).unwrap();
        push_current(lease);
        let forged = Lineage {
            depth: 1,
            head_hash: 0xDEAD_BEEF,
            debt: 0,
            ancestors: Vec::new(),
            ancestor_images: Vec::new(),
            lane_epoch: None,
        };
        assert!(matches!(
            admit_verdict(SpawnKind::External, "child", &forged),
            AdmitVerdict::Forbidden(DenyReason::LineageDivergence { .. })
        ));
        let honest = current_lineage();
        assert!(matches!(
            admit_verdict(SpawnKind::External, "child", &honest),
            AdmitVerdict::Ready(_)
        ));
        pop_current();
        reset_for_test();
    }

    #[test]
    fn audit_ledger_aggregates_deny_and_waiting_patterns() {
        let path = std::env::temp_dir().join("forkless-audit-test-20261213.jsonl");
        std::fs::write(
            &path,
            "{\"event\":\"deny\",\"reason\":\"cycle\",\"kind\":\"shell-wrap\"}\n\
             {\"event\":\"waiting\",\"obligation\":\"pacemaker-bucket\",\"kind\":\"external\"}\n\
             {\"event\":\"deny\",\"reason\":\"cycle\",\"kind\":\"shell-wrap\"}\n\
             {\"event\":\"lease\",\"seq\":1}\n",
        )
        .unwrap();
        let got = audit_ledger_at(&path);
        assert_eq!(
            got,
            vec![
                ("deny:cycle:shell-wrap".to_string(), 2),
                ("waiting:pacemaker-bucket".to_string(), 1),
            ]
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn admit_reentry_denies_internal_not_panic() {
        // O14: a re-entrant admission (governor already borrowed on
        // this thread) must fail closed as DenyReason::Internal —
        // never panic, never permit. White-box: hold the borrow the
        // way a future nested callsite would.
        reset_for_test();
        let root = Lineage::default();
        let result = GOVERNOR.with(|g| {
            let _hold = g.borrow_mut();
            admit(SpawnKind::External, "reentrant", &root)
        });
        assert!(
            matches!(result, Err(DenyReason::Internal)),
            "expected fail-closed Internal deny, got {result:?}"
        );
        // Governor still usable after the denied re-entry.
        assert!(admit(SpawnKind::External, "after", &root).is_ok());
    }

    #[test]
    fn lease_token_roundtrips_and_extends_chain() {
        reset_for_test();
        let root = Lineage::default();
        let a = admit(SpawnKind::ShellWrap, "script-a", &root).unwrap();
        mark_executed(&a);
        assert_eq!(a.depth, 1);
        let parsed = parse_token(&a.token()).unwrap();
        assert_eq!(parsed.depth, 1);
        assert_eq!(parsed.head_hash, a.event_hash);
        let b = admit(SpawnKind::ShellWrap, "script-b", &parsed).unwrap();
        assert_eq!(b.depth, 2);
        assert!(b.ancestors.contains(&a.event_hash));
    }

    #[test]
    fn cycle_in_ancestor_chain_is_denied() {
        reset_for_test();
        let root = Lineage::default();
        let a = admit(SpawnKind::EnoexecReentry, "selfcall", &root).unwrap();
        let pa = parse_token(&a.token()).unwrap();
        // Same image again under its own lease: the `"$0"` recursion.
        let denied = admit(SpawnKind::EnoexecReentry, "selfcall", &pa);
        assert!(
            matches!(denied, Err(DenyReason::Cycle { .. })),
            "{denied:?}"
        );
        // A different image under the same parent is fine.
        assert!(admit(SpawnKind::EnoexecReentry, "other", &pa).is_ok());
    }

    #[test]
    fn internal_stage_self_reentry_is_not_a_cycle() {
        // Doctor shape.nested (2026-12-14): a leased probe running
        // `timeout 2 lsblk` admits (InternalStage, self-exe) under an
        // ancestor (InternalStage, self-exe). Self-reentry is the
        // architecture (timeout self-dispatch), not a causal cycle;
        // the depth cap still bounds true self-spawn loops.
        reset_for_test();
        let self_image = std::env::current_exe()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let parent = Lineage {
            depth: 1,
            head_hash: 0,
            debt: 0,
            ancestors: Vec::new(),
            ancestor_images: vec![self_image.clone()],
            lane_epoch: None,
        };
        assert!(
            matches!(
                admit_verdict(SpawnKind::InternalStage, &self_image, &parent),
                AdmitVerdict::Ready(_)
            ),
            "self-reentry must admit"
        );
        // Control: a non-self repeat still denies as cycle.
        let victim_parent = Lineage {
            depth: 1,
            head_hash: 0,
            debt: 0,
            ancestors: Vec::new(),
            ancestor_images: vec!["victim-image".to_string()],
            lane_epoch: None,
        };
        assert!(matches!(
            admit_verdict(SpawnKind::InternalStage, "victim-image", &victim_parent),
            AdmitVerdict::Forbidden(DenyReason::Cycle { .. })
        ));
    }

    #[test]
    fn depth_cap_denies_hook_chaining() {
        reset_for_test();
        let root = Lineage::default();
        let a = admit(SpawnKind::HookLookup, "rsh", &root).unwrap();
        let pa = parse_token(&a.token()).unwrap();
        // Hook cap is 1: the inner shell's lookup must never re-propagate.
        let denied = admit(SpawnKind::HookLookup, "rsh", &pa);
        assert!(
            matches!(denied, Err(DenyReason::DepthCap { .. })),
            "{denied:?}"
        );
    }

    #[test]
    fn phases_are_metered_separately() {
        reset_for_test();
        let root = Lineage::default();
        let a = admit(SpawnKind::External, "ls", &root).unwrap();
        let (req, prop, exec, _, _, _) = stats();
        assert_eq!((req, prop, exec), (1, 1, 0));
        mark_executed(&a);
        mark_executed(&a); // idempotent
        let (req, prop, exec, _, _, _) = stats();
        assert_eq!((req, prop, exec), (1, 1, 1));
    }

    /// Phase-2 (O13) contract stub — IGNORED until the governor daemon
    /// lands. See docs/governor-daemon-contract-2026-12-13.md §7.
    ///
    /// Contract: two forkless client processes on one host share ONE
    /// daemon-owned pacemaker bucket. Client-side depth/cycle checks
    /// still fire locally first; the daemon is the independent oracle
    /// for cross-process budget truth (arXiv:2612.11301) and issues
    /// claim leases (arXiv:2612.16914) recorded in its single-writer
    /// JSONL ledger (arXiv:2612.07772). Admitting past the host-wide
    /// bucket MUST deny `BudgetExhausted` from the daemon, however
    /// fresh each client's local bucket looks. Daemon down/timeout
    /// degrades to the slice-1 local bucket (`degraded:true` in the
    /// client ledger line) — see the contract doc §6 failure table.
    /// The governor/daemon never kills anything (contract §5.1).
    ///
    /// Phase-2 fixture steps (un-ignore by replacing these comments
    /// with the real two-process harness):
    /// 1. Spawn the governor daemon bound to a test pipe + ledger.
    /// 2. Spawn two client processes, each with its own full local
    ///    bucket, admitting `External` spawns under both.
    /// 3. Exhaust the one host-wide bucket across both clients.
    /// 4. Assert the over-budget admission returns
    ///    `Err(DenyReason::BudgetExhausted { .. })` sourced from the
    ///    daemon, and the daemon ledger tail (not either client's
    ///    self-report) carries the matching deny line.
    #[test]
    #[ignore = "phase-2 O13: cross-process bucket deny — see docs/governor-daemon-contract-2026-12-13.md §7"]
    fn cross_process_bucket_deny_phase2_daemon_contract() {
        // Slice-1 sanity only (compiles today; asserts nothing about
        // the daemon): a local admission still propagates exactly one
        // lease and mints only the frozen v1 token shape. Phase 2
        // replaces this body with the two-process fixture above and
        // drops this ignore.
        reset_for_test();
        let root = Lineage::default();
        let a = admit(SpawnKind::External, "ls", &root).unwrap();
        let (_req, prop, _exec, _, _, _denied_budget) = stats();
        assert_eq!(prop, 1);
        assert!(
            a.token().starts_with("v1:"),
            "phase-2 daemon grants v2 tokens; today only v1 exists: {}",
            a.token()
        );
    }

    #[test]
    fn shell_wrap_alternation_cycle_denied() {
        // O5: wrap alternation a->b->a under the depth cap. Depth alone
        // would NOT catch it: hop 3 would be depth 3 < cap 8
        // (HARD_DEPTH_CAP for ShellWrap), so only the causal-cycle
        // check on ancestor image hashes can deny. Each hop is a fresh
        // process in production: reset_for_test() between hops drops
        // the in-process images_by_hash registry so ONLY the token
        // (v1:<depth>:<head>:<eventhash.imagehash,...>) carries the
        // lineage across — the cross-process claim at Lease::token.
        reset_for_test();
        let root = Lineage::default();
        let a = admit(SpawnKind::ShellWrap, "wrap-a", &root).unwrap();
        assert_eq!(a.depth, 1);
        let pa = parse_token(&a.token()).unwrap();
        reset_for_test();
        let b = admit(SpawnKind::ShellWrap, "wrap-b", &pa).unwrap();
        assert_eq!(b.depth, 2);
        let pb = parse_token(&b.token()).unwrap();
        reset_for_test();
        let denied = admit(SpawnKind::ShellWrap, "wrap-a", &pb);
        assert!(
            matches!(
                denied,
                Err(DenyReason::Cycle {
                    kind: "shell-wrap",
                    ref image,
                }) if image == "wrap-a"
            ),
            "{denied:?}"
        );
    }

    #[test]
    fn shell_wrap_alternation_control_abc_admits() {
        // Adjacent-image control: a->b->c is not a cycle and admits.
        reset_for_test();
        let root = Lineage::default();
        let a = admit(SpawnKind::ShellWrap, "wrap-a", &root).unwrap();
        let pa = parse_token(&a.token()).unwrap();
        reset_for_test();
        let b = admit(SpawnKind::ShellWrap, "wrap-b", &pa).unwrap();
        let pb = parse_token(&b.token()).unwrap();
        reset_for_test();
        let c = admit(SpawnKind::ShellWrap, "wrap-c", &pb).unwrap();
        assert_eq!(c.depth, 3);
    }

    #[test]
    fn producer_class_from_spawn_kind_and_image() {
        // O8-S2: compensation keys on the PRODUCER, not the platform.
        // Native = a real external .exe image (CRT text-mode CRLF, #120).
        assert_eq!(
            ProducerClass::for_spawn_with_self(SpawnKind::External, "C:/tools/gawk.exe", None),
            ProducerClass::Native
        );
        assert_eq!(
            ProducerClass::for_spawn_with_self(SpawnKind::External, "C:/tools/GAWK.EXE", None),
            ProducerClass::Native
        );
        // Forkless's own respawned image is a forkless child, never native:
        // its output is LF-canonical already, so its CRs are data.
        assert_eq!(
            ProducerClass::for_spawn_with_self(
                SpawnKind::External,
                "C:/bin/forkless.exe",
                Some("forkless.exe")
            ),
            ProducerClass::ForklessChild
        );
        // Script shapes are verbatim producers.
        assert_eq!(
            ProducerClass::for_spawn_with_self(SpawnKind::External, "script.sh", None),
            ProducerClass::Script
        );
        assert_eq!(
            ProducerClass::for_spawn_with_self(SpawnKind::ShellWrap, "script.sh", None),
            ProducerClass::Script
        );
        assert_eq!(
            ProducerClass::for_spawn_with_self(SpawnKind::EnoexecReentry, "script", None),
            ProducerClass::Script
        );
        assert_eq!(
            ProducerClass::for_spawn_with_self(SpawnKind::InternalStage, "printf", None),
            ProducerClass::ForklessChild
        );
    }

    #[test]
    fn lease_carries_producer_class_and_current_tracks_last_admit() {
        reset_for_test();
        // Default before any admit: forkless child (verbatim, GNU).
        assert_eq!(current_producer_class(), ProducerClass::ForklessChild);
        let root = Lineage::default();
        let a = admit(SpawnKind::External, "C:/tools/gawk.exe", &root).unwrap();
        assert_eq!(a.producer, ProducerClass::Native);
        assert_eq!(current_producer_class(), ProducerClass::Native);
        let b = admit(SpawnKind::ShellWrap, "wrap-a", &root).unwrap();
        assert_eq!(b.producer, ProducerClass::Script);
        assert_eq!(current_producer_class(), ProducerClass::Script);
        // Reset restores the verbatim default (and keeps shared test
        // threads deterministic for producer-default trim consumers).
        reset_for_test();
        assert_eq!(current_producer_class(), ProducerClass::ForklessChild);
    }

    #[test]
    fn epoch_fencing_mirrors_squawk_lease_drill() {
        // G1 (token-walked drill_leasestore_epoch.py:25-47): alice
        // claims epoch 1 and spawns; bob recovers -> epoch 2; stale
        // alice (epoch=1) is refused on spawn AND renew; bob's
        // epoch=2 works. Plain admit leases carry no lane stamp.
        reset_for_test();
        let root = Lineage::default();
        assert_eq!(claim_lane("lane-a"), 1);
        assert_eq!(current_lane_epoch("lane-a"), Some(1));
        let a = admit_with_lane(SpawnKind::External, "ls", &root, "lane-a", 1).unwrap();
        assert_eq!(a.lane_epoch, Some(("lane-a".to_string(), 1)));
        // Recover/supersede: epoch bumps, old generation fenced.
        assert_eq!(claim_lane("lane-a"), 2);
        let stale = admit_with_lane(SpawnKind::External, "ls", &root, "lane-a", 1);
        assert!(
            matches!(
                stale,
                Err(DenyReason::StaleEpoch {
                    ref lane,
                    epoch: 1,
                    current: 2,
                }) if lane == "lane-a"
            ),
            "{stale:?}"
        );
        assert!(!renew_lane("lane-a", 1), "stale holder must not renew");
        assert!(renew_lane("lane-a", 2));
        assert_eq!(stale_epoch_denials(), 1);
        let b = admit_with_lane(SpawnKind::External, "ls", &root, "lane-a", 2).unwrap();
        assert_eq!(b.lane_epoch, Some(("lane-a".to_string(), 2)));
        // Unclaimed lane: any epoch is stale (current reported 0).
        let ghost = admit_with_lane(SpawnKind::External, "ls", &root, "lane-ghost", 1);
        assert!(
            matches!(ghost, Err(DenyReason::StaleEpoch { current: 0, .. })),
            "{ghost:?}"
        );
        // Plain admit path untouched: no lane stamp.
        let plain = admit(SpawnKind::External, "ls", &root).unwrap();
        assert_eq!(plain.lane_epoch, None);
        reset_for_test();
    }

    #[test]
    fn plain_admit_descendant_inherits_epoch_fence() {
        // G1 hop-2+: a plain admit() descendant of a lane lease
        // inherits the parent epoch through Lineage and fences
        // identically — switching entry points cannot shed a
        // superseded generation (the dossier's "anywhere" claim).
        reset_for_test();
        let root = Lineage::default();
        assert_eq!(claim_lane("lane-z"), 1);
        let a = admit_with_lane(SpawnKind::External, "ls", &root, "lane-z", 1).unwrap();
        push_current(a);
        // Current epoch: plain admit child inherits the stamp.
        let child = admit(SpawnKind::External, "child-img", &current_lineage()).unwrap();
        assert_eq!(child.lane_epoch, Some(("lane-z".to_string(), 1)));
        pop_current();
        // Supersede: generation 1 fenced, plain admit now refuses.
        assert_eq!(claim_lane("lane-z"), 2);
        let a2 = admit_with_lane(SpawnKind::External, "ls", &root, "lane-z", 1);
        assert!(matches!(a2, Err(DenyReason::StaleEpoch { .. })));
        let b = admit_with_lane(SpawnKind::External, "ls", &root, "lane-z", 2).unwrap();
        push_current(b);
        let child2 = admit(SpawnKind::External, "child-img-2", &current_lineage()).unwrap();
        assert_eq!(child2.lane_epoch, Some(("lane-z".to_string(), 2)));
        pop_current();
        // Stale stack lineage (epoch 1 parent still pushed) refuses
        // through the plain path with the typed deny.
        let a3 = admit_with_lane(SpawnKind::External, "ls", &root, "lane-z", 2).unwrap();
        push_current(a3);
        assert_eq!(claim_lane("lane-z"), 3);
        let stale_child = admit(SpawnKind::External, "zombie-img", &current_lineage());
        assert!(
            matches!(
                stale_child,
                Err(DenyReason::StaleEpoch {
                    ref lane,
                    epoch: 2,
                    current: 3,
                }) if lane == "lane-z"
            ),
            "{stale_child:?}"
        );
        pop_current();
        reset_for_test();
    }

    #[test]
    fn fenced_generation_execution_gets_no_credit() {
        // Hedge-loser / superseded-lane leases marked executed after
        // fencing: receipted in the ledger, zero executed credit,
        // zero reputation (mark_executed_inner fence).
        reset_for_test();
        let root = Lineage::default();
        assert_eq!(claim_lane("lane-h"), 1);
        let loser = admit_with_lane(SpawnKind::External, "loser-img", &root, "lane-h", 1).unwrap();
        assert_eq!(claim_lane("lane-h"), 2);
        mark_executed(&loser);
        let (_r, _p, exec, _, _, _) = stats();
        assert_eq!(exec, 0, "fenced execution earns no executed credit");
        let winner = admit_with_lane(SpawnKind::External, "winner-img", &root, "lane-h", 2).unwrap();
        mark_executed(&winner);
        let (_r, _p, exec, _, _, _) = stats();
        assert_eq!(exec, 1, "current-generation execution credits normally");
        reset_for_test();
    }

    #[test]
    fn quarantine_writes_dead_letter_on_stale_deny() {
        // M2: a terminal stale-epoch deny lands a replayable
        // artifact under FORKLESS_GOV_QUARANTINE; Waiting/budget
        // paths never quarantine (recoverable, not dead letters).
        reset_for_test();
        let dir = std::env::temp_dir().join("forkless-quarantine-test-20261213");
        let _ = std::fs::remove_dir_all(&dir);
        std::env::set_var("FORKLESS_GOV_QUARANTINE", &dir);
        let root = Lineage::default();
        assert_eq!(claim_lane("q-lane"), 1);
        assert_eq!(claim_lane("q-lane"), 2);
        assert!(matches!(
            admit_with_lane(SpawnKind::External, "anything", &root, "q-lane", 1),
            Err(DenyReason::StaleEpoch { .. })
        ));
        std::env::remove_var("FORKLESS_GOV_QUARANTINE");
        // Parallel test threads share this process env, so other
        // tests' denies may also land here during the window: the
        // contract is >=1 stale-epoch dead-letter with our reason.
        let stale: Vec<_> = std::fs::read_dir(&dir)
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .filter(|e| {
                        e.file_name()
                            .to_string_lossy()
                            .ends_with("stale-epoch.json")
                    })
                    .collect()
            })
            .unwrap_or_default();
        assert!(!stale.is_empty(), "stale-epoch dead-letter expected");
        let entry = &stale[0];
        let body = std::fs::read_to_string(entry.path()).unwrap();
        assert!(body.contains("\"reason\":\"stale-epoch\""), "{body}");
        assert!(body.contains("\"kind\":\"external\""), "{body}");
        let _ = std::fs::remove_dir_all(&dir);
        reset_for_test();
    }

    #[test]
    fn stale_epoch_deny_aggregates_in_audit_ledger() {
        // M3 audit shape over the G1 deny line: reason rides the
        // generic deny:<reason>:<kind> aggregation unchanged.
        let path = std::env::temp_dir().join("forkless-audit-stale-20261213.jsonl");
        std::fs::write(
            &path,
            "{\"event\":\"deny\",\"reason\":\"stale-epoch\",\"kind\":\"external\",\"lane\":\"lane-a\",\"epoch\":1,\"current\":2}\n\
             {\"event\":\"lease.claimed\",\"lane\":\"lane-a\",\"epoch\":1}\n\
             {\"event\":\"lease.recovered\",\"lane\":\"lane-a\",\"epoch\":2}\n",
        )
        .unwrap();
        let got = audit_ledger_at(&path);
        assert_eq!(got, vec![("deny:stale-epoch:external".to_string(), 1)]);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn hedge_primary_wins_fallback_never_charged() {
        // GMAX fluxling shape: healthy primary costs exactly one
        // completion; the pre-propagated fallback is never charged
        // nor executed, and commit fences the lane generation.
        reset_for_test();
        let root = Lineage::default();
        assert_eq!(claim_lane("hedge-lane"), 1);
        let h = hedge_admit(
            SpawnKind::External,
            "primary-img",
            Some("fallback-img"),
            &root,
            "hedge-lane",
            1,
        )
        .unwrap();
        assert!(h.primary.is_some() && h.fallback.is_some());
        let (_r, prop, exec, _, _, _) = stats();
        assert_eq!((prop, exec), (2, 0), "both pre-propagated, none executed");
        let new_epoch = hedge_commit(h.id, HedgeWinner::Primary).unwrap();
        assert_eq!(new_epoch, 2, "commit bumps lane epoch (loser fenced)");
        let (_r, _p, exec, _, _, denied_budget) = stats();
        assert_eq!(exec, 1, "only the winner executed");
        assert_eq!(denied_budget, 0);
        // Double-commit refused (first-valid-wins is terminal).
        assert!(matches!(
            hedge_commit(h.id, HedgeWinner::Fallback),
            Err(HedgeCommitError::AlreadyCommitted {
                winner: HedgeWinner::Primary,
                ..
            })
        ));
        // Old epoch fenced everywhere now.
        assert!(!renew_lane("hedge-lane", 1));
        assert!(renew_lane("hedge-lane", 2));
        reset_for_test();
    }

    #[test]
    fn hedge_fallback_wins_primary_fenced_stale() {
        // Fallback commit: bucket charged at commit, primary lease
        // generation fenced — admitting under the primary's epoch
        // afterwards is StaleEpoch, the zombie-lane killer.
        reset_for_test();
        let root = Lineage::default();
        assert_eq!(claim_lane("hedge-lane"), 1);
        let h = hedge_admit(
            SpawnKind::External,
            "slow-primary",
            Some("fast-fallback"),
            &root,
            "hedge-lane",
            1,
        )
        .unwrap();
        let new_epoch = hedge_commit(h.id, HedgeWinner::Fallback).unwrap();
        assert_eq!(new_epoch, 2);
        let (_r, _p, exec, _, _, _) = stats();
        assert_eq!(exec, 1);
        let stale = admit_with_lane(SpawnKind::External, "slow-primary", &root, "hedge-lane", 1);
        assert!(
            matches!(
                stale,
                Err(DenyReason::StaleEpoch {
                    epoch: 1,
                    current: 2,
                    ..
                })
            ),
            "{stale:?}"
        );
        // Winner generation continues under the new epoch.
        assert!(admit_with_lane(SpawnKind::External, "next", &root, "hedge-lane", 2).is_ok());
        reset_for_test();
    }

    #[test]
    fn hedge_survives_budget_waiting_primary() {
        // Fluxling failure-launch shape: primary admission Waiting
        // (frozen empty bucket) still pre-propagates the fallback;
        // commit(Fallback) waits for tokens, succeeds after refill,
        // and commit(Primary) without a primary lease is refused.
        reset_for_test();
        freeze_budget_exhausted_for_test();
        let root = Lineage::default();
        assert_eq!(claim_lane("hedge-lane"), 1);
        let h = hedge_admit(
            SpawnKind::External,
            "primary-img",
            Some("fallback-img"),
            &root,
            "hedge-lane",
            1,
        )
        .unwrap();
        assert!(h.primary.is_none(), "budget-Waiting primary must be None");
        assert!(h.fallback.is_some(), "fallback pre-propagated regardless");
        assert!(matches!(
            hedge_commit(h.id, HedgeWinner::Primary),
            Err(HedgeCommitError::NoLeaseOnSide {
                winner: HedgeWinner::Fallback,
                ..
            }) | Err(HedgeCommitError::NoLeaseOnSide {
                winner: HedgeWinner::Primary,
                ..
            })
        ));
        // Frozen bucket: fallback commit is a recoverable Waiting.
        assert!(matches!(
            hedge_commit(h.id, HedgeWinner::Fallback),
            Err(HedgeCommitError::Waiting { .. })
        ));
        unfreeze_budget_for_test();
        assert_eq!(hedge_commit(h.id, HedgeWinner::Fallback).unwrap(), 2);
        reset_for_test();
    }
}

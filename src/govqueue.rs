//! GovQueue — lockless weighted fair spawn queue (hyper queue).
//!
//! Borrowed patterns (papers read 2026-12-15):
//! - Justitia (arXiv:2510.17015v2 §4.3, NeurIPS 2026): virtual time
//!   V(t), one-shot virtual finish F = V(a) + C at arrival, serve in
//!   GPS completion order (selective pampering); delay vs the ideal
//!   fair scheduler bounded by a constant (Thm B.1). Cost predicted
//!   at arrival; robust to prediction error.
//! - EEVDF (Linux kernel, sched-eevdf / kernel/sched/fair.c): lag
//!   eligibility (vstart <= V) and virtual deadline
//!   VD = vstart + slice/weight — short slices win latency naturally.
//! - FQ-CoDel (kernel net/sched/sch_fq_codel.c): per-flow lanes with
//!   deficit accounting, plus a sojourn-time bound — stale work is
//!   dropped, never parked forever.
//! - HyDRA (arXiv:2610.32027): deadline assigned on arrival from job
//!   size + backlog + entitlement distance; priority ages with wait;
//!   backfill (hop) only when no deadline is violated.
//! - SALT (arXiv:2612.11196, 2026-12-07): fail-fast admission —
//!   parking converts transient overload into metastable collapse;
//!   bounded sojourn, then honest Waiting.
//!
//! Lockless doctrine (forkless deprecates lock-based coordination):
//! no locks anywhere in this module. Atomicity comes from filesystem
//! primitives only — `create_new` (token mint dedup per refill
//! window / spent claims), `hard_link` create-if-absent (grant
//! claim: exactly one creator, P4), `rename` (reap / expiry only —
//! w12/w17 proved rename-Ok is NOT exactly-once ownership),
//! temp+rename (entry publish). Same-key races resolve
//! last-write-wins; fairness is approximate by design (Justitia
//! robustness: prediction error costs little). The in-process
//! governor stays per-thread RefCell; this queue is the host-wide
//! slice the pacemaker always deferred to ("swarm-wide bucket is a
//! phase-2 daemon concern" — file-backed, daemonless).
//!
//! Sleep residual (named, bounded): the wait loop polls flat 500ms
//! (FORKLESS_GOV_POLL_MS overrides; 0 = legacy capped backoff 1ms -> 25ms)
//! and only engages when the pacemaker is
//! already exhausted. Event-driven wakeup via
//! ReadDirectoryChangesW (Windows) / inotify (Unix) is the phase-2
//! upgrade; the sojourn deadline bounds every wait regardless.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::governor::{ProducerClass, SpawnKind};

/// Virtual units per cost token (Justitia F = V + C, scaled).
pub const COST_SCALE: u64 = 1000;
/// Selective-pampering bonus for light normal tickets (virtual units).
pub const PAMPER_BONUS: u64 = 1500;
/// Priority classes: hop (backfill) < normal < batch.
pub const PRIORITY_HOP: u8 = 0;
pub const PRIORITY_NORMAL: u8 = 1;
pub const PRIORITY_BATCH: u8 = 2;

const BUCKET_CAPACITY: usize = 256;
const WINDOW_MS: u64 = 250;
const TOKENS_PER_WINDOW: usize = 16; // 64 tokens/s sustained, matches pacemaker
const REFILL_SPAN_MS: u64 = 4000;
const PRUNE_TOKEN_AGE_MS: u64 = 5000;
const PRUNE_SPENT_AGE_MS: u64 = 60000;
const GRANT_RECEIPT_RETENTION_MS: u64 = 3_600_000;
const STALE_HEARTBEAT_MS: u64 = 5000;
const DEADLINE_PER_COST_MS: u64 = 25;

static SEQ: AtomicU64 = AtomicU64::new(0);

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Queue root: $FORKLESS_GOV_QUEUE_DIR, else <temp>/forkless-govq.
pub fn queue_dir() -> PathBuf {
    if let Ok(d) = std::env::var("FORKLESS_GOV_QUEUE_DIR") {
        if !d.is_empty() {
            return PathBuf::from(d);
        }
    }
    std::env::temp_dir().join("forkless-govq")
}

/// Whether the host-wide queue is active. Default ON for the shipped
/// binary; OFF under `cfg(test)` unless explicitly enabled (unit
/// tests must not contend on a shared on-disk queue). Env
/// FORKLESS_GOV_QUEUE=off|0|false disables; FORKLESS_HYPER_QUEUE is
/// an alias when the primary is unset.
pub fn enabled() -> bool {
    if let Ok(v) = std::env::var("FORKLESS_GOV_QUEUE") {
        return !matches!(v.as_str(), "off" | "0" | "false");
    }
    if let Ok(v) = std::env::var("FORKLESS_HYPER_QUEUE") {
        return !matches!(v.as_str(), "off" | "0" | "false");
    }
    !cfg!(test)
}

/// Sojourn bound base (ms) before fail-fast expiry; the per-ticket
/// deadline adds cost * DEADLINE_PER_COST_MS (HyDRA size term).
pub fn timeout_ms() -> u64 {
    std::env::var("FORKLESS_GOV_QUEUE_TIMEOUT_MS")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|v| *v > 0)
        .unwrap_or(3000)
}

fn env_flag(name: &str) -> bool {
    matches!(
        std::env::var(name).as_deref(),
        Ok("1") | Ok("true") | Ok("yes")
    )
}

/// Priority class for a spawn: hop lanes (suggestion hook, internal
/// self re-entry, doctor probes, explicit FORKLESS_GOV_HOP) may
/// backfill ahead; deep wrap re-entry is batch; everything else is
/// normal. Env FORKLESS_GOV_PRIORITY=hop|batch overrides per call.
pub fn priority_class(kind: SpawnKind, _image: &str, depth: usize) -> u8 {
    if env_flag("FORKLESS_GOV_HOP") {
        return PRIORITY_HOP;
    }
    if let Ok(v) = std::env::var("FORKLESS_GOV_PRIORITY") {
        match v.as_str() {
            "hop" | "0" => return PRIORITY_HOP,
            "batch" | "2" => return PRIORITY_BATCH,
            _ => {}
        }
    }
    match kind {
        SpawnKind::HookLookup | SpawnKind::InternalStage => PRIORITY_HOP,
        SpawnKind::ShellWrap | SpawnKind::EnoexecReentry if depth >= 3 => PRIORITY_BATCH,
        _ => PRIORITY_NORMAL,
    }
}

/// Complexity cost (Justitia C): kind base weight + producer
/// surcharge (script > native > forkless-child) + depth surcharge +
/// reputation surcharge (unproven images cost more — they queue
/// behind proven light work). Self internal stages are the lightest
/// legitimate shape: cost 1. Clamped 1..=16.
pub fn complexity_cost(kind: SpawnKind, image: &str, depth: usize, rep: u64) -> u64 {
    if kind == SpawnKind::InternalStage && crate::governor::is_self_image(image) {
        return 1;
    }
    let mut cost = kind.weight();
    match ProducerClass::for_spawn(kind, image) {
        ProducerClass::Script => cost += 2,
        ProducerClass::Native => cost += 1,
        ProducerClass::ForklessChild => {}
    }
    if depth >= 4 {
        cost += 2;
    } else if depth >= 2 {
        cost += 1;
    }
    if rep < 3 {
        cost += 2;
    } else if rep < 6 {
        cost += 1;
    }
    cost.clamp(1, 16)
}

/// Per-flow lane key (FQ-CoDel flow): spawn kind + image hash.
pub fn lane_key(kind: SpawnKind, image: &str) -> String {
    format!("{}-{:x}", kind.as_str(), crate::governor::image_hash(image))
}

/// Parameters for one queue admission (cost already predicted by the
/// governor from kind/producer/depth/reputation).
#[derive(Debug, Clone)]
pub struct TicketParams {
    pub lane: String,
    pub priority: u8,
    pub cost: u64,
    pub kind: String,
}

#[derive(Debug, Clone)]
pub struct Ticket {
    pub id: String,
    pub lane: String,
    pub priority: u8,
    pub cost: u64,
    pub vstart: u64,
    pub vfinish: u64,
    pub created_ms: u64,
    pub heartbeat_ms: u64,
    pub pid: u32,
    pub kind: String,
    pub build: String,
}

impl Ticket {
    /// HyDRA deadline: arrival + base sojourn + size term.
    pub fn deadline_ms(&self, timeout_base_ms: u64) -> u64 {
        self.created_ms + timeout_base_ms + self.cost * DEADLINE_PER_COST_MS
    }

    /// Sort key: overdue first (HyDRA deadline protection), then
    /// priority class, then aged virtual finish (EEVDF VD with
    /// waiting-time aging), then arrival, then id for determinism.
    pub fn sort_key(&self, now: u64, timeout_base_ms: u64) -> (u8, u8, i64, u64, String) {
        let overdue = if now > self.deadline_ms(timeout_base_ms) {
            0
        } else {
            1
        };
        let waited = now.saturating_sub(self.created_ms) as i64;
        (
            overdue,
            self.priority,
            self.vfinish as i64 - waited,
            self.created_ms,
            self.id.clone(),
        )
    }

    fn serialize(&self) -> String {
        format!(
            "id={}\nlane={}\npriority={}\ncost={}\nvstart={}\nvfinish={}\ncreated_ms={}\nheartbeat_ms={}\npid={}\nkind={}\nbuild={}\n",
            self.id, self.lane, self.priority, self.cost, self.vstart, self.vfinish,
            self.created_ms, self.heartbeat_ms, self.pid, self.kind, self.build
        )
    }

    fn parse(text: &str) -> Option<Ticket> {
        let mut t = Ticket {
            id: String::new(),
            lane: String::new(),
            priority: PRIORITY_NORMAL,
            cost: 1,
            vstart: 0,
            vfinish: 0,
            created_ms: 0,
            heartbeat_ms: 0,
            pid: 0,
            kind: String::new(),
            build: String::new(),
        };
        let mut seen_id = false;
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            match k {
                "id" => {
                    t.id = v.to_string();
                    seen_id = true;
                }
                "lane" => t.lane = v.to_string(),
                "priority" => t.priority = v.parse().unwrap_or(PRIORITY_NORMAL),
                "cost" => t.cost = v.parse().unwrap_or(1),
                "vstart" => t.vstart = v.parse().unwrap_or(0),
                "vfinish" => t.vfinish = v.parse().unwrap_or(0),
                "created_ms" => t.created_ms = v.parse().unwrap_or(0),
                "heartbeat_ms" => t.heartbeat_ms = v.parse().unwrap_or(0),
                "pid" => t.pid = v.parse().unwrap_or(0),
                "kind" => t.kind = v.to_string(),
                "build" => t.build = v.to_string(),
                _ => {}
            }
        }
        if seen_id {
            Some(t)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone)]
pub struct GrantInfo {
    pub waited_ms: u64,
    /// True when older tickets were still queued behind this grant
    /// (priority hop / pampering actually jumped the queue).
    pub hopped: bool,
    pub queue_len: usize,
}

#[derive(Debug, Clone)]
pub struct QueueSnapshot {
    pub dir: PathBuf,
    pub live: Vec<Ticket>,
    pub bucket_tokens: usize,
    pub vtime: u64,
}

/// The file-backed hyper queue rooted at one directory.
pub struct HyperQueue {
    dir: PathBuf,
    /// Last refill scan (ms epoch): full fs scans throttle to 200ms
    /// per process (bench: per-admission scans cost ~5% spawn latency).
    last_refill_ms: AtomicU64,
}

impl HyperQueue {
    pub fn new(dir: PathBuf) -> Self {
        HyperQueue {
            dir,
            last_refill_ms: AtomicU64::new(0),
        }
    }

    fn tickets_dir(&self) -> PathBuf {
        self.dir.join("tickets")
    }
    fn bucket_dir(&self) -> PathBuf {
        self.dir.join("bucket")
    }
    fn spent_dir(&self) -> PathBuf {
        self.dir.join("spent")
    }
    fn lanes_dir(&self) -> PathBuf {
        self.dir.join("lanes")
    }
    fn granted_dir(&self) -> PathBuf {
        self.dir.join("granted")
    }
    fn stale_dir(&self) -> PathBuf {
        self.dir.join("stale")
    }
    fn expired_dir(&self) -> PathBuf {
        self.dir.join("expired")
    }

    fn ensure_dirs(&self) {
        for d in [
            self.tickets_dir(),
            self.bucket_dir(),
            self.spent_dir(),
            self.lanes_dir(),
            self.granted_dir(),
            self.stale_dir(),
            self.expired_dir(),
        ] {
            let _ = fs::create_dir_all(d);
        }
        self.prune_granted_receipts();
    }

    /// Autophagy for grant receipts: `.grant` files are write-only
    /// receipts (no reader in src); reap those older than retention so
    /// the queue root does not grow unbounded. Epoch-ms rides in the
    /// ticket id filename (<pid>-<ms>-<seq>-<hash>.grant); unparseable
    /// names are kept.
    fn prune_granted_receipts(&self) {
        let now = now_ms();
        let Ok(rd) = fs::read_dir(self.granted_dir()) else {
            return;
        };
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.ends_with(".grant") {
                continue;
            }
            let ts: u64 = name
                .split('-')
                .nth(1)
                .and_then(|s| s.parse().ok())
                .unwrap_or(now);
            if now.saturating_sub(ts) > GRANT_RECEIPT_RETENTION_MS {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    fn publish(&self, dest: &Path, content: &str) -> bool {
        let tmp = dest.with_extension(format!(
            "tmp-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        if fs::write(&tmp, content).is_err() {
            return false;
        }
        fs::rename(&tmp, dest).is_ok()
    }

    fn read_u64_file(&self, path: &Path) -> u64 {
        fs::read_to_string(path)
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok())
            .unwrap_or(0)
    }

    fn write_u64_max(&self, path: &Path, value: u64) {
        if value > self.read_u64_file(path) {
            let _ = self.publish(path, &format!("{value}\n"));
        }
    }

    pub fn read_vtime(&self) -> u64 {
        self.read_u64_file(&self.dir.join("vtime.txt"))
    }

    fn lane_last_finish(&self, lane: &str) -> u64 {
        self.read_u64_file(&self.lanes_dir().join(format!("{lane}.txt")))
    }

    /// Enqueue one ticket: one-shot virtual finish computed at
    /// arrival (Justitia eq. 3), never recomputed afterwards.
    pub fn enqueue(&self, params: &TicketParams) -> Ticket {
        self.ensure_dirs();
        let now = now_ms();
        let vtime = self.read_vtime();
        let lane_last = self.lane_last_finish(&params.lane);
        let vstart = vtime.max(lane_last);
        let share: u64 = if params.priority == PRIORITY_HOP {
            4
        } else {
            1
        };
        let mut vfinish = vstart + params.cost * COST_SCALE / share;
        if params.priority == PRIORITY_NORMAL && params.cost <= 2 {
            vfinish = vfinish.saturating_sub(PAMPER_BONUS).max(vstart);
        }
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let id = format!(
            "{}-{}-{}-{:x}",
            std::process::id(),
            now,
            seq,
            crate::governor::image_hash(&params.lane)
        );
        let ticket = Ticket {
            id: id.clone(),
            lane: params.lane.clone(),
            priority: params.priority,
            cost: params.cost,
            vstart,
            vfinish,
            created_ms: now,
            heartbeat_ms: now,
            pid: std::process::id(),
            kind: params.kind.clone(),
            build: crate::build_info::build_hash(),
        };
        let dest = self.tickets_dir().join(format!("{id}.ticket"));
        let _ = self.publish(&dest, &ticket.serialize());
        ticket
    }

    /// Live tickets, stale-heartbeat tickets reaped by atomic rename
    /// (exactly one reaper wins; losers observe the file gone).
    pub fn live_tickets(&self) -> Vec<Ticket> {
        self.ensure_dirs();
        let now = now_ms();
        let mut out = Vec::new();
        let Ok(rd) = fs::read_dir(self.tickets_dir()) else {
            return out;
        };
        for entry in rd.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
                continue;
            };
            if !name.ends_with(".ticket") {
                continue;
            }
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            let Some(ticket) = Ticket::parse(&text) else {
                continue;
            };
            if now.saturating_sub(ticket.heartbeat_ms) > STALE_HEARTBEAT_MS {
                let dest = self.stale_dir().join(&name);
                if fs::rename(&path, &dest).is_ok() {
                    continue; // we reaped it
                }
                // Lost the reap race or rename failed: fall through
                // and include only if still present next read; skip
                // this round to avoid acting on a dying ticket.
                continue;
            }
            out.push(ticket);
        }
        out
    }

    fn bucket_files(&self) -> Vec<String> {
        let mut names = Vec::new();
        if let Ok(rd) = fs::read_dir(self.bucket_dir()) {
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with("tok-") {
                    names.push(name);
                }
            }
        }
        names.sort();
        names
    }

    fn window_of(name: &str) -> Option<u64> {
        // tok-<window>-<i> / spent-tok-<window>-<i>-...
        let rest = name.strip_prefix("spent-").unwrap_or(name);
        let rest = rest.strip_prefix("tok-")?;
        rest.split('-').next()?.parse::<u64>().ok()
    }

    /// Lockless refill: tokens are minted per 250ms window with
    /// `create_new`; concurrent refillers dedup on the same names —
    /// exactly-once minting with no lock. Also prunes aged tokens
    /// and spent receipts opportunistically (unlink is idempotent).
    fn refill(&self) {
        let now0 = now_ms();
        let last = self.last_refill_ms.load(Ordering::Relaxed);
        if last != 0 && now0.saturating_sub(last) < 200 {
            return;
        }
        self.last_refill_ms.store(now0, Ordering::Relaxed);
        self.ensure_dirs();
        let now = now_ms();
        let mut live = self.bucket_files();
        // Prune tokens older than the capacity horizon.
        let horizon = now.saturating_sub(PRUNE_TOKEN_AGE_MS);
        for name in &live {
            if Self::window_of(name).is_some_and(|w| w < horizon) {
                let _ = fs::remove_file(self.bucket_dir().join(name));
            }
        }
        live.retain(|n| Self::window_of(n).is_some_and(|w| w >= horizon));
        // Prune spent receipts older than a minute.
        if let Ok(rd) = fs::read_dir(self.spent_dir()) {
            let spent_horizon = now.saturating_sub(PRUNE_SPENT_AGE_MS);
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if Self::window_of(&name).is_some_and(|w| w < spent_horizon) {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
        // Spent-claimed token names must never re-mint inside their
        // window (concurrent claims drain, refill would respawn).
        let mut spent_windows: std::collections::HashSet<String> = std::collections::HashSet::new();
        if let Ok(rd) = fs::read_dir(self.spent_dir()) {
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if let Some(rest) = name.strip_prefix("spent-tok-") {
                    // w12: claim files are `spent-tok-<w>-<i>` (plus
                    // legacy `...-<pid>-<seq>` receipts); the token
                    // identity is the first two `-` segments either way.
                    let mut segs = rest.split('-');
                    if let (Some(w), Some(i)) = (segs.next(), segs.next()) {
                        spent_windows.insert(format!("tok-{w}-{i}"));
                    }
                }
            }
        }
        if live.len() >= BUCKET_CAPACITY {
            return;
        }
        let newest = now / WINDOW_MS * WINDOW_MS;
        // Rate semantics: only windows newer than anything ever minted
        // (live or spent) mint fresh tokens; older windows never
        // top-up (that respawned drained buckets under race).
        let watermark = fs::read_to_string(self.dir.join("minted-through.txt"))
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok());
        let max_minted = live
            .iter()
            .filter_map(|n| Self::window_of(n))
            .chain(spent_windows.iter().filter_map(|n| Self::window_of(n)))
            .chain(watermark)
            .max();
        let oldest = match max_minted {
            Some(m) if m < newest => m + WINDOW_MS,
            Some(_) => return,
            None => newest.saturating_sub(REFILL_SPAN_MS),
        };
        let mut count = live.len();
        let mut w = oldest;
        while w <= newest && count < BUCKET_CAPACITY {
            for i in 0..TOKENS_PER_WINDOW {
                if count >= BUCKET_CAPACITY {
                    break;
                }
                let name = format!("tok-{w:013}-{i:02}");
                if spent_windows.contains(&name) {
                    continue;
                }
                let path = self.bucket_dir().join(&name);
                match fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&path)
                {
                    Ok(_) => count += 1,
                    Err(_) => {
                        // Already minted by a concurrent refiller (or
                        // a spent-claimed name): count it if present.
                        if path.exists() {
                            count += 1;
                        }
                    }
                }
            }
            w += WINDOW_MS;
        }
        // Drain watermark: never mint at or behind this window again,
        // even after spent receipts prune away.
        let _ = fs::write(self.dir.join("minted-through.txt"), newest.to_string());
    }

    /// Charge `cost` global tokens by atomic rename claims. When
    /// `allow_jump` is false, refuses while any ticket is queued
    /// (the caller must enqueue and take its WFQ turn instead).
    pub fn try_charge(&self, cost: u64, allow_jump: bool) -> bool {
        self.ensure_dirs();
        self.refill();
        if !allow_jump && !self.live_tickets().is_empty() {
            return false;
        }
        if cost == 0 {
            return true;
        }
        let mut claimed: Vec<(String, PathBuf)> = Vec::new();
        // w12: the rename-claim primitive is not exactly-once on
        // this Windows FS — traced: `fs::rename` returns Ok for an
        // already-moved source (8 threads each "claimed"
        // tok-...-02, dest absent), and copy-style rename can even
        // materialize two dests for one token (256 counted claims,
        // 255 distinct tokens, 1 left). Claim via create_new
        // instead (the same primitive refill dedups minting on):
        // the deterministic claim file `spent-<tokname>` admits
        // exactly one creator across threads and processes; the
        // creator then unlinks the token. Re-sweep fresh snapshots
        // until cost is met or a sweep claims nothing new (true
        // exhaustion under contention).
        let mut progressed = true;
        let mut sweeps = 0u32;
        while (claimed.len() as u64) < cost && progressed {
            progressed = false;
            for name in self.bucket_files() {
                if claimed.len() as u64 >= cost {
                    break;
                }
                let dest = self.spent_dir().join(format!("spent-{name}"));
                match fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&dest)
                {
                    Ok(_) => {
                        let _ = fs::remove_file(self.bucket_dir().join(&name));
                        claimed.push((name, dest));
                        progressed = true;
                    }
                    Err(_) => {}
                }
            }
            sweeps += 1;
            if sweeps > 64 {
                break;
            }
        }
        if claimed.len() as u64 >= cost {
            return true;
        }
        // Roll back partial claims (remove claim files; the tokens
        // return to claimable on the next sweep — a token pruned in
        // the meantime is simply lost, bounded approximation).
        for (_name, dest) in claimed {
            let _ = fs::remove_file(&dest);
        }
        false
    }

    /// Wait for this ticket's grant: poll (capped backoff) until it
    /// is head by WFQ order and the global bucket charges, claim
    /// exactly once (below), then publish lane finish + virtual time.
    /// Expiry (SALT fail-fast): past deadline the ticket renames
    /// itself to expired/ and returns Err — never parked forever.
    pub fn wait_ticket(&self, ticket: &Ticket, timeout_base_ms: u64) -> Result<GrantInfo, ()> {
        self.ensure_dirs();
        let deadline = ticket.deadline_ms(timeout_base_ms);
        let ticket_path = self.tickets_dir().join(format!("{}.ticket", ticket.id));
        let mut backoff_ms: u64 = 1;
        loop {
            let now = now_ms();
            if now > deadline {
                let _ = fs::rename(
                    &ticket_path,
                    self.expired_dir().join(format!("{}.ticket", ticket.id)),
                );
                return Err(());
            }
            if !ticket_path.exists() {
                // Reaped or claimed elsewhere: lost.
                return Err(());
            }
            // Heartbeat (atomic publish; readers never see partials).
            let mut beat = ticket.clone();
            beat.heartbeat_ms = now;
            let _ = self.publish(&ticket_path, &beat.serialize());
            let mut live = self.live_tickets();
            live.sort_by(|a, b| {
                a.sort_key(now, timeout_base_ms)
                    .cmp(&b.sort_key(now, timeout_base_ms))
            });
            if live.first().is_some_and(|t| t.id == ticket.id) {
                if self.try_charge(ticket.cost, true) {
                    let dest = self.granted_dir().join(format!("{}.grant", ticket.id));
                    // w17 (w12 pattern): rename is not an exactly-once
                    // claim on this FS — Ok on an already-moved source
                    // and `dest.exists()` conflating a prior claim with
                    // ours let two waiters on one ticket both win
                    // (phantom grants). hard_link is create-if-absent:
                    // exactly one creator across threads/processes;
                    // the loser must fall through to Waiting. Link and
                    // ticket share the queue root (same volume). The
                    // winner unlinks the ticket; content rides the link.
                    match fs::hard_link(&ticket_path, &dest) {
                        Ok(()) => {
                            let _ = fs::remove_file(&ticket_path);
                        }
                        Err(_) => return Err(()),
                    }
                    {
                        self.write_u64_max(
                            &self.lanes_dir().join(format!("{}.txt", ticket.lane)),
                            ticket.vfinish,
                        );
                        self.write_u64_max(&self.dir.join("vtime.txt"), ticket.vstart);
                        let hopped = live
                            .iter()
                            .any(|t| t.id != ticket.id && t.created_ms < ticket.created_ms);
                        return Ok(GrantInfo {
                            waited_ms: now.saturating_sub(ticket.created_ms),
                            hopped,
                            queue_len: live.len(),
                        });
                    }
                    // Charge paid but claim lost (reaped concurrently):
                    // bounded token leak, fail closed to Waiting.
                    return Err(());
                }
            }
            // Operator hotfix 2026-12-15: flat 500ms poll (env FORKLESS_GOV_POLL_MS
            // overrides; 0 = legacy exponential 1ms->25ms). Cheap file-backed
            // queue; 500ms bounds wake latency without busy-spin.
            let poll_ms = std::env::var("FORKLESS_GOV_POLL_MS")
                .ok()
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(500);
            if poll_ms == 0 {
                std::thread::sleep(Duration::from_millis(backoff_ms));
                backoff_ms = (backoff_ms * 2).min(25);
            } else {
                std::thread::sleep(Duration::from_millis(poll_ms));
            }
        }
    }

    /// Enqueue + wait in one call (the governor's queue path).
    pub fn wait_for_grant(
        &self,
        params: &TicketParams,
        timeout_base_ms: u64,
    ) -> Result<GrantInfo, ()> {
        let ticket = self.enqueue(params);
        self.wait_ticket(&ticket, timeout_base_ms)
    }

    pub fn snapshot(&self) -> QueueSnapshot {
        self.ensure_dirs();
        let now = now_ms();
        let mut live = self.live_tickets();
        live.sort_by(|a, b| {
            a.sort_key(now, timeout_ms())
                .cmp(&b.sort_key(now, timeout_ms()))
        });
        QueueSnapshot {
            dir: self.dir.clone(),
            bucket_tokens: self.bucket_files().len(),
            vtime: self.read_vtime(),
            live,
        }
    }
}

pub fn default_queue() -> HyperQueue {
    HyperQueue::new(queue_dir())
}

/// Human-readable queue lines for `forkless --governor`.
pub fn snapshot_lines() -> Vec<String> {
    let q = default_queue();
    let snap = q.snapshot();
    let now = now_ms();
    let mut lines = vec![format!(
        "governor queue dir={} live={} bucket={} vtime={}",
        snap.dir.display(),
        snap.live.len(),
        snap.bucket_tokens,
        snap.vtime
    )];
    for t in snap.live.iter().take(10) {
        lines.push(format!(
            "governor queue ticket id={} prio={} cost={} lane={} kind={} wait_ms={} build={}",
            t.id,
            t.priority,
            t.cost,
            t.lane,
            t.kind,
            now.saturating_sub(t.created_ms),
            t.build
        ));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn temp_queue(tag: &str) -> HyperQueue {
        let dir = std::env::temp_dir().join(format!(
            "forkless-govq-test-{}-{}-{}",
            tag,
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        HyperQueue::new(dir)
    }

    fn params(lane: &str, priority: u8, cost: u64, kind: &str) -> TicketParams {
        TicketParams {
            lane: lane.to_string(),
            priority,
            cost,
            kind: kind.to_string(),
        }
    }

    #[test]
    fn cost_and_priority_table() {
        // Self internal stage is the lightest legitimate shape.
        let self_exe = std::env::current_exe().unwrap_or_default();
        let self_str = self_exe.to_string_lossy().into_owned();
        assert_eq!(
            complexity_cost(SpawnKind::InternalStage, &self_str, 5, 0),
            1
        );
        // Unproven script wrap at depth: base2 + script2 + depth1 + rep2 = 7.
        assert_eq!(complexity_cost(SpawnKind::ShellWrap, "script.sh", 2, 0), 7);
        // Proven native external at depth 0: base1 + native1 = 2.
        assert_eq!(complexity_cost(SpawnKind::External, "tool.exe", 0, 9), 2);
        assert_eq!(priority_class(SpawnKind::HookLookup, "x", 0), PRIORITY_HOP);
        assert_eq!(
            priority_class(SpawnKind::InternalStage, "x", 0),
            PRIORITY_HOP
        );
        assert_eq!(priority_class(SpawnKind::ShellWrap, "x", 3), PRIORITY_BATCH);
        assert_eq!(priority_class(SpawnKind::External, "x", 0), PRIORITY_NORMAL);
    }

    #[test]
    fn grant_order_hop_light_heavy_batch() {
        let q = Arc::new(temp_queue("order"));
        let batch = q.enqueue(&params("shell-wrap-aaa", PRIORITY_BATCH, 16, "shell-wrap"));
        let heavy = q.enqueue(&params("external-bbb", PRIORITY_NORMAL, 16, "external"));
        let light = q.enqueue(&params("external-ccc", PRIORITY_NORMAL, 1, "external"));
        let hop = q.enqueue(&params("hook-lookup-ddd", PRIORITY_HOP, 4, "hook-lookup"));
        let order = Arc::new(Mutex::new(Vec::<String>::new()));
        let mut handles = Vec::new();
        for (label, ticket) in [
            ("batch", batch),
            ("heavy", heavy),
            ("light", light),
            ("hop", hop),
        ] {
            let q2 = q.clone();
            let order2 = order.clone();
            handles.push(std::thread::spawn(move || {
                let r = q2.wait_ticket(&ticket, 5000);
                if r.is_ok() {
                    order2.lock().unwrap().push(label.to_string());
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        assert_eq!(
            order.lock().unwrap().clone(),
            vec![
                "hop".to_string(),
                "light".to_string(),
                "heavy".to_string(),
                "batch".to_string()
            ]
        );
        let _ = fs::remove_dir_all(&q.dir);
    }

    #[test]
    fn sojourn_expiry_fails_fast() {
        let q = temp_queue("expiry");
        // Blocker ticket: queued first, never waited on (its
        // heartbeat goes stale only after 5s; victim expires first).
        let _blocker = q.enqueue(&params("external-block", PRIORITY_NORMAL, 1, "external"));
        let victim = q.enqueue(&params("external-victim", PRIORITY_NORMAL, 16, "external"));
        let r = q.wait_ticket(&victim, 50);
        assert!(r.is_err(), "victim behind blocker must expire, not park");
        assert!(q
            .expired_dir()
            .join(format!("{}.ticket", victim.id))
            .exists());
        let _ = fs::remove_dir_all(&q.dir);
    }

    #[test]
    fn stale_ticket_reaped() {
        let q = temp_queue("stale");
        let mut t = q.enqueue(&params("external-stale", PRIORITY_NORMAL, 1, "external"));
        t.heartbeat_ms = now_ms().saturating_sub(STALE_HEARTBEAT_MS + 1000);
        let path = q.tickets_dir().join(format!("{}.ticket", t.id));
        assert!(q.publish(&path, &t.serialize()));
        let live = q.live_tickets();
        assert!(live.iter().all(|x| x.id != t.id));
        assert!(q.stale_dir().join(format!("{}.ticket", t.id)).exists());
        let _ = fs::remove_dir_all(&q.dir);
    }

    #[test]
    fn token_claim_race_exactly_capacity() {
        let q = Arc::new(temp_queue("race"));
        q.refill();
        assert_eq!(q.bucket_files().len(), BUCKET_CAPACITY);
        // Freeze rate-refill minting for the race: wall-clock minting
        // (16/250ms, throttled 200ms) made the post-race remainder
        // nondeterministic on this FS (w12: 1..163 tokens depending
        // on drain speed). A far-future last_refill_ms makes
        // refill() a no-op (saturating_sub -> 0 < 200) for the whole
        // test, so 8x32 claims against exactly 256 minted tokens
        // must land the bucket at exactly 0.
        q.last_refill_ms
            .store(u64::MAX / 2, std::sync::atomic::Ordering::Relaxed);
        let mut handles = Vec::new();
        for _ in 0..8 {
            let q2 = q.clone();
            handles.push(std::thread::spawn(move || q2.try_charge(32, true)));
        }
        for h in handles {
            assert!(h.join().unwrap(), "every 32-token claim must succeed");
        }
        // Exactly-capacity accounting: 8x32 = 256 = BUCKET_CAPACITY
        // with minting frozen above, so the bucket must be empty.
        assert_eq!(q.bucket_files().len(), 0);
        let _ = fs::remove_dir_all(&q.dir);
    }

    #[test]
    fn grant_claim_is_exactly_once() {
        // w17: two waiters on the SAME ticket (e.g. retried admission
        // after a lost response) must not both be granted. The old
        // rename claim read phantom-Ok / pre-existing dest as own.
        let q = Arc::new(temp_queue("grantonce"));
        q.refill();
        q.last_refill_ms
            .store(u64::MAX / 2, std::sync::atomic::Ordering::Relaxed);
        let ticket = q.enqueue(&params("external-once", PRIORITY_NORMAL, 1, "external"));
        let mut handles = Vec::new();
        for _ in 0..2 {
            let q2 = q.clone();
            let t2 = ticket.clone();
            handles.push(std::thread::spawn(move || {
                q2.wait_ticket(&t2, 5000).is_ok()
            }));
        }
        let mut granted = 0usize;
        for h in handles {
            if h.join().unwrap() {
                granted += 1;
            }
        }
        assert_eq!(granted, 1, "exactly one waiter may claim the grant");
        assert!(q
            .granted_dir()
            .join(format!("{}.grant", ticket.id))
            .exists());
        let _ = fs::remove_dir_all(&q.dir);
    }

    #[test]
    fn old_grant_receipts_pruned() {
        let q = temp_queue("grantprune");
        q.ensure_dirs();
        let now = now_ms();
        let old = q.granted_dir().join(format!(
            "1-{}-1-old.grant",
            now - GRANT_RECEIPT_RETENTION_MS - 1
        ));
        let fresh = q.granted_dir().join(format!("1-{}-1-fresh.grant", now));
        std::fs::write(&old, b"x").unwrap();
        std::fs::write(&fresh, b"x").unwrap();
        q.ensure_dirs();
        assert!(!old.exists(), "stale grant receipt pruned");
        assert!(fresh.exists(), "fresh grant receipt kept");
        let _ = fs::remove_dir_all(&q.dir);
    }

    #[test]
    fn charge_respects_queue_jump() {
        let q = temp_queue("jump");
        let _t = q.enqueue(&params("external-q", PRIORITY_NORMAL, 1, "external"));
        assert!(
            !q.try_charge(1, false),
            "non-hop charge must not jump the queue"
        );
        assert!(q.try_charge(1, true), "hop charge may backfill");
        let _ = fs::remove_dir_all(&q.dir);
    }
}

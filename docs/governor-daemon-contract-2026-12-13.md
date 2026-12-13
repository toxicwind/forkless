# Governor daemon contract — O13 phase-2 (2026-12-13)

Lane: HyperO13Daemon. Mantra: i am blinding myself, the next tools i use, i
must stop truncating or slicing thats worse than delaying everything using
"sleep" — artifacts whole never slice.

Scope: **design contract + TDD-1 stub only, zero behavior change.** No new
daemon process, no new admission path, no token-format change lands with
this document. The only code change is one `#[ignore]`d contract test in
`src/governor.rs` (`mod tests`) naming the phase-2 behavior.

## 0. The defect this contract closes (O13)

Slice 1 (`src/governor.rs`) is honest about its own boundary:

- The pacemaker bucket is **per-process, per-thread**: a thread-local
  `Governor` behind a `RefCell` (`src/governor.rs:373-383`), bucket tokens
  `BUCKET_CAPACITY = 256`, refill `BUCKET_REFILL_PER_SEC = 64`
  (`src/governor.rs:399-403`), weighted per `SpawnKind`
  (`src/governor.rs:100-108`).
- The module header already names the consequence: "the swarm-wide bucket
  is a phase-2 daemon concern, not a lock" (`src/governor.rs:374-380`),
  and `docs/governor-mutation-2026-12-13.md:65-66,104` records O13 as
  "pacemaker per-process → phase-2 governor daemon".

Consequence, stated plainly: a hyper swarm launching many forkless
processes on one machine gets N independent 256/64s buckets — one per
process (per thread). Depth-1 breadth across processes is invisible to
every bucket. The swarm-wide spawn budget the governor promises
("swarm-wide spawn-rate shaping", `DenyReason::BudgetExhausted` doc,
`src/governor.rs:137-138`) does not exist yet. That gap is O13.

## 1. December-2026 evidence legs

| Source | Load-bearing claim | Contract consequence here |
|---|---|---|
| arXiv:2612.16914 StackEvolve (Dec 10) | File-scoped **claim leases**; frozen gate core; whole-step rollback; sealed read-only verdicts | The daemon issues **leases**, not counters. Admission is a lease grant/deny against a frozen gate core (bucket + depth/budget truth), issued by one writer. Rollback/reap is by lease lineage, never by killing holders. |
| arXiv:2612.07772 Plasmod (Dec 4) | Agent-native store as **causally-linked events with provenance**; materialized object graph over the event ledger | The daemon ledger is an append-only causal event log (JSONL). Bucket/depth state is a materialized view replayed from that log; the log is the truth, the in-memory bucket is a cache of it. |
| arXiv:2612.11301 (Dec 7) | **Typed bounded tools**; independent oracle verifies; 25–29% of agent PASS reports unconfirmed by an oracle; unsafe runs 25–32% → 1–2% with governance | Daemon admission stays **typed** (`DenyReason`, never a bare bool/string). The daemon is the independent oracle for cross-process budget: client-self-reported counts are not evidence. |

These three legs are already cited in the slice-1 header
(`src/governor.rs:8-14`); the daemon contract inherits, not invents, them.

## 2. Ownership: the daemon owns bucket + ledger

### 2.1 Single-writer daemon, lock-free-compatible

Forkless doctrine deprecates lock-based coordination (that is why slice 1
is a thread-local `RefCell`, not a `Mutex`). The daemon design keeps that
doctrine at host scale — **no file locks, no lockfiles, no shared-memory
mutexes anywhere in the protocol**:

- Exactly **one daemon process** per host (per user session) is the sole
  writer. It owns: the host-wide pacemaker bucket, the cross-process
  depth/budget truth (§4), and the ledger file.
- **Single-writer append protocol:** the daemon appends one JSON line per
  governor event to the ledger. Clients **never write** the ledger and
  **never lock** it; they read its tail (offset-tracked append reads) for
  heartbeat/stats surfaces. One writer + append-only + readers-by-tail is
  lock-free by construction: there is no contended resource.
- Admission is the only RPC. Everything else (stats, heartbeat, audit) is
  tail-reading the ledger — no RPC surface to wedge.

### 2.2 Endpoints (Windows first, this host)

| Surface | Windows | Unix analogue |
|---|---|---|
| Admission RPC | Named pipe `\\.\pipe\forkless-gov-lease` | Unix socket `%LOCALAPPDATA%/forkless/gov-lease.sock` form factor, i.e. `$XDG_RUNTIME_DIR/forkless/gov-lease.sock` |
| Ledger (daemon-written JSONL) | `%LOCALAPPDATA%/forkless/gov-ledger.jsonl` | `$XDG_RUNTIME_DIR/forkless/gov-ledger.jsonl` (or `~/.local/state/forkless/`) |

The brief's `%LOCALAPPDATA%/forkless/gov-lease.sock` is kept as the
canonical endpoint name in the contract; on Windows the transport under
that name is a named pipe (the `.sock` suffix is the cross-platform
contract name, not a claim that Windows AF_UNIX path semantics are used).

### 2.3 Admission RPC — timeout, fail-open-to-local degrade

Client admission order in phase 2 (each step bounded):

1. **Client-side checks first** (§3): depth cap and causal-cycle deny are
   computed locally from the token chain + in-process stack. A local deny
   (`DepthCap`/`Cycle`) never reaches the daemon — the daemon is not the
   oracle for lineage shape, only for cross-process budget truth.
2. **Daemon admission:** one request/response round-trip over the named
   pipe carrying `{kind, image, weight, parent_lease_id?, depth}` (v2
   fields, §3). Hard client timeout (contract value: **250 ms**; named
   here so phase-2 tunes it against the §6 test, not against vibes).
3. **Degrade — fail-open-to-local-bucket:** on timeout, pipe error, or
   daemon-absent, the client falls back to the **slice-1 local bucket**
   (per-process 256 cap / 64-per-sec refill, `src/governor.rs:402-403`)
   and marks the admission `degraded: true` in its local ledger line.
   Rationale: the daemon is a budget *aggregator*; its absence must not
   become a host-wide spawn outage (see failure table, §6). This is the
   one deliberate fail-open leg in the design, and it is *bounded*:
   degraded admissions still consume the local bucket and still carry
   client-side depth/cycle denies. It never degrades the lineage checks.
4. **Daemon grant:** the daemon debits the host-wide bucket atomically
   (single writer, no lock to take), appends the lease event, and replies
   with a v2 lease (§3). **Daemon deny:** typed
   `DenyReason::BudgetExhausted` (and phase-2 `DaemonDepthCap` if the
   daemon's cross-process depth truth in §4 is exceeded), appended to the
   daemon ledger before the reply — deny-before-reply ordering, so the
   ledger tail is never behind the client's view of its own deny.

Client-side `DenyReason::Internal` fail-closed semantics
(`src/governor.rs:454-470`) are unchanged: a daemon timeout is **not**
`Internal` — it is the named degrade path above, distinct in the ledger,
never conflated.

## 3. Lease token v2 (daemon-issued)

Slice-1 token (frozen, must keep parsing): 
`FORKLESS_GOV_TOKEN=v1:<depth>:<head-event-hash>:<eventhash.imagehash,...>`
(`src/governor.rs:42-45,182-199`; `parse_token` `splitn(4, ':')`,
`src/governor.rs:299-329`). v1 tokens are **client-minted and forgeable**
(the O9 convergence doc, `docs/governor-lineage-convergence-2026-12-13.md`
§1/§3: an adversarial child can write `v1:0:0:` and reset depth+ancestors).
v2 fixes the cross-process leg of that, honestly, within its limits (§6):

```text
v2:<depth>:<head-event-hash>:<lease_id>:<expiry_unix_ms>:<eventhash.imagehash,...>
```

- `lease_id` — daemon-issued, unique per grant (daemon epoch + monotonic
  seq; seq alone is client-forgeable trivia, the pair is the claim). A
  client-minted v2-shaped token whose `lease_id` the daemon never issued
  is **not** a lease; the daemon is the only minter, and clients that can
  reach the pipe to *check* may validate, clients that cannot degrade per
  §2.3 step 3 (and their admissions are local-only, ledger-marked).
- `expiry_unix_ms` — daemon-stamped lease expiry (contract default: the
  daemon's bucket-refill horizon; phase-2 sets the constant). An expired
  lease no longer counts against cross-process depth truth (§4) — this
  is how the daemon reaps without touching processes (§5).
- The ancestor-pair chain (event/image hashes) is carried **unchanged**
  from v1 so the client-side cycle check keeps working verbatim across
  v1/v2 mixed lineages. `parse_token` gains a `v2` arm in phase 2; the
  v1 arm is preserved (bare-hash tolerance at `src/governor.rs:309-321`
  is the pattern, per the O9 doc §3 backward-compat note).

### What stays client-side (unchanged in phase 2)

- **Causal cycle detection** (`src/governor.rs:531-558`): ancestor
  image-hash repeat in the token chain + in-process `images_by_hash`.
  The daemon never sees full chains and must not be asked to: cycle
  shape is lineage-local, cheap, and already correct client-side. The
  daemon adds *budget/depth truth*, not a second cycle oracle.
- Per-class depth caps (`SpawnKind::depth_cap`, `src/governor.rs:86-99`)
  and the in-process lineage stack (`push_current`/`pop_current`,
  `src/governor.rs:234-273`) — same-pid ENOEXEC re-entry creates no
  process and no pipe traffic; it stays purely local, zero RPCs.
- Phases requested/propagated/executed metering locally; the daemon
  ledger is the cross-process *sum*, not a replacement.

### What the daemon adds (the whole point of phase 2)

- **Cross-process depth truth:** for each live `lease_id` lineage root,
  the maximum depth actually admitted host-wide. A swarm that fans out
  500 depth-1 siblings across 500 processes is depth-1 everywhere locally
  and breadth-500 truthfully in the daemon.
- **Cross-process budget truth:** one host-wide bucket (capacity/refill
  are daemon config, seeded from the slice-1 constants 256/64-per-sec so
  single-process behavior is unchanged when only one client exists),
  debited per weighted kind (`SpawnKind::weight`,
  `src/governor.rs:101-108`). This is the StackEvolve claim-lease shape
  (§1): the lease *is* the budget reservation.
- **Expiry-based reaping of lease state** (§5) — daemon-side bookkeeping
  only.

## 4. Protocol sketch (phase-2 normative core, not implemented here)

Request (one line / one pipe message, client → daemon):

```json
{"req":"admit","v":2,"kind":"external","image":"ls","weight":1,
 "depth":1,"parent_lease_id":null,"client_pid":1234}
```

Grant (daemon → client), ledger line appended **before** sending:

```json
{"event":"lease","v":2,"lease_id":"<epoch>:<seq>","expiry_ms":1760000000000,
 "kind":"external","depth":1,"bucket_after":255,"degraded":false}
```

Deny (daemon → client), ledger line appended before sending:

```json
{"event":"deny","v":2,"reason":"budget-exhausted","kind":"external",
 "bucket_after":0,"retry_after_ms":16}
```

Heartbeat/stats readers (squawk/rig, §5.2) tail the same JSONL; no
`stats` RPC exists in phase 2. Local slice-1 ledger lines
(`FORKLESS_GOV_LEDGER`, `src/governor.rs:427-440,586-593`) remain valid
client-side records and gain `"degraded":true|false` + `"lease_id"` when
the client talked to a daemon — additive fields, v1 line readers ignore
them.

## 5. Kill discipline and heartbeat

### 5.1 Kill-on-close: NEVER

- The governor **never kills** — slice 1 already states this
  (`src/governor.rs:34-36`: "The governor never kills. Reaping by
  recorded lease lineage is the operator/host's job"), and O9 ratified it
  for both designs (`docs/governor-lineage-convergence-2026-12-13.md` §2
  #12: no `KILL_ON_JOB_CLOSE` ever; kill-on-close would murder
  GNU-semantics background jobs that outlive the shell).
- Phase 2 **inherits the ban verbatim at daemon scope**: the daemon holds
  no process handles, closes nothing, and terminates nothing. Daemon
  death or pipe close kills no children — it only returns clients to the
  §2.3 degrade path.
- **Reap by lease lineage only:** expiry (§3) frees daemon-side lease
  state; if an operator ever reaps processes, the input is the ledger's
  lease lineage (`parent_lease_id` chains), applied by the operator/host
  — never automatically by pipe-close, holder death, or daemon restart.

### 5.2 Squawk heartbeat = daemon ledger tail

- The daemon ledger tail **is** the swarm heartbeat: lease/deny/executed
  lines with `bucket_after` are the pacemaker's public face (the slice-1
  ledger doc already promises this shape, `src/governor.rs:30-32`).
- Phase-2 consumers tail `%LOCALAPPDATA%/forkless/gov-ledger.jsonl`
  (offset-tracked, never locked, §2.1) and surface counts to
  squawk/rig tooling — same pattern as slice 1's `FORKLESS_GOV_LEDGER`
  tail, now host-truthful instead of per-process.
- A stalled tail (no new bytes while spawns are known to be happening)
  is a *daemon-down* signal (§6), distinguishable from an idle host
  exactly because grants append before replying (§2.3 step 4).

## 6. Failure modes — honest table

| Failure | Detection | Behavior (contract) | Residual risk, stated |
|---|---|---|---|
| **Daemon down** (not started, crashed, pipe refused) | Client connect/timeout at 250 ms (§2.3) | **Fail-open-to-local-bucket degrade:** slice-1 per-process bucket + full client-side depth/cycle checks; admission ledger-marked `degraded:true` | Host-wide budget truth is lost while down — N processes again get N local buckets. Bounded by local caps; visible in every degraded ledger line and in the stalled heartbeat tail (§5.2). Never a spawn outage. |
| **Daemon slow / wedged** (accepts, never replies) | Per-request 250 ms timeout | Same degrade as daemon-down, for that request only; next admission retries the pipe (no circuit-breaker state in phase 2) | A wedged daemon costs ≤250 ms per admission attempt. Named, not hidden. |
| **Forked before daemon** (child spawned pre-daemon or pre-first-contact; holds only a v1 token or a legacy depth env) | Token parse: v1 arm (`src/governor.rs:299-329`) / legacy floor in `current_lineage` (`src/governor.rs:287-297`) | Client-side checks apply unchanged (v1 chain carries cycle detection; legacy depth is a floor via `max`). First phase-2 admission upgrades the lineage: daemon grant issues a v2 `lease_id`, recorded as the cross-process root | The pre-daemon segment was never cross-process-counted; the daemon learns lineage from the first v2 grant onward. Depth/cycle bounds held throughout via the client legs — breadth during that window is the same slice-1 residual as daemon-down, and ledger-honest. |
| **Token forgery — v1/legacy** (child rewrites `FORKLESS_GOV_TOKEN=v1:0:0:` or unsets depth envs) | None client-side (env is forgeable by construction) | Unchanged slice-1/O9 truth: governor bounds *buggy* scripts; forgery resets client-side depth/ancestors | **Not fixed by this contract.** The O9-named kernel backstop (Job Object breadth, `docs/governor-lineage-convergence-2026-12-13.md` §2 #5/§3 S4) remains the only named leg that survives forgery; it is a separate oddity decision, not smuggled into O13. |
| **Token forgery — v2** (child fabricates `v2:...:<lease_id>:<expiry>:...`) | Daemon validation where reachable: unknown/expired `lease_id` ⇒ not a daemon lease | A fabricated v2 token earns nothing at the daemon: admission is granted per-request (§4), never on presentation of a self-minted token. Where the pipe is unreachable, the §2.3 degrade applies and the admission is local-only + ledger-marked | Forgery still works against *local-only* (degraded) clients — identical residual to daemon-down. The daemon does not make env tokens secret; it makes the *budget* unforgeable, which is the claim actually being bought. |
| **Two daemons** (double-start race) | Single-writer rule (§2.1): second starter must fail to bind the pipe name / claim the singleton endpoint and exit as observer | Exactly one writer; the loser degrades clients to... itself is not a writer, so clients use the winner, or degrade per §2.3 if the winner also dies | If the singleton binding itself races (both bind), two ledgers/buckets exist — a phase-2 implementation must prove single-writer with a bind-exclusivity test. Named here so the stub (§7) can grow that leg. |
| **Ledger tail reader dies / lags** | Offset bookkeeping is reader-local | No effect on admission; daemon keeps appending (bounded by disk; rotation is a phase-2 ops decision, named in O9 §5 #4 for slice 1 and inherited) | Unbounded ledger growth under a deny-storm remains the disk-fill residual when the ledger path is enabled. |
| **`FORKLESS_NO_GOVERNOR` set** (embedder opt-out, `src/governor.rs:442-444,480-515`) | Env presence, read at admission | Unchanged: External keeps pacemaker-only path, re-entry classes deny `Disabled`. Phase 2: a disabled client does not RPC the daemon (opt-out means opt-out) | A disabled embedder spends no host budget truthfully — by design, same as slice 1. |

## 7. TDD-1 stub (this change)

One ignored contract test lands with this doc — zero behavior change:

```text
governor::tests::cross_process_bucket_deny_phase2_daemon_contract
```

`#[ignore = "phase-2 O13: cross-process bucket deny — see
docs/governor-daemon-contract-2026-12-13.md"]`. Its body is the §2–§4
protocol written as steps (comments reference the future daemon-admission
call; the compiled body uses only slice-1 API so the test binary builds
today). Phase 2 un-ignores it by replacing the commented steps with the
real two-process fixture: daemon spawned on a test pipe/ledger, two
client processes exhausting the one host-wide bucket, second client's
over-budget admission denied `budget-exhausted` **by the daemon** — the
property no per-process slice-1 test can express, which is the point.

Verify command for the stub (serial cargo, artifact whole):

```text
cargo test --lib governor::
```

Expected: all slice-1 governor tests pass, the new contract test reports
`ignored` (not passed, not failed).

## 8. Phase-2 landing checklist (for the implementer, not this lane)

1. Daemon binary/process: singleton bind (§6 two-daemons leg), JSONL
   single-writer append, bucket seeded 256 @ 64/s, weighted debits.
2. Client: pipe RPC with 250 ms timeout + §2.3 degrade; v2 token arm in
   `parse_token`; `degraded`/`lease_id` additive ledger fields.
3. Un-ignore the §7 stub with the two-process fixture (independent
   oracle leg, arXiv:2612.11301: the test harness verifies the daemon
   ledger tail, not the clients' self-reports).
4. Squawk/rig heartbeat reader over the daemon ledger tail (§5.2);
   stalled-tail = daemon-down alert.
5. Re-verify slice-1 invariants unchanged: cycle deny by name before
   depth cap, HookLookup cap 1, fail-closed `Internal`, never-kills.

## Provenance

- [measured] Slice-1 facts quoted with `src/governor.rs` line numbers
  from a whole read of the file this lane; O9/O13 framing from whole
  reads of `docs/governor-mutation-2026-12-13.md` and
  `docs/governor-lineage-convergence-2026-12-13.md`.
- [inference] Daemon endpoint names, 250 ms timeout, v2 token shape,
  and the §4 protocol sketch are design decisions of this contract,
  labeled as such; phase 2 may retune constants against the §7 fixture.
  The failure-mode *behaviors* (§6) are normative for phase 2.

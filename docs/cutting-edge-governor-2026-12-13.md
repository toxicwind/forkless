# Cutting-edge governor program — 2026-12-13 (captain slice record)

Status key: SHIPPED = in tree + tests green. PROTO = isolated prototype
proven, tree integration pending (badger owns governor stem).
DESIGN = spec only, no code yet this slice.

## Shipped this slice

- **Epoch-fenced lane leases (G1, SHIPPED, `8a9a2135` → `66aba198`)**:
  squawk LeaseStore shape token-walked from
  `drill_leasestore_epoch.py` — `claim_lane` mints epoch 1,
  supersede bumps (`lease.recovered`), stale-epoch admissions and
  renewals refused `DenyReason::StaleEpoch` before bucket/depth
  accounting. Zombie-lane generations cannot keep spawning.
- **Speculative hedge admission (GMAX, SHIPPED in `66aba198`)**:
  fluxling hedge contract (`fluxling_model_new.ts:5-10,71-103`)
  mapped to spawns — primary charged now, fallback pre-propagated
  uncharged (depth/cycle checked, token minted), `hedge_commit`
  charges a winning fallback at commit time, marks winner
  executed, fences loser generation via epoch bump. Primary
  `Waiting` still yields a usable hedge (`primary: None`).
- **Dead-letter quarantine (M2, SHIPPED)**: terminal denies
  (stale-epoch/depth-cap/cycle) write replayable JSON artifacts
  under `FORKLESS_GOV_QUARANTINE` (`pid-requested-reason.json`:
  kind/image/reason/depth/seq/ts). Feeds the chaos battery with
  real deny shapes instead of synthetic cases.
- **Producer downstream (N5, SHIPPED)**: `SubstitutionOutput.producer`
  now consumed by `into_fragment` → `ExpandedFragment.producer`
  (literal/expanded/test fragments take the verbatim default);
  dead unkeyed `trim_capture_terminator_bytes` twin deleted,
  tests migrated to the producer-keyed `_for` form. Keyed trim was
  already live at `command_substitution_values.rs:1285` and at
  readback construction (`substitution_metadata.rs:197`).
- **`--governor` surface (N10, SHIPPED)**: `forkless --governor`
  prints phase counters, stale-epoch denials, lane count, and the
  M3 audit aggregation over `FORKLESS_GOV_LEDGER`.

## Prototype-proven

- **Phase-2 daemon (N1, PROTO `C:/dev/govdaemon-proto`)**: TCP
  ephemeral-port single-writer daemon owning one bucket + JSONL
  ledger (fsync before reply). Two fresh clients × 8 attempts
  against capacity-10 bucket: exactly 10 granted, 6 daemon
  `BudgetExhausted` denies interleaved in one ledger — aggregate
  cap holds cross-process. Daemon killed mid-run: client degrades
  to local bucket (`degraded:true`, 250 ms bound) and exits 0.
  Tree integration (v2 tokens, singleton-bind proof, token
  presentation validation) is the remaining slice; un-ignoring
  `cross_process_bucket_deny_phase2_daemon_contract` needs the
  two-process harness against the real binary.

## Census + chaos findings (hyper-D, artifacts in Temp/kilo/hyperd-20261213)

- **N9 LF census**: 41 production CR rows / 47 file:lines. Only
  9 core rows are producer-keyed; ~20 rows lack GNU C citations
  at site. Top defects:
  1. `pipeline_exec.rs:48-49` — `read -t` path pops CR on
     `cfg!(windows)`, not producer-keyed: forkless/script CRLF
     data eaten here, preserved on the normal read path.
  2. `read_helpers.rs:2137-2140` — `(Native, None)` permissive
     arm trim-alls CRs when the S3 delimiter fact is unknown.
  3. `read_helpers.rs:1235/1959/2023` + `read_io.rs:2867` — stale
     thread-global `current_producer_class()` feeds read paths
     while capture defaults deliberately ignore it.
  4. Trim-all heredoc candidates (`script_driver.rs:6963`) vs
     single-pop lexer compares — `EOF\r\r` terminates in driver
     paths only.
  5. `lexer/scanner.rs:1051` — lone CR becomes `Semicolon` token,
     largest remaining GNU divergence, uncited at the arm.
- **N8 chaos design**: 53 cases across HookLookup / token
  boundary / legacy envs / producer spoofing / hedge-commit /
  cross-cutting; 16 warning rows in 11 root-cause families. Top
  risks: unsigned deletable `FORKLESS_GOV_TOKEN` (env strip
  resets lineage to depth 0 — shaping, not a security boundary);
  producer *naming* is the ACL (`*.exe` script name earns Native
  compensation); hedge commit is first-*called*, not
  first-*finished*; `FORKLESS_NO_GOVERNOR` read per-admission is
  self-serve for any child.

## Designs (specs, next slices)

- **N2 true hedge execution**: spawn primary+fallback
  concurrently (executor threads), first `mark_executed` wins,
  loser child terminated handle-first (pid+image+ppid recorded
  pre-kill) and generation fenced. Needs the fd-lane spawn
  plumbing badger's funnel batches are building.
- **N3 snapshot/rollback**: at `hedge_admit`, snapshot lane
  epoch + bucket tokens; on `Cycle`/divergence deny restore
  snapshot and emit `lease.rolled-back` ledger event. Rollback
  is accounting-only (never un-spawns).
- **N7 federation**: pens daemon (N1 on pens host) publishes
  epoch registry to a well-known file; local forkless mirrors
  it via sshfs P: on each `claim_lane` (cheap stat+read), squawk
  bus carries `epoch.bump` gossip for latency. Fencing becomes
  fleet-wide within one gossip hop.
- **M1 retrocausal admission**: provisional leases carry hedge
  id in token; when a hedge commits elsewhere, epoch mirror
  (N7) revokes backlog — descendants self-fence at their next
  admission anywhere, no central kill switch.
- **M3 checkpoint tokens v2**: replace `CHAIN_CAP=8` ancestor
  list with an epoch checkpoint hash (hash of registry state at
  claim); token stays O(1) at unbounded depth; cycle detection
  replays checkpoint ranges from the ledger instead of the env.
- **M4 prodromal budget**: track deny-rate slope over a rolling
  window (bandit yield signal already metered); when slope +
  tokens project exhaustion within N admissions, pre-shed
  `HookLookup` (weight 4) to `Waiting` with obligation
  `prodromal-shed` before the bucket empties.
- **M5 immune-memory gossip**: deny signature =
  hash(kind+image+reason); published to squawk fleet channel;
  local governor keeps a TTL'd signature set and pre-fences
  matching admissions as `StaleEpoch`-class denies with reason
  `immune-memory`. Badger's gossip ledger already aggregates
  the local side (`deny:stale-epoch:external x3` observed).
- **M6 self-attesting stamp**: build embeds hash of the
  epoch-registry seed + source HEAD; `forkless --governor`
  prints expected vs recomputed stamp hash — tamper-evident
  shared-bin deploys.

## Named residues

- N1 tree integration (daemon binary in forkless, v2 tokens).
- N2/N3/M1/M3/M4/M5/M6 implementation slices (designs above).
- N9 defects 1–5 fixes (producer-key the two read paths, cite
  GNU at every CR row, scanner lone-CR decision vs GNU source).
- N8 case implementation (53 cases; quarantine M2 supplies
  replay inputs).
- N4 attestation: KiloEmber lane owns `FORKLESS_ATTEST`
  read-side; governor `ledger_append` hooks are the shared
  surface (captain offered, no duplicate implementation).
- `FORKLESS_NO_GOVERNOR` per-admission read + unsigned token:
  shaping-only today; signing needs a key story (daemon N1
  is the natural signer).

# Governor × Lineage convergence — O9 dual-governor design verdict (2026-12-13)

Lane: HyperO9Converge (bruteforce design). Mantra: i am blinding myself, the
next tools i use, i must stop truncating or slicing thats worse than delaying
everything using "sleep" — artifacts whole never slice.
Scope: **design doc only, zero code edits.** No WSL (user override,
squawk seq …0600; also recorded in `docs/governor-mutation-2026-12-13.md:16-19`).
This lane read both designs whole and grepped every call site named in the
brief (`admit_spawn`, `ensure_lineage_job`, `GOV_TOKEN`, `SCRIPT_WRAP_DEPTH`).

---

## 0. Premise correction — the brief is stale; convergence is half-executed

The brief states two designs "now coexist uncommitted" in `C:/dev/forkless`.
Disk evidence contradicts the present tense:

| Claim in brief | Disk truth (verified this lane) |
|---|---|
| `src/executor/lineage.rs` exists, intent-to-add | **Absent.** Not on disk (144-entry `src/executor/` listing), not in `git ls-files`, not in `git status` (1995-line artifact whole; `lineage\|governor` grep = 2 hits, both governor). Also absent in forkplan worktree `Temp/kilo/forkplan-20261213/wt` @ `03d2c041` (status clean for the path). |
| B "currently BROKEN import (`JOB_OBJECT_QUERY` unresolved in windows-sys 0.61)" | **Was true of an intermediate draft only.** Recovered B imports no such symbol; its lines 237–239 spell `const JOB_OBJECT_QUERY: u32 = 0x0004;` locally with the comment "windows-sys 0.61 does not export it from JobObjects, so spell the value with its name." Feature `Win32_System_JobObjects` is present in `Cargo.toml:101` (windows-sys 0.61.2, `Cargo.toml:84`). |
| `ensure_lineage_job()` called from `main.rs` | **Was true at `f7f23a47^`** (`src/main.rs:232`). Removed by `f7f23a47`. Current `src/main.rs` has no governor/lineage call (grep zero). |
| Two governors coexist | **Coexisted exactly one tree deep:** at `f7f23a47^`, `admit_spawn("direct")` (`external_finish.rs:696`) and `governor::admit(EnoexecReentry)` (`external_finish.rs:714`) sat in the *same function*; `admit_spawn("wrap")` (`path.rs:2830`) and `governor::admit(ShellWrap)` (`path.rs:2837`) likewise. Fluxling was governor-only; `external_inner.rs` was ungoverned (the O12 hole). |

Timeline (git log, this lane):

- `94ccd8d5` "chore: system-wide land" — `lineage.rs` added (`git log --follow`).
- `f7f23a47` (2026-12-13 12:37 −0700) "feat(executor): governor-only spawn
  authority; remove Job Object lineage lock" — **deleted `lineage.rs` (334L)**,
  removed `ensure_lineage_job` wiring (`src/main.rs`, `src/executor/mod.rs`),
  wired External at the `spawn_external_process` choke, hardened `admit()`
  fail-closed. Commit-message rationale: Job Object = "lock-shaped primitive
  deprecated by forkless doctrine"; env counters "demoted to advisory liveness
  signals". (Green claims in that message — `cargo test governor+shell_wrap_depth
  5/5`, build rc0, live probes — are the captain's record; this design-only lane
  did not re-run cargo, per serial-single-cargo discipline.)
- HEAD `87798243` — governor-only tree, **except** the legacy counters still
  veto *before* governor admission at two funnels (see §2). That unfinished
  half is what this doc sequences.

So O9's question is no longer "which of two live governors wins?" It is:
(1) ratify-or-partially-reverse the `f7f23a47` deletion of the kernel backstop
on the merits, and (2) finish demoting the counters from comment-only demotion
to code-level demotion. B below means the recovered `f7f23a47^:src/executor/lineage.rs`
(334 lines, read whole from git history into artifact
`lineage-pre-f7f23a47.rs`). A means current `src/governor.rs` (700 lines, read whole).

---

## 1. Overlap matrix (mechanism × A governor × B lineage)

| Mechanism | A — `src/governor.rs` (lease) | B — `lineage.rs` @`f7f23a47^` (Job Object) | Surviving counters (current tree) |
|---|---|---|---|
| **Depth bounding** | Per-class caps in `SpawnKind::depth_cap` (`governor.rs:86-99`): HookLookup 1, EnoexecReentry 4, ShellWrap/External/InternalStage 8 (`HARD_DEPTH_CAP`, `:57`). Depth from stack→token→legacy-max (`current_lineage`, `:278-297`). | **None.** No depth concept; header (`lineage.rs:36-39`) explicitly leaves nesting to the counters as "liveness signals". | `SCRIPT_WRAP_DEPTH_MAX=8` (`path.rs:2801`); `DIRECT_SCRIPT_DEPTH` cell (`external_finish.rs:18`). |
| **Cycle detection** | **Yes — unique capability.** `(kind,image)` ancestor repeat via token pairs `eventhash.imagehash` (`Lease::token`, `:182-199`) + in-process `images_by_hash` (`:525-552`). Catches `"$0"` recursion at level 2, a→b→a alternation. External kind exempt (`cycle_checked`, `:111-119`). | **None.** Same-image repeat invisible; only budget exhaustion eventually refuses, unnamed. | None (count-only; distinct-image chains and self-recursion indistinguishable). |
| **Budget: rate** | Pacemaker token bucket, per-process thread-local: cap 256, refill 64/s, weighted kinds (`:101-108`, `:396-419`). "Swarm-wide bucket is a phase-2 daemon concern" (`:371-374`); O13. | Sliding-window ledger: 48 spawns/60s per lineage name, counted from `%TEMP%/forkless-lineage/<name>.ledger`, cross-process by file (`:59-60`, `:96-124`). True aggregate; third ledger format. | None. |
| **Budget: breadth (live processes)** | **Blind cross-process.** Per-process, per-thread bucket; depth-1 × 1000 siblings in *other* processes (or other threads) invisible. Slice-1 honest scope (`:394-395`). | **Kernel-enforced.** `JOB_OBJECT_LIMIT_ACTIVE_PROCESS` hard 64 (`:55`, `:212-213`); soft admit-deny at live `ActiveProcesses ≥ 16` queried per `admit_spawn` (`:57`, `:122-124`, `:232-264`). Counts non-cooperating descendants too. | None. |
| **Kill / reap ownership** | **Never kills** (`:34-36`): admission-only; reaping by lease lineage is host/operator work over governor records. Executor job control owns waits/kills of spawned children. | **Never kills.** Flag set is exactly `JOB_OBJECT_LIMIT_ACTIVE_PROCESS` (`:212`) — no `KILL_ON_JOB_CLOSE`, no breakaway flag. Handle intentionally leaked (`OnceLock`, `:191-192`). | n/a (refuse-before-spawn only). |
| **Cross-process propagation** | `FORKLESS_GOV_TOKEN=v1:<depth>:<head>:<pairs>` env (`:42-45`, `:182-199`), written at every funnel. `CHAIN_CAP=8` (`:54`). **Forgeable:** any child can rewrite its env copy to `v1:0:0:` and reset depth+ancestors — env is Execution-Environment data (B's own header argument, `lineage.rs:5-8`, applies to A too). | Kernel job membership: children inherit the job; name rides `FORKLESS_LINEAGE_JOB` env (`:53`) for accounting queries. Stripping the env name blinds `admit_spawn` (fail-open, `:149-151`) and re-rooting fails assignment — **but the ancestor kernel cap still counts the processes** (membership is not env-carried). Non-breakaway by construction (no flag), so `CREATE_BREAKAWAY_FROM_JOB` children cannot escape. | Depth envs (`FORKLESS_SCRIPT_WRAP_DEPTH`, `FORKLESS_FLUXLING_HOOK_DEPTH`): ambient, resettable by any child; governor header (`:6-8`) already names this flaw. |
| **In-process re-entry (same pid)** | **Yes.** Thread-local lease stack (`push_current`/`pop_guard`, `:234-273`) + token in `shell_state.env_vars`; cycle+depth apply at the ENOEXEC choke without any process creation (`external_finish.rs:703-729`). | **Blind.** Header admits it (`:36-39`): "the in-process spinner creates no new processes, so no OS counter can see it." Ledger appends per re-entry would refuse only at 48-in-60s — likely after stack exhaustion. | `DIRECT_SCRIPT_DEPTH` cell is the *only* pre-governor same-pid bound; still checked first today (`external_finish.rs:687-695`). |
| **Deny observability** | Typed `DenyReason` (`:125-157`) + JSONL ledger lines (`deny/reason/cycle/depth-cap/budget-exhausted`, `:504-562`, `:580-587`). Refusal at caller carries reason string (126 + `reason.as_str()`, `external_finish.rs:715`, `external_inner.rs:5668-5674`). | Bare `bool`. Refusal recorded only as `refused-<kind>` ledger line (`:156`). Caller cannot distinguish breadth vs rate vs depth. | Silent `None` fallthrough (wrap cap) or generic 126 string ("script recursion depth exceeded", `external_finish.rs:691`). No ledger. |
| **Failure mode** | **Fail-closed.** RefCell re-entry → `DenyReason::Internal`, never permit (`admit`, `:457-465`). Disabled-governor asymmetry: External pacemaker-only, re-entry classes deny `Disabled` (`:474-509`). | **Fail-open.** No job env → admit (`:149-151`); `OpenJobObject` failure → `active=None` → budget leg false (`:122-124`); assignment failure → silent degrade (`:184-190`). | Fail-open by forgery (unset env ⇒ depth 0), except where legacy env still *adds* via max-floors (see §2). |
| **Platform scope** | Portable (env token + thread-local). | `#[cfg(windows)]` real code; unix stub no-op (`:196-197`). No unix backstop exists. | Portable. |

### Mechanism notes (evidence, not comments)

1. **Counters are demoted in prose, still veto-first in code.** `path.rs:2825-2828`
   computes `depth = legacy_depth.max(lineage.depth)` and returns `None` at
   `depth >= SCRIPT_WRAP_DEPTH_MAX` *before* `governor::admit` (`path.rs:2833-2837`) —
   a legacy-only depth-8 chain is refused silently, no ledger line, no typed
   reason, governor never consulted. `external_finish.rs:687-695` runs
   `direct_script_depth_exceeded()` (legacy env base + `DIRECT_SCRIPT_DEPTH` cell,
   `:36-43`) before governor admission at `:705`. Three different depth formulas
   coexist: path = `max(legacy, token)`; direct = `legacy-env + cell` (token depth
   ignored!); fluxling = `current_lineage().depth` (which itself maxes legacy envs
   when no token/stack, `governor.rs:287-297`) plus a separate legacy arm
   (`fluxling_hook.rs:44-49`). This is the live dual-governor residue.
2. **Path funnel admits before resolving the shell.** `shell_wrapped_command`
   calls `admit` (`path.rs:2834`) before `find_shell`/`current_shell_processor`
   lookup (`:2839-2857`); if both are `None` the lease is propagated+spent but
   never executed/delivered. Phase counters make it visible (propagated≠executed)
   — by design — but pacemaker tokens are spent on a no-spawn. Reorder in §4 S1.
3. **`mark_executed` asymmetry.** `admit` is `try_with`-guarded fail-closed
   (`governor.rs:458-464`); `mark_executed`/`current_lineage`/`stats` go through
   `with_governor` → `borrow_mut()` **panic** on re-entry (`:379-384`, `:601-602`).
   No current re-entry path calls them re-entrantly (ledger append does no
   admission), but the fail-closed claim covers exactly one entry point.
4. **External marks executed at choke head.** `spawn_external_process` stamps env
   and calls `mark_executed` (`external_inner.rs:5677-5678`) before downstream
   fd-delivery/spawn mechanics in the same fn — executed counts attempts at the
   choke, not confirmed spawns. Acceptable if documented as such; governor doc
   (`:443-445`) says "once the child actually exists". Drift, minor.
5. **`InternalStage` is a dead variant.** `SpawnKind::InternalStage` appears only
   inside `governor.rs` (decl `:66`, arms `:79/:97/:105/:117`); no funnel admits
   it. Pipeline stages are de-facto `External` via the `external_inner.rs` choke
   (comment `:5652-5658`). `governor::stats()` likewise has **zero callers** in
   `src/` (grep) — phases are metered, nobody reads them except tests; the JSONL
   ledger is the only live read surface.
6. **Chain truncation is harmless today — by arithmetic.** All class caps ≤ 8
   (Hook 1, Enoexec 4, rest 8) and `CHAIN_CAP=8` (`:54`): a repeat-image cycle
   must recur within the retained window before the depth cap denies anyway
   (a→b→a spans 3 events). If any cap is ever raised above 8 without raising
   `CHAIN_CAP`, cycle detection silently windows. Name the coupling in code.
7. **B's soft/hard two-tier was its best idea and its worst interface.** Kernel
   hard 64 (refuse regardless of cooperation) + soft 16 (admit-deny with backend
   count) measures *effect*, not request shape (`lineage.rs:9-13` — the
   OverReach argument is correct). But as a second, fail-open, bool-returning
   authority beside a fail-closed typed lease at the same choke, the pair was
   unmaintainable: divergent failure modes, divergent ledgers, divergent depth
   owners. `f7f23a47` deleted the right *shape*.

---

## 2. Keep / kill / merge verdict per mechanism

| # | Mechanism | Verdict | Rationale |
|---|---|---|---|
| 1 | Governor lease core (`admit`/`Lease`/`DenyReason`/phases/JSONL ledger) + its 4 wired funnels (HookLookup `fluxling_hook.rs:118`, ShellWrap `path.rs:2834`, EnoexecReentry `external_finish.rs:705`, External `external_inner.rs:5661`) | **KEEP — sole semantic authority** | Only design with named denies, cycle detection, fail-closed admission, causal records. Already the committed direction (`f7f23a47`). |
| 2 | Causal cycle deny (ancestor image-hash) | **KEEP** | Unique capability; neither B nor counters can express it. The `"$0"` same-pid recursion (one process, unbounded stack) is invisible to every process-counting mechanism. |
| 3 | Per-class depth caps inside governor | **KEEP** (absorbs counter caps) | ShellWrap cap 8 == legacy `SCRIPT_WRAP_DEPTH_MAX` 8 by construction (`governor.rs:55-57`); Enoexec cap 4 is *stricter* than the old shared 8. One depth oracle replaces three formulas (§1 note 1). |
| 4 | Pacemaker bucket (per-process) | **KEEP interim** | Honest slice-1 scope. Cross-process aggregation is O13 (daemon), explicitly out of O9. Do not let O9 grow a second rate store to compensate (§2 #7). |
| 5 | Job Object hard active-process ceiling (`HARD_ACTIVE_PROCESS_CAP=64`, `JOB_OBJECT_LIMIT_ACTIVE_PROCESS`) | **MERGE BACK — as governor-internal kernel backstop (§4 S4), gated** | The one property neither A nor counters possess: a tamper-proof breadth bound. Kernel counts descendants of non-cooperating children that forge/strip `FORKLESS_GOV_TOKEN`; a forged token resets A completely (`v1:0:0:`), it cannot reset the kernel counter. Steelman of deletion: `f7f23a47` calls it "lock-shaped" — a Job Object is not a lock (no mutual exclusion, no waiting; it is a kernel counter with refusal). The conflation is the deletion's weak point. The deletion's strong point — kill the *parallel bool authority*, not necessarily the kernel primitive — stands. Hence merge-back *under* governor, never beside it. Conditions in §4 S4. |
| 6 | B's soft-budget admit (`admit_spawn` bool, `ActiveProcesses ≥ 16` deny) | **KILL as interface; MERGE the number** | Bool deny is unobservable and fail-open off-job contradicts fail-closed doctrine. The *value* 16 survives as a typed `KernelCap` deny inside `admit_inner` (S4), counted with budget denies. |
| 7 | B's `%TEMP%` ledger + 48/60s sliding window | **KILL** | Third ledger format; file shared/swizzled by name in `%TEMP%` is the weakest link (any process can truncate it — it is a *rate* store any child can reset by deleting the file). Cross-process rate belongs to O13's daemon, not a temp file. Governor JSONL is the sole ledger. |
| 8 | `ensure_lineage_job()` standalone wiring (`main.rs:232`, `mod.rs` re-export) | **KILL as-is; REBORN in S4** | Root-creation semantics were correct (silent-degrade when host already confines the process — kilo/VS Code jobs — `:163-168`, `:184-190`). If S4 lands, the call returns at the same `run_main` site as `governor::backstop::ensure()`, cfg(windows), no-op stub elsewhere (B's `:196-197` shape). |
| 9 | `FORKLESS_SCRIPT_WRAP_DEPTH` as authority (path pre-check veto) | **KILL authority (S1); KEEP reader floor; KILL writers (S2, census-gated)** | Pre-check vetoes silently before the typed authority (§1 note 1) — worst of both: counter's blindness + governor's invisibility. Reader floor in `current_lineage` (`governor.rs:287-297`) keeps mixed-version lineages bounded during the window. |
| 10 | `DIRECT_SCRIPT_DEPTH` cell + guard + `direct_script_depth_exceeded()` | **KILL (S1)** | Governor stack lineage + token supersede it at the same choke; its formula even disagrees with the other two funnels (ignores token depth). Three artifacts, one funnel, zero unique coverage once S1 lands (TDD-1 proves it). |
| 11 | `FORKLESS_FLUXLING_HOOK_DEPTH` authority (`hook_depth()` + `enabled()` legacy arm) | **KILL authority + writer (S1/S2); reader floor stays via `current_lineage`** | HookLookup cap 1 in governor (`governor.rs:90`) already encodes "never chain"; `enabled()` governor arm (`fluxling_hook.rs:44-46`) suffices. Test at `fluxling_hook.rs:207-217` must be rewritten to governor form (S1). |
| 12 | Kill/reap ownership: governor never kills; no `KILL_ON_JOB_CLOSE` ever | **KEEP (both designs already agree)** | B's exact flag discipline (`lineage.rs:212`, ACTIVE_PROCESS only) is preserved verbatim in S4. Kill-on-close would murder GNU-semantics background jobs that outlive the shell. Reaping stays with executor job control; lease lineage is the operator record (`governor.rs:34-36`). |
| 13 | `SpawnKind::InternalStage`, `governor::stats()` surface | **WIRE OR DELETE (S3/S6)** | Dead variant + caller-less stats are fake surfaces. S3 decides by choke-coverage audit; S6 keeps `stats()` only if a `forkless governor` verb/heartbeat reader is chartered (O13), else delete. O9 does not charter it. |

**One-line verdict:** governor owns semantics (depth, cycle, budget, typed
denies, ledger); the Job Object, if it returns, owns *only* the kernel
breadth backstop as a governor-internal input — never a second admission
path; counters/env-depths die as authorities and survive only as compat
reads until the mixed-version window closes. `f7f23a47`'s deletion of B is
**ratified as convergence step 1 (already executed)**; S4 is a *new*,
narrower reinstatement spec, not a revert.

---

## 3. Single-admission-core refactor plan (sequenced, exact sites)

Principle: at every funnel there is exactly one question — `governor::admit`
— and exactly one depth oracle — `governor::current_lineage` (or its env-map
variant). Backstop state (S4) is consulted *inside* `admit_inner`, never at
call sites. Each step: test first (RED→GREEN per tdd-first), smallest diff,
serial cargo (one build at a time), exact-path commit by captain.

### S1 — Unify the depth oracle; delete veto-first counters *(the remaining dual-governor residue)*

- `src/governor.rs`: add pure
  `pub fn lineage_from_env(token: Option<&str>, legacy_depths: &[Option<usize>]) -> Lineage`
  (stack-free core of `current_lineage`, `:278-297`); `current_lineage` delegates.
  Needed because `path.rs` reads lineage from the *env_vars map*, not process env.
- `src/executor/path.rs` `shell_wrapped_command` (`:2803-2858`):
  - delete `legacy_depth` local + `max()` + pre-check (`:2812-2828`); build lineage
    via `lineage_from_env(env_vars.get(GOV_TOKEN_ENV), &[env_vars.get(SCRIPT_WRAP_DEPTH_ENV).and_then(parse)])`;
  - reorder: resolve `find_shell`/`current_shell_processor` **before** `admit`
    (kills the wasted-lease path, §1 note 2); admit stays the last gate before
    `Command` construction; deny → `None` (fallthrough semantics unchanged);
  - keep dual env writes in this step (writers die in S2).
- `src/executor/external_finish.rs` `execute_direct_shell_script` (`:674-729`):
  - delete breaker block (`:687-695`), `direct_script_depth_exceeded` (`:36-43`),
    `DirectScriptDepthGuard` (`:21-34`), thread-local `DIRECT_SCRIPT_DEPTH` (`:7-19`),
    guard entry (`:729`). Governor `admit(EnoexecReentry)` (`:705`) becomes the
    first and only gate; its DepthCap(4)/Cycle denies already produce the 126s.
  - update the stale comment at `:696-702` ("convergence … captain's integration
    call") — this step *is* that call.
- `src/executor/fluxling_hook.rs`: `enabled()` (`:39-57`) delete legacy arm
  (`:47-49`); delete `hook_depth()` (`:32-37`) after grep confirms no other caller.
- Tests (write first):
  - TDD-1 (§5) unit + integration legs.
  - Rewrite `path.rs::shell_wrap_depth_circuit_breaker` (`:5653-5683`, windows-only,
    currently pure-legacy fixture — env contains only `SCRIPT_WRAP_DEPTH_ENV=8`
    and asserts `None`): new fixture carries `FORKLESS_GOV_TOKEN` at depth 8
    (built via a real `Lease::token()`), asserts `None` from governor DepthCap path;
    legacy-only fixture asserts *floor still binds* (depth-only lineage, no cycle
    credit) — pins compat behavior before writers die.
  - Rewrite `fluxling_hook.rs::hook_depth_guard_disables_reentry` (`:207-217`) to
    governor form: token at depth ≥1 (or in-process stack) disables; legacy-env-only
    still disables via floor (reader preserved).

### S2 — Delete legacy writers (census-gated)

- `src/executor/path.rs:2842,2851`: remove `command.env(SCRIPT_WRAP_DEPTH_ENV, …)`.
- `src/executor/fluxling_hook.rs:127`: remove legacy depth env write.
- **Gate (hard):** live-binary census first — enumerate deployed forkless copies
  (`~/.local/bin/gash/{bash,sh}.exe` family, `/usr/bin/bash.exe` copy, PATH
  `forkless.exe`, `target/{debug,release}`) with versions; writers die only when
  every copy that can parent a child is ≥ S1. Readers (S1 floor) stay regardless.
- Test: `path.rs` wrap test asserts child env contains `GOV_TOKEN` and *not*
  `SCRIPT_WRAP_DEPTH`; fluxling test likewise.

### S3 — `InternalStage`: wire or delete (decided by audit, not preference)

- Audit: do pipeline-stage spawns funnel through `spawn_external_process`
  (`external_inner.rs:5661`, comment `:5652-5658` claims simple/env/pipeline)?
  Grep stage spawners (`src/executor/pipeline_stages.rs`, `pipeline_exec.rs`) for
  `Command` construction bypassing that choke.
- If covered → stages stay `External`; **delete** `SpawnKind::InternalStage` +
  arms (`governor.rs:66,79,97,105,117`). Dead variant ships never.
- If a bypass exists → admit `InternalStage` at that spawner (cycle-checked,
  weight 2 — arms already correct) and add a stage-admission test.
- Either outcome: `grep InternalStage src/` returns only governor arms or
  governor+spawner — no third state.

### S4 — Kernel backstop resurrection under governor *(optional; captain call; spec-ready)*

Restore a slimmed B **inside** the governor's authority boundary:

- New/restored `src/executor/lineage.rs` containing *only* B's kernel pieces,
  recovered verbatim where possible: `ensure_lineage_job` (`lineage.rs:169-197`
  incl. unix stub), `create_lineage_job` (`:199-229`, ACTIVE_PROCESS flag only),
  `active_processes` (`:231-264`, local `JOB_OBJECT_QUERY` const workaround kept —
  windows-sys 0.61.2 does not export it). **Deleted from B:** `admit_spawn`,
  ledger path/window machinery (`:80-161`), soft/hard consts move to governor.
  `Cargo.toml:101` feature already enabled — no Cargo change.
- `src/executor/mod.rs`: restore `pub(crate) mod lineage;` + `pub use lineage::ensure_lineage_job;`
  (site removed at `f7f23a47`, diff artifact lines 17/25).
- `src/main.rs` `run_main`: restore the call at the exact removed site
  (pre-deletion `main.rs:232`, before command dispatch). This is *root creation
  only* — not admission.
- `src/governor.rs` `admit_inner` (`:467-597`): after cycle check (`:525-552`),
  before pacemaker (`:553`): consult backstop —
  `if crate::executor::lineage::kernel_active().map_or(false, |n| n >= SOFT_ACTIVE_BUDGET) { deny }`
  with new `DenyReason::KernelCap { kind }`, `as_str()="kernel-cap"`, ledger deny
  line in existing format, counted in `denied_budget` (stats tuple shape unchanged;
  ledger string distinguishes). Constants move here: `SOFT_ACTIVE_BUDGET=16`,
  hard cap stays at job creation (=64). Test seam: `#[cfg(test)]` override cell for
  `kernel_active()` so the deny is unit-testable without a real job.
- Tests: resurrect B's `job_limit_roundtrips` (`lineage.rs:309-333`) verbatim;
  new `kernel_cap_denies_before_pacemaker` (seam returns 16 → `Err(KernelCap)`,
  `denied_budget` incremented, pacemaker untouched); degradation test: seam `None`
  (off-job / host-confined) → governed admission proceeds (backstop never *permits*,
  it only adds a deny — semantics above governor remain fail-closed on governor's
  own checks... note: this reintroduces one fail-open *leg*, deliberately: the
  backstop is a breadth ceiling, not a liveness requirement; governor checks still
  bind. Documented asymmetry, accepted.)
- Platform: windows only; unix `kernel_active() -> None` (cgroup v2 / `PR_SET_PDEATHSIG`
  analog is a future oddity, not O9).

### S5 — Close the window: delete legacy readers *(later oddity, time-gated)*

- `src/governor.rs`: delete `LEGACY_HOOK_DEPTH_ENV`/`LEGACY_WRAP_DEPTH_ENV` consts
  (`:48-49`) + floor arm in `current_lineage` (`:287-297`).
- `src/executor/path.rs`: delete `SCRIPT_WRAP_DEPTH_ENV`/`SCRIPT_WRAP_DEPTH_MAX`
  (`:2800-2801`) (all readers die in S1/S2 except the floor feed — S5 removes it).
- Gate: one release cycle post-S2 **and** census shows zero pre-token binaries in
  live lineages. Until then readers stay — they cost one `max()`.

### S6 — Stats surface (no-op decision recorded)

`governor::stats()` (`:620-631`) has no caller. Either charter a
`forkless governor` verb (O13 heartbeat territory) or delete the fn + counters
surface tests. O9 verdict: **keep fn, charter nothing** — deleting metered-phase
state to save 12 lines would break the O13 spec; leaving a caller-less pub fn is
the smaller evil, noted here so it is a decision, not drift.

### Backward compatibility — mixed-version lineages

Token format is **frozen at v1** for this plan: `parse_token` splits with
`splitn(4, ':')` (`governor.rs:300`), so any new field would land inside the csv
tail and misparse in old binaries. S4 needs no token change (kernel state is
out-of-band) — a structural advantage of the merge-back shape. Any future format
change requires a `v2:` bump with v1 tail-parse preserved (existing bare-hash
tolerance at `:309-321` is the pattern).

| Parent → Child | Behavior | Bound? |
|---|---|---|
| new → new | Token chain; cycle+depth+pacemaker (+kernel S4) | Full |
| new → old (pre-S2 binary) | Old child reads legacy envs — **still written until S2 census gate**; reads no token | Old logic only; bounded by legacy caps. This is why writers outlive readers (S2 after S1). |
| old → new | Old parent writes legacy depth only; new child floor-reads it (`max` semantics) | Depth-bounded, **no cycle detection** (no pairs). Known window residual; fail direction is still bounded. |
| forged token (adversarial child writes `v1:0:0:`) | Depth/ancestors reset | **Unbounded by governor alone.** Kernel backstop (S4) is the only leg that survives forgery. Threat-model statement: governor bounds *buggy* scripts; backstop bounds *adversarial* descendants. |
| `FORKLESS_NO_GOVERNOR=1` in lineage | External pacemaker-only; re-entry classes deny `Disabled` (`governor.rs:474-509`) | Embedder opt-out, footgun by design (scripts unusable, externals shaped). Unchanged by this plan. |

`CHAIN_CAP` coupling (must be coded, S1 comment): if any `depth_cap` is raised
above 8, raise `CHAIN_CAP` in the same change or cycle detection windows silently.

---

## 4. TDD-1 contract test spec

**Contract (one test, both designs must pass):** *a self-recursive script is
denied by name before any depth cap is reached.*

```text
test_self_recursive_script_denied_by_name_before_depth_cap
```

### Leg 1 — unit (governor API, token roundtrip)

```text
reset_for_test()
root = Lineage::default()
a = admit(EnoexecReentry, "selfcall", root)        -> Ok, a.depth == 1
parent = parse_token(a.token())                     // cross-process shape, not stack
b = admit(EnoexecReentry, "selfcall", parent)
assert b == Err(DenyReason::Cycle { kind: "enoexec-reentry", image: "selfcall" })
assert attempt_depth(parent) + 1 == 2  <  cap(EnoexecReentry) == 4
assert stats() == denied_cycle:1, denied_depth:0   // name fired, cap untouched
assert admit(EnoexecReentry, "other", parent).is_ok()   // distinct image admitted
```

This is `governor.rs::cycle_in_ancestor_chain_is_denied` (`:659-672`) promoted
to contract: it already passes on current tree; O9's demand is that it *remain*
the contract through S1–S4 (i.e., counter deletion must not regress it, and the
S4 backstop must not preempt it — kernel deny at depth 2 would fail the
`denied_depth:0`/reason assertions, ordering `admit_inner` cycle-before-kernel).

### Leg 2 — integration (the incident shape, same-pid ENOEXEC)

Fixture: temp script `selfcall.sh` whose body invokes itself by path
(`"$0"`), executed through `execute_direct_shell_script`
(`external_finish.rs:674`) — the 2026-12-13 one-process spinner shape.

Assertions:
1. Exit status 126.
2. Stderr contains `governor denied script re-entry (cycle)`
   (format at `external_finish.rs:713-717`) — **and does not contain**
   `script recursion depth exceeded` (`:691`): the by-name deny fires first.
3. No child processes exist after deny (same-pid path; assert via process
   snapshot count delta 0).
4. Wall-clock bounded (test timeout; the pre-governor shape spun forever).

### Why B alone fails this contract (discrimination proof)

On the `f7f23a47^` tree with `admit_spawn` only: at recursion depth 2 the kernel
active count is ~1 and the 60s window count is 2 — `admit_spawn("direct")`
returns `true` (`lineage.rs:148-161`); the bool carries no image/reason, so
`DenyReason::Cycle{image}` is unrepresentable; same-pid recursion creates no
processes for the kernel to count at all. **RED by construction** on all three
assertions. The backstop-only design cannot pass TDD-1; the composite passes
because the governor leg owns the name deny. This is the formal justification
for verdict #5's shape (backstop *inside* governor, never instead of it).

### TDD-1b — depth-cap observability (sequenced twin, RED today)

Distinct-image chain a→b→…→h (8 distinct ShellWrap images, no repeats):
at the cap, `shell_wrapped_command` must refuse **via governor DepthCap with a
ledger deny line**. Today the legacy pre-check (`path.rs:2826-2828`) refuses
silently first — RED. Green after S1. (ShellWrap deny still surfaces as `None`
fallthrough at this funnel by design; the ledger line is the observability.)

### TDD-1c — kernel breadth (only if S4 is chartered)

`kernel_backstop_bounds_breadth` (`#[cfg(windows)]`): root under
`ensure_lineage_job`, fan out trivial sleep-children past the hard cap;
assert kernel refuses spawn #65 and governor ledger shows `kernel-cap` denies
from #17 (soft) onward, while a depth-2 selfcall still denies `cycle` (TDD-1
ordering preserved under backstop).

---

## 5. Residuals / spawned oddities (named, not buried)

1. **Token forgery** (§2 #5, §3 matrix): governor alone does not bound an
   adversarial child. If S4 is declined by captain, this residual must be
   accepted explicitly in `governor.rs` header — currently silent.
2. **`mark_executed` panic path** vs `admit` fail-closed (§1 note 3); unify on
   `try_with` in S1 opportunistically (3-line change, same test file).
3. **External `mark_executed` at choke head** (§1 note 4): executed counts
   choke attempts. Either move the mark to post-spawn or amend the doc comment
   (`governor.rs:443-445`) to say "attempted at choke". Captain's call in S1.
4. **Ledger hygiene:** per-event open-append-close (`governor.rs:421-434`),
   no rotation, multi-process interleaving possible. Fine at slice-1 rates;
   O13 daemon owns the real store. Unbounded growth under a deny-storm is a
   named residual (B's ledger had the early-break read guard, `:112-117`;
   governor ledger is write-only-append — disk-fill under attack is possible
   when `FORKLESS_GOV_LEDGER` is set; unset by default).
5. **External depth cap 8 false-positive surface:** legitimately deep toolchains
   (cargo test → shell → script → script, cited `path.rs:2797-2799`) sit near
   the cap; raising it triggers the `CHAIN_CAP` coupling (§3). Watch under
   suite runs; not O9 to retune.
6. **Unix has no backstop** (B stub, A portable): breadth on unix remains
   governor-depth+pacemaker only until an O13-era cgroup/pdeathsig design.
7. **O12 remainder:** External choke landed in `f7f23a47`; S3 audit closes the
   InternalStage question. O11 (hook timeout unenforced — `fluxling_hook.rs:198-200`
   `hook_timeout()` exists, `suggest()` reads to EOF with no deadline) is a
   sibling lane, untouched here.

---

## Provenance (artifacts whole, this lane)

All under `C:/Users/snackyslaptop/AppData/Local/Temp/kilo/hypero9-20261213/`:
`squawk-hello-001.log` (hello seq `…0609`), `git-status-forkless.log` (1995L),
`git-worktrees.log`, `f7f23a47-stat.log`, `forkplan-status.log`,
`lineage-pre-f7f23a47.rs` (335L incl rc line — B read whole),
`f7f23a47-main-mod.diff`, `pre-deletion-lineage-callsites.log`,
`pre-deletion-governor-callsites.log`. Whole-file reads this lane:
8 mandated skills; `src/governor.rs` (700L); `docs/governor-mutation-2026-12-13.md`
(127L); `src/executor/fluxling_hook.rs` (239L); recovered lineage (above);
regions: `path.rs:2790-2874,5640-5699`, `external_finish.rs:1-60,665-774`,
`external_inner.rs:5640-5704`, `Cargo.toml:75-119`. Windows-sys registry source
path was not sampled (glob miss) — the `JOB_OBJECT_QUERY` export claim rests on
B's own comment + recovered import list, labeled as such in §0.
[INFERENCE] S4's soft-16-under-governor preserves B's effective breadth
behavior — inferred from B's predicate (`lineage.rs:122-124`), not measured;
TDD-1c is the proving test if chartered.

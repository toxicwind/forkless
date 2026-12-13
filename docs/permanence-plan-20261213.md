# PERMANENCE — maximal plan (2026-12-13)

Objective: make every fix from the 2026-12-13 session (and the forkless
execution layer generally) **permanent** — encoded in code-owned contracts,
built into artifacts, installed live, and continuously probed — and advance
the execution architecture to the cutting edge via the seven-route race
(SEEDJOB → Phoenix → ONE-NODE/CARAT → Frozen Lease/PULSE → CONCIERGE),
benchmarked latency-first against the current pattern.

This plan is maximal by design: every layer, every repo, every residual.
Slices are ordered by dependency, not by ease. Nothing here is optional
flavor; items marked BLOCKED are decisions, not deferrals.

---

## 1. Governing constraints (non-negotiable)

1. **Standing rule (both AGENTS.md, line 1):** stream live to complete log
   artifacts; batch/async/parallel/threaded; race redundant approaches,
   first valid wins; fail fast; explicit timeout on every call; verify once
   at the end with raw output. Never truncate/slice output in any form
   (head/tail/cut/sed on logs or code) — read artifacts whole.
2. **Monadic rerouter doctrine:** every refusal becomes a rewrite or
   reroute with a viable path (127→fluxling candidates, ssh→rsh reroute,
   shape→run-fast, suppress→labelled cut). Bare refusals are defects.
   Escape hatches are env opt-outs only (`FORKLESS_SSH_PASSTHROUGH=1` etc.).
3. **`.md` is a bandaid:** contracts live in typed code (`face_spec.rs`,
   dispatch tables, tests, probes). Docs are generated from code or are
   explicitly non-normative history. A prose claim with no probe is a bug.
4. **Hot-patch rule:** patch live in place → prove live → commit scoped →
   build real artifact → install → re-prove from a fresh spawn. Four states
   (patched / committed / built / installed+verified); anything less is a leak.
5. **No guessing semantics:** GNU C citations (`file:line function`) + WSL
   GNU Bash 5.3 script-file baselines before engine edits (forkless AGENTS.md).
6. **No VS Code restart as a crutch:** binary swaps via rename are picked up
   by per-call spawns; restarts only where the running image truly locks
   (extension host). Prefer rename-swap + next-spawn verification.
7. **Interrupt doctrine:** user cancelling a tool call + new message is
   steering, never evidence of EOF/bug. Fold in, continue.

## 2. Verified current state (2026-12-13, live probes this session)

| Surface | State | Evidence |
|---|---|---|
| forkless repo | `main == origin/main` at `fe854fa2`; dirty only `.corral/`+`.smithers/` run artifacts (staged by hyper diag) | `git status -sb`, log |
| forkless binary | debug == installed (md5 `899c71ad…` both) | md5sum |
| forkless slices | S2 cmd-double-slash PASS, find-path PASS, which PASS; sill ledger 76/108 (93 fresh-run) | sill rerun logs |
| forkless fd-table | P1–P12 byte-identical to GNU `.right` (WSL-verified) | fd-table.sh run |
| kilo repo | `6223b3de2b`+`2653dbc3d2` pushed to fork; `main` ahead 26 vs upstream origin (fork commits, by design); dirty = unrelated agent work (`encoding.ts`, `text-stream.ts`, `shell.ts`, `webfetch.ts`) — do not touch | git status/log |
| kilo VSIX | single install `4c519dc467` (windowless git fix); `kilo-vsix-apply` retires stale installs itself (`267a21e0b9`) | ls + .obsolete |
| omp tree | detached HEAD `05824a3f1c` (rebase landing), 39-file dirty set = lane-captured patches, launcher-managed | git status |
| patch lanes | unified tool `--lane kilo\|omp` live; lanes.json sync map committed; kilo manifest synced; omp manifest sha256 | patch-lane status both lanes |
| pens limine | `default_entry: 3`, kelpie render byte-identical to live, `BootOrder 0003,0001` proven fallback first | probe this session |
| pens services | logind/sshd/userdbd active, homed off by design, 0 failed units, `running` | probe |
| pens argos | kelpie indexes live (7 subtrees), search returns hits; warmer includes kelpie | argos search |
| pens subrepos | kelpie `713e8ce`, flux `cb8192e`, olympus `bebe761dd`, control-plane `9fca8e67b`, agentic-moment `e104387` (pointer sync owed, §S8) | probe |
| dedi | `sdb1` 1.9T xfs mounted `/mnt/dedi-data` + `/root/mnt/dedi-data`, fstab-persistent; toxic user absent (root@public-IP only) | probe |
| watcher | v2 full-log: corrected-route firing on forkless spawns; remaining legacy = built-in-Git `git.exe←Code-Insiders` bursts + kilo.exe git spawns + 1 wscript/norun hop | work-watch-v2.log |
| hyper (local) | CORRAL copied to `C:/dev/control-plane/product/corral`, `hyper` launcher works (`--help` rc0), jj 0.48.0 installed; live run still failing at `HAS_OMP=false` detection (`omp` PATH probe) — binary `omp` symlink/copy added, relaunch pending | hyper-slice2.log (0 bytes — detached death) |
| kilo.db | integrity ok (45s check), 23 tables, WAL active, backend 401-in-7ms (alive) | check-db log |

## 3. Permanence invariants (each falsifiable)

I1. **One canonical copy per component.** Forkless, corral, fluxling, harness,
PAM/NSS config, limine generator: exactly one live path; mirrors are
*generated from* it or parked in a dated retired dir.
I2. **Every spawn is owned and windowless headless.** All process creation
funnels through one spawn path with `CREATE_NO_WINDOW` when headless,
job containment, and log/pipe discipline. No bare `Command::new` outside it.
I3. **Every face claim is probed.** `doctor` (FaceSpec-derived cells) +
shape-matrix tests are the contract; a claim without a passing probe cell
is deleted from the registry by construction in CI.
I4. **Every hot patch is in the 4-state ledger.** patched → committed →
built → installed+verified, visible in one report per slice.
I5. **Generated docs only.** `forkless-builtins.md`, help text, README fork
head: generated from registry/spec or explicitly historical. Hand-written
duplicates are deleted, not edited.
I6. **Single VSIX install invariant enforced by the installer itself**
(`kilo-vsix-apply` prune step, already shipped — extend verification to
fail the apply if >1 kilo dir remains after prune).
I7. **Submodule pointers in sync.** Pens parents (`flux`, `olympus`,
`agentic-moment`, `control-plane`, `kelpie`) point at the submodule commits
that carry today's fixes; `git submodule status` clean is a release gate.
I8. **No silent success.** Empty results, zero-byte logs, and green-noop
outputs (userland zero-install, doctor spec-echo, lsblk silent-empty) are
failures by construction: exit nonzero + named reason.
I9. **Full-evidence logs.** Every long job writes a complete log artifact;
verification reads it whole. Detached silent death (0-byte log) is itself
a reported defect class with a named owner.
I10. **Rerouter completeness:** audit every refusal/exit path in forkless,
Kairos, corral, kilo CLI spawn funnels; each maps to rewrite/reroute/pass-
through-with-explicit-reason. Bare refusals fail the audit.

## 4. Target architecture (cutting-edge sequence)

### L0 — Birth funnel (SEEDJOB, immediate)
All spawns through `spawn_whitelisted` extended with
`PROC_THREAD_ATTRIBUTE_JOB_LIST` (suspended create → assign job → resume):
atomic tree containment, no orphan window. Job pool (pre-associated, named
detached jobs), IOCP reactor owns deadlines/pipes/head-filter.
Removes: orphan grandchildren, pipe-hold hangs, per-shape spawn divergence.

### L1 — Normalized execution (ONE-NODE over Phoenix kernel)
One `Invoke` IR (util, argv template, env overlay, fd plan, ctx, effects,
resolve mode) compiled once, plan-cached by normalized shape, traced-JIT
fusion for hot builtin pipelines (`yes|head` = zero pipes/threads).
Capability negotiation picks cheapest valid face; structured refusal
(typed, single mapper to 127/126) replaces per-tree divergence.
Removes: direct/pipeline/capture/redirect/nested shape divergence.

### L2 — Typed contract kernel (CARAT)
FaceSpec generalizes to all utilities (not just 7 faces): capability rows,
digest-pinned external candidates, verifier-stamped dispatch table,
effect-handler kernel (only place fd/cwd/env effects occur). MPHF lookup.
Proof digest checked at load; unprovable table cannot dispatch.

### L3 — Daemon lease surface (Frozen Lease + PULSE)
Persistent `forklessd` (per-user ACL'd named pipe): snapshot registry
(probed once off critical path, FaceCards), plan cache, suspended-worker
lease pool, single IOCP reactor, dual-channel results (stdout byte-pure,
metadata sidecar — markers unrepresentable in data), spool files for
detached jobs (call returns ack+cursor, completion as resumable event),
MCP Streamable HTTP batched programs (1 turn = 1 program, distilled output).
Fallback: embedded mode when daemon absent (one-shot scripts unaffected).

### L4 — Intent layer (CONCIERGE)
Compiled intent DFA in-process (Tier-0 hash bypass for valid bash, <0.01ms;
intent paths <0.5ms p95 budget): plain words → canonical command, forgiving
operands (normalized once, echoed with gloss), self-teaching errors
(what/why/fix/learn, codes preserved), guided detach receipts (ticket, log
path, stop/show verbs), session client-class negotiation (TTY human / pipe
raw / agent envelope JSONL).

### L5 — Lane & release permanence
Unified patch-lane tool (kilo+omp mirrors, done) + `sync` subcommand for
literal-shared files + detached `verify` gate for both lanes; fluxling
fallback chain live-proven (pens smartapply completion — currently hangs,
see §S7). VSIX single-install invariant in installer. Release binaries
(thin LTO) built+installed+md5-verified. crates.io publish when token lands.

### L6 — Pens permanence
Limine: kelpie render check as a standing probe (in doctor-analog script).
Argos: execute dedupe plan (move-aside → restart → verify → delete after
soak); warmer covers kelpie + product trees; never park by size.
Auth: userdbd+NSS stays; homed migration only as its own planned slice
with console fallback (not in this plan's critical path).
Drives: `/mnt` + `drives/` refs + AGENTS §0 stay the map; dedi sdb1 mounts
verified by df probe in the standing check.

## 5. Vertical slices (dependency-ordered; each ends committed+built+verified)

### S1 — Kill the remaining pops at their roots (spawn graph completion)
Owner: forkless `path.rs`/`external_inner.rs`, kilo CLI `core/src/process.ts`
+ `cross-spawn-spawner.ts`, VS Code settings, `gitw.exe`.
- CLI funnel: `CrossSpawnSpawner.spawn` passes `windowsHide:true` (already
  line 459) — remaining `git.exe ← kilo.exe` pops come from Bun.spawn sites
  bypassing `AppProcess` (write.ts fixed `6223b3de2b`; audit ALL Bun.spawn*
  git sites repo-wide, no exemptions).
- Built-in Git: `git.path` → `gitw.exe` (shipped+tested), PLUS
  `git.autofetch=false`, `git.autofetchPeriod=180`, watcherExclude
  (shipped in settings). Verify: watcher 120s window shows zero
  `LEGACY conhost ← git.exe ← Code-Insiders` bursts post-settings-apply.
- norun/wscript hop: route `norun`/`hps` through forkless `nohup` face
  semantics (detached, log file) instead of wscript+cmd chain.
Gate: watcher v2 counts for a 5-minute window: LEGACY-cmd == 0,
LEGACY-conhost only from named remaining sources with owners filed.

### S2 — Sill 108 completion (65→76 done; close the tail)
Owner: forkless engine + `tests/conformance/sill/`.
- proc-kill-tree / proc-kill-orphan / proc-harness-timeout: reproduce with
  WSL baseline + GNU citations (wait.c/killpg semantics); these hang the
  suite — fix process-tree kill (depends on S3 Job Objects) or record
  perpetual-hang root cause with evidence, excluded by name not silently.
- int-editor/int-pager/int-npm-init interactive cases: classify
  environment-vs-engine with the triage ledger rule (pristine-rubash-identical
  = upstream gap, documented once).
Gate: rerun prints counts; every FAIL has C-citation or pristine-identical note.

### S3 — SEEDJOB birth funnel (L0)
Owner: `src/fd/windows_impl.rs` spawn funnel + `src/executor/path.rs`.
JobPool pre-associated to one IOCP; `JOB_LIST` attribute; suspended-create;
reactor deadlines (no 5ms polls); head as reactor filter (first-byte latency
= first completion); detached = fresh pipe pair → spool, never caller pipe.
Gate: benchmark probes 34–39 (grandchild kill ≤ bounds, detached EOF ≤1s,
head first-byte <300ms, minimal-PATH rc0, spawn median regression ≤5%)
+ Python invariant verifier (orphan-dead, pipe-hold-free) all green.

### S4 — ONE-NODE normalization (L1) over S3 kernel
Owner: `src/executor/{command_dispatch*,pipeline_exec,external_inner}.rs`.
Single `Invoke` IR; wrapper unwrapping (timeout/nohup/setsid = effects);
plan cache keyed on normalized shape; per-utility spec table owns help/
exit mapping at one choke point. Shadow-diff vs current executors, then
delete duplicate dispatch trees.
Gate: shape-matrix differential (direct/pipe/capture/redirect/env/command/
absolute/minimal-PATH/nested) tuple-identical across shapes; PlanId identical
per utility (trace-asserted).

### S5 — FaceSpec generalization + doctor gate (L2-lite, CARAT precursor)
Owner: `src/builtins/face_spec.rs`, `doctor.rs`, registry rows.
Extend rows to every emulated-external face (sleep, env, cat…); generate
shape-matrix test cases from rows (uncovered claim = compile-time test
failure); `doctor` exits nonzero naming broken cells; wire doctor into
`cargo test` gate + CI.
Gate: doctor 100% cells hold on clean tree; deliberate face break fails
doctor by name (spot-check protocol from TDD task).

### S6 — Daemon lease prototype (L3a, Frozen Lease core)
Owner: new `crates/forklessd` + thin shim in `forkless.exe` client mode.
Snapshot registry (boot-probed FaceCards), plan cache, suspended worker
pool (retire-after-one-job), single IOCP reactor, framed META channel
(markers never in data). Embedded fallback byte-identical for one-shot use.
Gate: Frozen suites A–H (session amortisation, inline tier, pipeline TTFB,
timeout tree-kill, PATH-empty 131/131, data purity byte-compare,
throughput guard ≤10% regression, cold-start break-even reported).

### S7 — Fluxling completion (hook + smartapply hang)
Owner: `src/executor/fluxling_hook.rs`, pens `flux/product/fluxling`.
- Hook: wired at CommandNotFound funnels (done 81e77181 lineage) — extend
  to `command`-prefix and pipeline-stage 127 sites; suggestion latency
  bounded (hook timeout), opt-out env documented in generated help.
- smartapply hang: root-cause (no socket + 1.6GB RSS = in-process loop):
  profile with py-spy/faulthandler dump on pens, fix or time-box with
  labelled failure. Until proven, fallback chain step is labelled
  NOT-PROVEN in lanes.json (never silent).
Gate: `hed` suggestion live (done), smartapply returns updated files for
the drifted-patch fixture within bound, or hang root-caused + timed-out label.

### S8 — Patch-lane unification completion + submodule pointer sync
Owner: `tools/fork/patch-lane.ts` (local corral-style copy in kilo tools),
pens parents.
- Detached `verify` both lanes to completion (currently exceeds probe caps;
  run as logged background jobs, read whole logs).
- `sync` subcommand: literal-shared 3 files kilo→omp byte-equal check.
- Pens: bump submodule pointers (flux→kairos 91befba lineage, olympus→reflex,
  agentic-moment→argos 7bffde74) in parent repos; `git submodule status` clean.
Gate: verify rc0 both lanes (log artifact), pointers clean, status prints
IN-SYNC for literal files.

### S9 — Hyper permanence (local corral + omp lane)
Owner: `C:/dev/control-plane/product/corral` (local copy), pens canonical.
- Fix remaining: `HAS_OMP` detection on Windows PATH (separator `;` done in
  runner; omp detection via `~/.local/bin/omp` copy — make server-native:
  probe `omp-latest` too), file-URL imports (done, needs commit in corral repo),
  `reviewingAgent` omp-first (done locally — commit to pens canonical +
  re-sync local copy).
- Daemon supervision: hyper runs under pitchfork-equivalent local supervisor
  or forkless nohup with spool logs; run-id durable in `.smithers`.
- Live gate: slice-2 spec completes ≥1 full omp-lane run (interpret→tickets→
  report) with per-focus verdicts; dry-run rc0 is NOT acceptance.
Gate: live run artifact (report md) exists + node verdicts quoted.

### S10 — Pens standing verification
Owner: pens doctor script (new, `~/pens/control-plane/bin/pens-doctor` or
kelpie ww tool): limine render byte-check, efiboot order, services active,
0 failed units, argos kelpie search probe, PAM/NSS drift check vs backups,
drives map vs lsblk, dedi mounts. Run weekly-by-hand now; cron later.
Entry-3 reboot proof checklist executed at next natural reboot (owner present):
auto-boot lands madvise BORE without arrow-select; record kernel/cmdline.
Gate: pens-doctor exits 0; reboot proof recorded with uname/cmdline evidence.

### S11 — Release & publish
Owner: forkless Cargo profiles/workflows, VSIX installer verify step.
- Release binary (thin LTO) built, installed to share bin, md5 == debug-confirmed
  behaviors spot-checked (doctor 1-line summary).
- `kilo-vsix-apply` post-install assertion: exactly 1 kilo dir (fail loudly).
- Publish decision executed when token lands: `cargo publish` (version call:
  keep `1.5.6-forkless.0` or reset — owner decision, recorded §7).
Gate: release binary doctor holds; VSIX tree count == 1 after apply.

## 6. Benchmark program (pre-registered, latency-first)

Arms: A current HEAD · B SEEDJOB · C Phoenix (pool+IOCP) · D ONE-NODE over C ·
E Frozen Lease daemon. Ablations mandatory (pool-only, IOCP-only).
Workloads: startup cold/warm, builtin loop (null control ~0%), external spawn
×300/×32, path-miss, pipeline throughput, head-close latency, timeout-kill
overshoot+tree-death, detach+log return, capture ×1000, help/version probes,
PATH-empty survival. ART-Bench (PULSE): turns-to-completion primary.
Stats: native Rust harness (QPC), ≥5 warmup discarded + cold stratum,
ABBA interleaved blocks, p50/p90/p95/p99/max + bootstrap CI; decision rule:
win = p50 −10%, p95 no regression, CI excludes 0. Windows isolation recorded
per run (Defender state both strata, indexing, power plan, affinity, load <10%).
Correctness gates ride along: CARAT invariance matrix, verifier differential
fuzz (10k tables), sill counts, doctor cells — latency never buys a
correctness regression.

## 7. Open decisions (only these block)

D1. Daemon (S6) start now or after S2–S5 land? Recommendation: after S3+S5
(lease pool needs the kernel + registry first).
D2. crates.io first version: keep `1.5.6-forkless.0` or reset `0.1.0`?
Owner call at publish time; plan proceeds either way.
D3. Built-in Git extension: keep `git.path=gitw.exe` wrapper permanently,
or disable `git.enabled` (current settings keep enabled+wrapper+autofetch
off — wrapper is the permanent form; revisit only if wrapper lags).

## 8. Risks

R1. IOCP named-pipe plumbing (anonymous→named) touches fd inheritance —
riggest S3 risk; mitigated by pool workers receiving only pre-built handles.
R2. Verifier/spec trust boundary (CARAT): declarations can lie inside the
proof — mitigated by differential fuzz vs GNU baseline, doctor live probes.
R3. Daemon as single point of failure (S6): mitigated by embedded fallback
(byte-identical semantics), supervisor restart, resumable streams.
R4. Job breakaway/WMI escapes: documented residuals; ETW auditing rejected
(latency cost > class value).
R5. Dirty trees (kilo unrelated edits, omp lane-captured set): permanence
slices commit scoped paths only; never sweep strangers' work (`git add -A`
banned for shared trees).
R6. Detached-job silent death (0-byte logs): every launcher must prove
spawn+first-output or fail loudly in the same call (S9 gate).

## 9. Definition of done (permanent means all of these, observable)

- [ ] Watcher window: LEGACY-cmd == 0; LEGACY-conhost only from filed,
      owner-named residuals (built-in Git via gitw counts as corrected).
- [ ] `doctor` exits 0 on the installed release binary; shape-matrix green.
- [ ] Sill rerun ledger updated; proc-hang cases fixed or root-caused in writing.
- [ ] hyper live run completes with report artifact (not dry-run).
- [ ] patch-lane verify rc0 both lanes (whole logs archived).
- [ ] Pens doctor exits 0; Entry-3 reboot proof recorded.
- [ ] Submodule pointers clean; single VSIX dir after apply; release md5 match.
- [ ] Every slice commit pushed to its owning remote.

## 10. Immediate next actions (no waiting)

1. S1: audit remaining Bun.spawn git sites (2 found, more via AST grep),
   watcher verify window after settings apply.
2. S7: py-spy/faulthandler dump of hung smartapply on pens.
3. S9: commit corral fixes (file-URL imports, PATH-sep, reviewing omp) to
   pens canonical, re-sync local copy, foreground live run with capture.
4. S8: detached verify both lanes; submodule pointer bumps.
5. S3: land SEEDJOB funnel behind benchmark probes 34–39.

HANDOFF pointers: live state in §2; constraints §1; slices §5 in order
S1→S11 by dependency, S7/S9/S10 parallelizable.

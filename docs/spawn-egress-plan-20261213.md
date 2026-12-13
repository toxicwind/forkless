# Mutated plan: spawn egress, not spawn plumbing (2026-12-13)

Supersedes the per-site literal-`"git"` plumbing of commit `3f6c4b0a95`
in the Kilo repo. That commit fixed the *transport* (which binary spawns);
this plan fixes the *geometry* (how many spawns exist at all). The
plumbing is retained as the transport default and is no longer the
strategy.

## 1. Why the previous plan is a 2008 patch

Per-site fixes ("route this call site through the resolved binary") assume
call sites are the unit of control. In a swarm they are not:

- Spawns multiply as lanes × pollers × calls. Patching each site leaves
  the multiplication intact; the next poller reintroduces the rate.
- Every site still spawns independently, so N agents asking "what branch
  is HEAD?" pay N identical process creations. HarnessTax (§3) measures
  exactly this duplicate-call tax in subagent systems.
- Poll timers are pull-model. The fleet already has a push bus (squawk)
  and every host has filesystem events; polling on a timer is the
  anachronism, not the binary path.

## 2. Token-walked constraints (proprietary lanes, from local context only)

These names are private and were not searched for. Their shapes, from
fleet context, constrain the design:

- **Hyper swarm lanes** (Corral/Smithers workflows): many concurrent
  lanes, each with its own pollers/checkers on the same harness.
  Correlated checkers collapse (PGV §3): a panel of eight same-harness
  checkers is worth N_eff ≈ 1.45 independent ones.
- **Squawk fleet channel**: push-based message bus with presence and
  replay already exists fleet-wide. Any poller that could be a
  subscription is a design defect, not a tuning problem.
- **Fluxling hook**: a failure hook that shells out per failure with an
  unbounded read was a live hang. Egress without budget/deadline is a
  fork-bomb with extra steps.
- **Rig citizens**: many long-lived agents sharing one inference lane;
  per-citizen licensing of identical spawns multiplies linearly.
  Shared singleflight at the egress is the only term that does not
  scale with citizen count.

Design consequence: control must live at the single egress point every
spawn already funnels through (Kilo: one module in front of
`util/process`; forkless: `spawn_whitelisted` in `fd/windows_impl.rs`),
never at call sites.

## 3. Evidence (Dec 2026, read in detail; arXiv timestamps conclusive)

| Paper | Published | Load-bearing result used here |
|---|---|---|
| 2612.05657 HarnessTax | 2026-12-03T13:15:15Z | Harness = OS: syscall interface (tools), memory (context), monitors (timeouts), process management (subagents). Only the harness can stop a hung command. Costs: median tax 1.33×, up to 5.1×; subagents account for 72% of one tax bill by repeating other agents' tool calls; enabling subagents ×3.0 cost (TB2) / ×14.2 (TB-Science), 24% *slower* wall-clock despite parallelism. Simple 4-tool harness on Pareto frontier everywhere. Unused tool definitions = 31% of a call's cost. |
| 2612.13974 Choosing the Second Check (PGV) | 2026-12-08T21:01:45Z | Shared blindness: homogeneous harness ⇒ correlated failures, panel of 8 ≈ N_eff 1.45. Fix is routing by execution trace τ=(sources, versions, claims, operations), not bigger static panels. Break-even trace-selector fidelity 79.0%. Escalation trigger frozen separately from routing choice. Agenda item: lineage-aware recheck replays only downstream dependents of the earliest unsupported step. |
| 2612.09551 I Told You Not To | 2026-12-06T09:31:33Z (v2 12-08) | Rules in context are requests: distant rule broken 32.8%, AGENTS.md rule 38.1%, restated-just-before-task 1.7%; compaction → 49%/84%. Agent restates rule then breaks it (7/12, 4/14). External scorer (Chaperone ALLOW/ASK/BLOCK outside conversation) cut violations 11→2 of 20. ⇒ budgets and blocks belong in the egress, outside any prompt. |
| 2612.14376 AuthorityKV | 2026-12-09T05:39:50Z | Compression reverses authority (2,055/7,200 decisions flip): protected spans first, demoted spans evicted first removes 91–100%. ⇒ provenance tiers must be structural metadata (a spawn ledger with lane/source tags), never prose that compaction can evict. |
| 2612.01056 Proceeding After Seeing | 2026-12-01T06:07:26Z | Agents act on false user claims 96–100% even with the refuting line in their own tool output; told to verify first, 96–100% repair. ⇒ egress answers must carry provenance (was cached? spawned? when?) so consumers can distinguish evidence from assertion. |
| 2612.12444 Prompt→Context Engineering | 2026-12-08T04:16:01Z | Quality depends on everything visible at act time; CONTEXT stack layers (Charter…Trail) and 5C lifecycle. ⇒ the egress/ledger is the Trail layer made executable. No HTML full text exists; abstract-level claim only. |

## 4. The mutated design: spawn egress broker

One egress per host process, in front of the existing spawn funnel.
Call sites stop knowing binaries, timers, or coalescing.

1. **Singleflight coalescing.** Concurrent identical requests
   (binary, argv, cwd) execute once; all waiters share the result.
   Duplicate-call tax (HarnessTax §6.1) dies here, at any lane count.
2. **Lineage-keyed memo cache.** Read-only results (rev-parse, status,
   diff names) cached under a lineage key: worktree path + `.git`
   HEAD ref + index mtime. Invalidation is by lineage change, not TTL
   alone (PGV downstream-only recheck): a commit in repo A never
   invalidates repo B; a branch switch invalidates only that worktree.
3. **Event invalidation replaces poll timers.** A filesystem watcher
   on `.git/HEAD`, `refs/`, `index`, `packed-refs` (and the fleet bus
   where present, squawk-pattern) invalidates keys and notifies
   subscribers. Poller intervals survive only as silence breakers
   (≥120s), never as cadence.
4. **Provenance ledger (protected tier).** Every egress decision is
   appended to a bounded ledger: timestamp, lane tag, argv key,
   coalesced/cached/spawned/blocked, pid+ppid when spawned, duration.
   The ledger is the AuthorityKV protected span of the spawn system:
   it outranks any agent's prose claim about what it ran
   (Proceeding-After-Seeing), and doctor verifies against it.
5. **Per-lane spawn budget (Chaperone at the syscall layer).**
   Token bucket per lane tag: ALLOW (spawn), COALESCE (share
   in-flight/cached), BLOCK (over budget → labelled refusal + ledger
   entry, never silent spawn). Budget is enforced outside every
   conversation, so compaction cannot decay it (2612.09551).
6. **Diversified checker path.** Egress health/verification uses a
   structurally different route (forkless doctor probing the binary
   directly), breaking the shared-blindness correlation between
   spawner and checker (PGV §2).
7. **No-literal-spawn invariant.** A test scans host source: spawn
   calls with a literal binary outside the egress module (allowlist:
   the egress itself, test fakes, GitOps' simpleGit boundary) fail
   the suite. New call sites cannot reintroduce the geometry.

Forkless mirror: `spawn_whitelisted` gains the same three policies
(coalesce is N/A in-process; budget + ledger + lineage keys apply),
and the fluxling `suggest()` hook routes through the budgeted egress
with its existing-but-unused 8s deadline finally wired — a hook with
no budget is a fork-bomb with extra steps (§2).

## 5. Cheapest disconfirming experiments (run before widening)

1. **Coalescing waste test:** instrument egress counters for one hour
   of normal swarm work. If coalesced+cached share < 20% of requests,
   singleflight buys nothing here — kill §4.1/4.2, keep timers.
2. **Lineage-cache staleness test:** branch switch + commit storm in
   one worktree while a second worktree is polled; any stale answer
   older than the watcher event disproves the invalidation key.
3. **Budget interference test:** saturate lane A's budget; lane B's
   latency must not move. If it does, buckets are coupled — redesign.
4. **Ledger fidelity test (PGV-style):** sample 100 ledger entries,
   verify pid/ppid/argv against OS reality. Below 79% fidelity the
   ledger cannot be trusted for routing decisions (PGV break-even).

## 6. Slices

- S1 (this change): Kilo `git-egress` core (singleflight + short-TTL
  lineage memo + bounded ledger) wired into the duplicate-prone
  read-only rev-parse sites; no-literal-spawn enforcement test.
- S2: watcher-based lineage invalidation + poller subscription;
  poll intervals demoted to silence breakers.
- S3: forkless funnel budget+ledger; fluxling hook deadline wired;
  doctor shape-matrix red-redirect cell closed (L1).
- S4: VSIX rebuild + window reload; live 12s rate sweep must show
  git bursts collapsed to gitw-spawned singletons, coalesced counts
  in ledger. Re-run census/rate/vis probes as the acceptance gate.

Acceptance is behavioural, not textual: spawn *rate* at idle ≈ 0,
burst coalescing visible in the ledger, zero visible terminal
windows in the visibility sweep. Prose claims without those artifacts
do not count.

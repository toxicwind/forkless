# Governor evolution — Dec-2026 paper legs and plan mutations

Date: 2026-12-13. Author lane: badger (ember's pack). Status: mutation
record; implementation slices land same-day (see §4).

## 1. Token-walk method

Proprietary names (swarm, squawk, fluxling, rig) were NOT searched —
they cannot resolve externally. Generic vocabulary only, token-walked
across OpenAlex (2026-11-01..2026-12-13) and arXiv abs pages. arXiv
API leg returned 429 (rate limit); OpenAlex legs returned full text.

Queries:
- `multi-agent orchestration process supervision` (OpenAlex, 3681 hits)
- `LLM agent tool execution governance safety` (OpenAlex, 1456 hits)

## 2. Papers read in detail

### 2.1 Selective Verification in Multi-Agent Orchestration (arXiv:2611.28173, 2026-11-20)

> "Agents can agree because they relied on the same flawed evidence."

Nine-binary-vote exact model: workers err 20%, shared failures 10%,
verifier errs 2%. When worker error during shared failure is 80%,
checking close votes yields 7.93% verdict error vs 9.06% random at
matched rate; at 90% the ordering reverses (close-vote 9.98%, random
9.41%) and **ranking checks by expected error reduction yields 6.73%**.
Passing branch vote counts upward preserves the flat majority while
cutting messages to the root.

Flaw exposed: blanket verification wastes budget; worse, unanimity on
shared flawed evidence is not corroboration. A single shared checker
is one shared failure surface.

### 2.2 SecureGARD (arXiv:2611.06682, 2026-11-04, rev 2026-11-07)

> Existing defenses "often leave action semantics, state dependencies,
> and evidence relations implicit, limiting generalization across
> heterogeneous tools and complicating safe updates."

Fix shape: executable ontology + episode task state → deterministic
**ready / waiting / forbidden**. "A waiting decision identifies an
unmet but recoverable obligation, enabling bounded replanning without
expanding the agent's authorization boundary." Ontology evolves
offline from verified executions; axioms accepted only if they fix
exposed errors, preserve consistency, and pass held-out validation,
then frozen. 0% ASR on AgentDojo/ASB/AgentDyn.

Flaw exposed: binary allow/deny is the 2008 shape. Deny-terminal
forces either unsafe retry or dead stop; recoverable obligations
(budget refill, queue drain) need a first-class third verdict.

### 2.3 Cumulative and Audited Guardrail Tool Evolution — EVOLVE (arXiv:2611.02516, 2026-11-02)

> "Most existing guardrail mechanisms remain static, relying on fixed
> rules, prompts, or classifiers that generalize poorly to emerging
> risks... scalable agent safety may require continuously evolving
> defense systems rather than static guardrails."

EVOLVE externalizes security knowledge into executable guardrail
tools that are inherited, independently audited, and iteratively
refined; +22% average F1 across benchmarks.

Flaw exposed: per-incident patches (a depth env var here, an ENOEXEC
check there) are static guardrails. They do not accumulate, are not
audited as a corpus, and each new oddity needs a new hand patch.

Also sighted in the walk (not detail-read): "Many Vendors, Many
Agents, Who's Accountable?" (Zenodo 24661964, 2026-11-29) —
accountability gaps in multi-vendor agent fleets; "From Agent Traces
to Trust" (TMLR survey, 2026-11-01) — execution provenance.

## 3. Mutations to our plan

Our pre-mutation design (per-oddity patches + binary admit/deny +
OS-scheduler service supervision) is the static-guardrail shape all
three papers indict. Mutated:

- **M1 — Three-valued admission.** `AdmitVerdict::{Ready, Waiting,
  Forbidden}`. Budget-exhausted becomes Waiting{retry_after_ms}
  (recoverable obligation; bounded replan at the choke point), not
  terminal deny. Cycle/depth remain Forbidden.
- **M2 — Selective verification.** Cheap structural checks (cycle,
  depth) always run. The expensive cross-channel lineage check
  (in-process stack vs env token divergence) runs only for
  shared-failure-prone producer classes (Script, ShellWrap),
  per 2611.28173's expected-error-reduction ranking. Native and
  ForklessChild spawns skip it — they do not share the script
  evidence channel.
- **M3 — Cumulative audited evolution.** The governor ledger is the
  audit corpus. `forkless governor audit` aggregates deny patterns
  `(kind, producer_class, reason, image)` into axiom candidates;
  candidates are reviewed (squawk) before becoming admission rules.
  Policy evolves from evidence instead of arriving as patches.
- **M4 — Swarm-native supervision.** Services (e.g. the laptop model
  router) are supervised by a lease-holding supervisor stem inside
  the fleet — health-probe, respawn under governor lineage,
  squawk-presence heartbeat, exponential backoff — not by OS
  schedulers (schtasks/systemd timers are the 2008 shape: external,
  evidence-free, fleet-blind). The one pens systemd timer that
  remains (weekly regen purge) is a documented exception: it deletes
  regenerable junk and needs no fleet semantics.

## 4. Implementation slices (2026-12-13)

1. M1+M2 in `src/governor.rs` (+ fluxling caller wiring for bounded
   replan), TDD in-module.
2. M3: `forkless governor audit` verb reading the JSONL ledger.
3. M4: `~/.local/bin/omniroute-supervise` gash supervisor (outside
   this repo); published shutdown artifacts (`omniroute-serve-autostart.cmd`,
   `omni_task_create.ps1`) deleted same-day without ever registering
   a scheduled task.
4. M3 CLI verb (`forkless governor audit`) is deferred: no governor
   subcommand dispatch exists yet, so the slice lands as
   `governor::audit_ledger` library fn + unit test this round.

## 5. What did NOT survive mutation

- Binary admit/deny as the only verdict shape (M1 replaces it).
- Blanket lineage image scanning for every producer class (M2).
- Per-incident patch accumulation as the policy mechanism (M3).
- OS-scheduler service supervision (M4 replaces it fleet-side).
...[truncated 583 chars]
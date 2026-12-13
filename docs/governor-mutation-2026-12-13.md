# Governor mutation — 2026-12-13 (badger lane)

Mantra: i am blinding myself, the next tools i use, i must stop truncating or slicing thats worse than delaying everything using "sleep".

## Token walk backwards over the committed point-fix plan (03d2c041)

Reading the previous plan from its last token to its first exposes its
load-bearing order — and its 2008 assumptions:

1. `report state` — self-reported success. Flawed per
   arXiv:2612.11301 (Dec 7): 25-29% of agent PASS reports are not
   confirmed by an independent oracle. → Governor phases + ledger are
   the oracle-visible record; agent narration is not evidence.
2. `commit pathspec-only` — human-attention gate as safety.
   Agentic correction: admission must be architectural, not review-time.
3. `WSL baseline y / 141 0` — WSL-forced verification. **Overridden by
   user 2026-12-13** (squawk seq …0600): do not force WSL. Native
   forkless probes + GNU C source (`third_party/bash`) remain the
   spec; WSL is one optional leg, never a gate.
4. `routes_as_builtin standin admission` — correct invariant fix
   (GNU `execute_cmd.c:2620 execute_pipeline` forks every element),
   but a per-symptom predicate tweak. → Absorbed into governor
   `InternalStage` admission (typed, budgeted, cycle-checked).
5. `head streaming` — correct GNU semantics (exit after N lines,
   `builtins/head.def` behavior), again per-symptom. → Governor
   `InternalStage` + streaming faces are the class fix.
6. `fluxling depth guard` — env-var counter: ambient, spoofable,
   resettable by any child; blind in-process. The 2008 core. →
   Governor causal lease tokens (hash-chained lineage,
   `FORKLESS_GOV_TOKEN`), cycle detection by ancestor image-hash.
7. `recorded pid kill grammar` — human protocol. → Governor-owned
   semantics: agents never kill; reaping by lease lineage is the
   host/operator function over governor records.
8. `process budget 8 / sweep 1` — prompt-level admonition.
   arXiv:2612.04925-era evidence (prompt defenses ≤3.2pp in
   arXiv:2612.04847 systemic-vulnerability analysis, Dec 3) says
   admonitions barely move behavior. → Pacemaker bucket inside the
   governor (architectural), per-class depth caps, typed denies.
9. `provenance tags` — kept, strengthened: provenance is now the
   lease itself (who spawned what, under which causal parent).
10. `forkless is missing its goal / unknown level` — kept as root
    framing; the level turned out to be the *runtime contract*
    between shell and swarm, not parser/fd/harness alone.

## December-2026 evidence legs (conclusively dated ≤13 days)

| Source | Date | Load-bearing claim |
|---|---|---|
| arXiv:2612.11301 Zacarias et al., Checkpoints and Rollbacks | Dec 7 | Typed tools guarantee bounded actions; checkpoint every change; independent oracle verifies; agent PASS unreliable 25-29%; unsafe runs 25-32% → 1-2% with governance |
| arXiv:2612.07772 Plasmod | Dec 4 | Agent-native store as causally-linked events with provenance; materialized object graph |
| arXiv:2612.16914 StackEvolve | Dec 10 | File-scoped claim leases; frozen gate core; whole-step rollback; sealed read-only verdicts compound search |
| arXiv:2612.04649 (presence/propagation/execution) | Dec 2 | The three phases are distinct and separately meterable — execution without propagation must be unrepresentable |
| arXiv:2612.04925 ShadowTool | Dec 3 | Runtime-observed prediction advances work ahead of decisions — inverted here as *admission*: predicted spawn graphs pre-allocated against leases |
| arXiv:2612.04847 SERA systemic prompt injection | Dec 3 | Prompt-level defenses ≤3.2pp; architectural provenance/permissions cut poisoning 94%→11% |

## Mutated architecture (slice 1 landed, phases 2-3 specced)

- **Governor** (`src/governor.rs`): lock-free thread-local
  `Governor` (forkless deprecates lock coordination; v1 Mutex design
  was rejected on exactly this ground). Every spawn funnel obtains a
  `Lease` via `admit(kind, image, parent_lineage)`:
  - depth cap per `SpawnKind` (HookLookup=1 is the fluxling-chain kill)
  - causal cycle deny: ancestor image-hash repeats in the chain
    (the `"$0"` in-process recursion and a→b→a wrap alternation)
  - pacemaker token bucket (per-process slice 1; host-wide daemon is
    phase 2 — O13)
  - phases metered: requested / propagated / executed / denied×3
  - optional JSONL causal ledger (`FORKLESS_GOV_LEDGER`) — the
    swarm-visible heartbeat surface for squawk/rig tooling
- **Lineage token** (`FORKLESS_GOV_TOKEN=v1:<depth>:<head>:<pairs>`):
  depth + event-hash chain with per-ancestor image hashes; legacy
  depth envs (`FORKLESS_FLUXLING_HOOK_DEPTH`,
  `FORKLESS_SCRIPT_WRAP_DEPTH`) read as compat floor only — a child
  cannot lower its depth by editing them (effective depth = max).
- **Wired funnels (slice 1)**: HookLookup (fluxling_hook), direct/
  ENOEXEC choke point (execute_direct_shell_script), ShellWrap
  (path.rs, pending captain integration — file is forkplan-lane mixed).
  External/internal-stage funnels = O12.
- **Convergence (O9)**: a parallel Job-Object lineage design
  (`src/executor/lineage.rs`, forkplan lane) coexists; convergence
  verdict + sequencing in
  `docs/governor-lineage-convergence-2026-12-13.md` (HyperO9Converge).

## Oddity ledger (one hyper-refactor + one TDD-1 each)

| # | Oddity | Hyper-refactor | TDD-1 |
|---|---|---|---|
| O1 | fluxling self-spawn 228-chain | HookLookup lease, depth cap 1 | `depth_cap_denies_hook_chaining` ✓ |
| O2 | head EOF-buffer hang | streaming stdin early-stop | `stream_stops_after_n_lines_without_draining` ✓ |
| O3 | standin veto → sequential drain | PipelineStandIn governor admission | spec-admits-head unit test (HyperO3Standin) |
| O4 | ENOEXEC in-process recursion (1 pid, 4.2 GB) | choke-point cycle-deny | `cycle_in_ancestor_chain_is_denied` ✓ + live level-2 deny ✓ |
| O5 | legacy env depth spoofable | causal token supersedes counters | token roundtrip ✓ + wrap a→b→a test |
| O6a | shebang-CR | tolerant reader | shebang-CR unit test (HyperO6CrLf) |
| O6b | read CR retention | ConsoleLineDiscipline | existing read_helpers CRLF suite |
| O6c | subst trailing-CR vs GNU | documented Windows readback | existing substitution_metadata cases |
| O6d | heredoc CRLF | lexer CR handling, data preserved | heredoc-CRLF test (HyperO6CrLf) |
| O6e | CRLF writers (tools/git) | LF stack: `* text=auto eol=lf`, editorconfig, global `autocrlf=input` | CR=0 bytes check ✓ |
| O7 | PIPESTATUS 3328 vs GNU 141 | wait-status synthesis decode | parity test (HyperO7PipeStatus) |
| O8 | `[seedjob] os error 50` spam | silent-degrade seed failure | no-spam spawn test (HyperO8Seedjob) |
| O9 | dual governors | single admission core (doc) | shared contract test spec (HyperO9Converge) |
| O10 | Mutex global governor | lock-free thread-local v2 | phases absolute assertions, parallel ✓ |
| O11 | hook_timeout unenforced | governor-bounded broker call | timeout-enforced test (HyperO11HookTimeout) |
| O12 | external funnel ungoverned | admission at spawn choke | lease test (HyperO12SpawnAdmit) |
| O13 | pacemaker per-process | phase-2 governor daemon | cross-process bucket contract (specced) |

## LF-on-Windows emergent stack (CRLF oddities, expanded)

Forkless already implements tolerant-reader/LF-writer semantics
(measured 2026-12-13 vs GNU): CRLF scripts execute clean (shebang,
assignments), heredoc *data* preserves `\r\n` byte-exact, `od`
parity holds; divergences (read/subst CR stripping) are
Windows-readback compensations documented at
`substitution_metadata.rs:1872`, not accidents. Repo policy layer:
wildcard `* text=auto eol=lf` in `.gitattributes` (binary/golden
`-text` exceptions win), `.editorconfig` (`end_of_line=lf`), global
`core.autocrlf=input`, local `core.autocrlf=false` — git never
re-smudges checkout; tools must write LF (verified CR=0 on touched
files). WSL legs remain available but are no longer a forced gate
(user override 2026-12-13).

## Provenance
- [measured] all live probes/artifacts cited in session logs
  (`target/issue-suites/results/forkless-sweep-20261213/`,
  `Temp/kilo/forkless_*`); paper dates/claims from arXiv API records
  fetched this session.
- [inference] phase-2 daemon shape and O9 convergence verdict are
  design judgment, labeled as such.

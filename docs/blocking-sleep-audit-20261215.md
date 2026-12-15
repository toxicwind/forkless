# Blocking / sleep / wait audit — 2026-12-15

Code-first audit (IMBIBE protocol: md treated as outdated, code is
truth). Lanes: governor funnels, sleep census, wait paths.

## Governor deny funnels — loud, no silent noops

Every `admit_verdict` Waiting/Forbidden arm emits a named line
(verified by read, 2026-12-15):

| Funnel | Waiting | Forbidden |
|---|---|---|
| `builtins/timeout.rs:214` | err_str "governor waiting (pacemaker-bucket)" + 126 | err_str with reason + 126 |
| `agent_exec.rs:388` | JSON envelope error + 126 | JSON envelope with reason + 126 |
| `builtins/exec.rs:955,1096` | io::Error WouldBlock -> `report_exec_spawn_failure` stderr diagnostic | PermissionDenied with reason -> same reporter |
| `executor/command_substitution_values.rs:1191` | Err -> fast-path decline (None) -> full-execution path re-admits loudly | same |

Doctor cells `fluxling.suggest.live`, `fluxling.stupid.sleep`,
`fluxling.stupid.inline` (added 2026-12-15) fail doctor if any of
these funnels regresses to a silent noop.

## Sleep census (thread::sleep sites, production code)

| Site | Shape | Class |
|---|---|---|
| `fd/windows_impl.rs:1181,1256,1294` | 2ms slices in fd wait loops | bounded poll |
| `fd/windows_impl.rs:2873,2891` | 60s sleeps (watcher threads) | long poll |
| `fd/windows_impl.rs:2945,2996,3030` | 50ms slices | bounded poll |
| `builtins/timeout.rs:375` | 5ms pump tick | bounded poll |
| `executor/fluxling_hook.rs` (suggest retry) | one retry after refill hint, capped 250ms | bounded, receipted decline |
| `govqueue.rs wait_ticket` | 1ms exponential backoff poll to deadline | deadline-bounded poll |
| `signals/*`, `api/consumer_tests.rs` | test/probe sleeps | test-only |

No unbounded sleep-as-sync in production paths; poll slices are
bounded by deadlines or fd readiness. Remaining refactor debt:
fd wait loops (2ms/50ms slices) and govqueue ticket polling are the
nested-async candidates (event-driven wakeups instead of slices).

## Main goal (standing directive)

Forkless's main goal: refactor blocking, sleep, and waiting sites
for **nested async, forkless, lockless** execution — per-key
lockless queues (whole/govqueue lineage), event-driven waits over
poll slices, loud receipts over silent declines. Locks and sleep
are the named enemies; every new funnel must be loud and bounded.

## Session-store audit verdict (2026-12-15)

- `~/.omp/agent/agent.db` (21 tables: auth/cache/usage/settings)
  holds **no transcripts** — cache values are 74–78 byte keys
  (blob-inclusive LIKE audit, 0 hits for tauvisor/fluxling/
  omp-latest/rollback/imbibe). Prior directives live in session
  JSONLs (`~/.omp/agent/sessions/**/*.jsonl`, tauvisor hits across
  Dec 6/8 sessions) and hindsight memory.
- Kleio (pens `olympus/product/kleio`) audits omp+kilo+tau sessions
  cross-engine (`kleio_search` via thresher `:25127`); CLI verified
  live on pens 2026-12-15 (full session table). Thresher MCP
  `retrieve_tools` timed out once (server start >30s under load) —
  retry receipted in session, not a kleio defect.

## Cargo test triage (2026-12-15, dirty tree)

1732 pass / 14 fail. Mine: `govqueue token_claim_race` (refill
top-up respawn — fixed to rate semantics, re-run pending).
Others receipted for baseline check at HEAD: governor plateau x2,
funnel census, builtin-table projections x3, registry consistency
x2, windows path x3, git process_form x1.

## Lag audit (2026-12-15, live)

- **Traces running:** only stock Windows ETW sessions (`logman
  query -ets`: Circular Kernel, EventLog-*, DiagLog, FilterMgr).
  No forkless-specific trace and no governor ledger file present
  (`FORKLESS_GOV_LEDGER` unset in this session) — lag hunts have
  been blind by default. Detector service (todo) owns continuous
  tracing going forward.
- **Forkless processes:** 16 forkless.exe PIDs at probe time —
  per-tool-call spawns (ls/rg/cargo/ssh/logman children of the
  live omp session) plus two long-lived omp session chains under
  WindowsTerminal. No runaway accumulation beyond call-rate.
- **Thresher-local MCP startup** spawns a large uvx/python fleet
  (find-research-papers x3 chains, windows-mcp x2) — cold start
  exceeds the 30s MCP connect timeout; raised to 120s in
  `~/.omp/agent/mcp.json` (2026-12-15).
- **Concurrent cargo builds** (release + HEAD worktree baseline)
  are the largest local CPU contributors during audits; bench
  protocol (min-of-N, interleaved) absorbs this, wall-clock
  single shots do not.

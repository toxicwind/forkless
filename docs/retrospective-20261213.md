# Forkless retrospective — 2026-12-13

Written by a flawed human (the operator) with agent help. This is the
honest record: what shipped, what broke, what we got wrong, and what
still isn't fixed. Numbers are quoted from live runs, not memory.

## TL;DR

Forkless went from rename-only fork to a shell with **native labelled
faces** (timeout/nohup/setsid/head/tail/lsblk/userland/doctor), a
**typed FaceSpec registry** that generates help and gates dispatch, and
**windowless spawns** on Windows. The same session also exposed how
much of "done" was actually four stacked papercuts pretending to be
one bug. Conformance baseline is still 65/108 (Dec 12 sill run) —
today's work didn't move it yet; the two named engine candidates are
itemized below with their fixes scoped, not claimed.

## What shipped (commits, all pushed to origin/main)

| Commit | What |
|---|---|
| `8a0a95fb` | Slice 0: rubash→forkless rename, baseline ledger |
| `0cb15e97` | Slice 2 baseline: sill 108-case suite vendored, 65/108 |
| `5e45b1d6` | Slice 1 ledgers + Slice 3 `forkless-host` crate (niubash model) |
| `159eb89b` | Usage strings rubash→forkless |
| `e3fbe342` | Console-release fix (niubash#379/#451 port) |
| `5fe22148` | Integration triage vs pristine rubash |
| `8632bc5f` | LLM faces: timeout/nohup/setsid/head/tail + userland |
| `1467e016` | Thin LTO + 16 codegen units (fat LTO build cost) |
| `34073f47` | FaceSpec registry + doctor + windowless batch spawns + fluxling hook |
| `1de1a338` | CmdPrimary + PipelineSlot dispatch for all faces |
| `4035ef30` | Space-arg quoting + windowless_spawn headless gate |

## The focus-stealer incident (why "popups" took four fixes)

Users saw constant terminal flashes. Each layer hid the next:

1. **134 `.cmd` shims** in `~/.local/bin` — forkless preferred `.cmd`
   over bare scripts, so every harness verb (`board_post`, `chart`, …)
   spawned a visible `cmd.exe`. Fixed: converted to bare scripts,
   zero `.cmd` files remain.
2. **Console adoption** — forkless attached to the first child's hidden
   console, after which its `GetConsoleCP()==0` gate never fired again
   and every child windowed. Fixed: headless shells never adopt and
   always spawn `CREATE_NO_WINDOW` (`windowless_spawn()`,
   `FORKLESS_WINDOWLESS=0` opts back to interactive).
3. **Kilo's own git spawns** — `simple-git` sites (GitOps,
   WorktreeManager, indexing-consent) spawned without `windowsHide`.
   Fixed in kilo-vscode (`4c519dc467`), VSIX rebuilt/installed.
4. **Space-arg quoting** — `C:\Program Files\...` paths split at
   `CreateProcess` (`'C:\Program' is not recognized`). Fixed in
   `push_external_args`: space/tab/quote args are quoted.

Watcher evidence: 421 spawns in the first 120s window (pre-fix) vs
corrected-route-only per verb post-fix. The lesson generalizes:
**window flashes are a spawn-graph property, not a per-command bug.**
Audit the graph (who spawns whom, with what flags), not symptoms.

## FaceSpec: contracts as code, docs as output

The week's meta-lesson: `.md` files describe behavior but cannot
enforce it, drift silently, and get literalized by agents ("NEVER
truncate" stacks that contradicted each other and fragmented the
AGENTS files themselves). The replacement primitive now in code:

- `src/builtins/face_spec.rs` — one typed row per face (purpose,
  examples, marker stream, exit codes, stand-down forms).
- Help/version text **generated** from the row; faces print it.
- `doctor` builtin probes every claim live (31 cells: help/version/
  examples/codes per face + behavior probes). Drift fails loudly.
- Dispatch consumes the registry: owned faces run unconditionally
  (no PATH stand-down vanishing), CmdPrimary + PipelineSlot rows for
  direct/`command`/pipeline shapes.

Bandaid docs remain for rationale and history (this file); contracts
live in the registry and its probes.

## Honest residuals (not claimed fixed)

- **Slice 2 engine candidates (2 of 3 still red live):**
  - `cmd-double-slash`: `cmd //c 'echo ok'` prints the cmd banner
    instead of `ok`. Single-slash forms pass. Needs GNU C citation +
    WSL 5.3 baseline before engine edit (per AGENTS.md).
  - `alike-find-path-pattern`: `find . -path '*/c/d/*'` returns empty —
    pattern args are path-translated before reaching find. Fix is
    argv data-position masking for `find` (grep/sed/awk already masked).
  - `tools-which-missing`: now **passes** (rc=1) with the owned
    userland `which` on PATH; full sill rerun will confirm in-suite.
- **Sill baseline:** 65/108 (Dec 12). Full rerun on current HEAD is
  queued; do not quote a new number until it runs.
- **Slice 4:** gnu-compat `fd-table` TIMEOUT (numbered heredoc hang)
  reproduced in ledger, fix pending. Audit-regressions 2 failures are
  byte-identical on pristine rubash (upstream gaps, documented).
- **Slice 5 publish:** decision pending owner token (crates.io name
  verified free per Slice-5 note; npm deferred until release binaries).
- **Shape matrix:** direct/pipeline/command-prefix proven live;
  capture/redirect/nested/minimal-PATH cells pending.
- **Fluxling hook:** failure-suggestion module implemented
  (edit-distance scoring on pens, stderr-only, never auto-runs);
  dispatch wiring on 127 pending.

## Human notes (flawed, on purpose)

- We kept fixing symptoms (PAM lines, NSS entries, sshd) for hours
  before finding the plymouth DRM wedge that caused the Pens reboot
  cascade. Downstream fixes were real; the cause was a D-state lock
  cycle nobody probed until kernel stacks.
- "Verify" culture produced printed confirms instead of evidence
  more than once (parked-index recommendations contradicted by the
  fleet's own design, deliberation loops that never concluded).
  The corrective is boring: probe live, quote raw output, conclude.
- The shell's own docs said "literally cancels" for a guard that
  rewrites. Prose that describes behavior it doesn't have is worse
  than no prose. Hence FaceSpec.

## Pointers

- Thesis/roadmap/ledgers: `docs/forkless.md`
- Face contracts (generated surface): `docs/forkless-builtins.md`
- Conformance: `tests/conformance/sill/` (cases, report, results)
- Host crate: `crates/forkless-host/` (Slice 3)

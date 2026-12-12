# forkless — fork notes

## Thesis

Own the substrate the agent's bash runs on. The category is **native
fork-semantics reimplementation packaged as an embeddable, headless engine** —
semantics in the engine, host integration in the front end. Not a detected root,
not a mapped `/usr/bin`, not a borrowed userland that can vanish downstream
(the 2026-12-12 gash `GASH_ROOT` failure: sed gone after dispatch).

## Rename map (initial)

| upstream (rubash) | forkless |
|---|---|
| package/lib/bin `rubash` | `forkless` |
| version `1.5.6` | `1.5.6-forkless.0` |
| `bash` face shim bin | unchanged |
| `crates/build-info` (`rubash-build-info`) | unchanged (internal) |

## Roadmap

1. Port sill's 108-case conformance suite as the agent-boundary CI contract
   (encoding, argument re-expansion, mixed paths, console suppression,
   background pipes). Baseline first, then close gaps.
2. Host layer modeled on niubash: line editing/prompt/completions in host,
   semantics in engine, SHELL inheritance for agents.
3. Owned userland reference: WinuxCmd model (no detected root, ever).

## Baseline ledger (Slice 0, 2026-12-12)

Rename-only fork from rubash @8228d84. Verified:

- `cargo check --workspace --tests`: clean (51s).
- Lib suite: **1519 passed / 0 failed / 4 ignored** (after parallel-race
  fixes below; upstream baseline had 3 race flakes in this suite).
- `tests/audit_regressions.rs`: 28/30. Remaining 2 failures reproduce
  identically on pristine rubash @8228d84 (upstream Windows engine gaps,
  recorded not fixed in Slice 0):
  - `audit_b4_f01_bash_source_fullpath` — `shopt -s bash_source_fullpath`
    ignored for `.` sourcing on Windows (pushes name-as-given).
  - `b3_f01_return_trap_completion_classes` — sourced-file syntax error
    aborts before executing prior lines (no incremental source execution);
    return-trap completion classes mismatch.
- Forkless-only fixes landed in Slice 0 (test infrastructure):
  - Unique temp roots per call (path.rs i164/i177/memoized fixtures;
    audit b4 `tempfile_dir`) — fixed shared-dir races.
  - Thread-local extglob gate override for the debugger parse test +
    shared `EXTENDED_GLOB_TEST_LOCK` for direct gate tests.
  - Session-scoped lookup-store isolation for the memoized-miss test;
    `COMMAND_LOOKUP_TEST_LOCK` for direct store-manipulating tests.
  - Binary-name expectations updated rubash.exe -> forkless.exe.

## Slice 2 conformance baseline (2026-12-12)

Sill 108-case suite vendored at `tests/conformance/sill/` (see PROVENANCE.md
there). Baseline run (bash.exe leg, detached launch):
**forkless 65/108, Git Bash 72/108** (sill itself: 108/108).
Full report: `tests/conformance/sill/report.md`, raw: `results.json`.

Classification of forkless failures (43):
- **Userland/PATH (11)**: `argv-drive-path-existing`, `tool-awk`, `tool-diff`,
  `tool-jq`, `tool-cygpath`, `fs-rm-readonly`, `alike-sed-c-script`,
  `alike-awk-c-pattern`, `paths-cygpath-drive`, `tools-uname-like-git-bash`
  (+`tool-find-exec` partial): GNU tools on runner PATH not found by forkless
  — owned-userland gap, Slice 3/4 work (host command links per niubash model).
- **Engine candidates (3)**: `cmd-double-slash` (// form reaches cmd banner),
  `alike-find-path-pattern` (find path form), `tools-which-missing` (rc=127
  vs expected miss semantics).
- **Shared-environment (29)**: both shells fail — enc-*, crlf-sed-keeps,
  size-many-args-*, tool-make/rg/ps/file, int-*, scripts-crlf/bom,
  alike-cmd-*, proc-pkill/bg-holds — baseline parity, not regressions.

MCP leg deferred to Slice 3 (no `--mcp` face yet).

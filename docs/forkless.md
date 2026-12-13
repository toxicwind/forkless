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

Re-run 2026-12-13 (slice2, `results.json` meta date 2026-12-13 02:16,
rerun note: 93/96 run + int-* editor cases passed in run2):
**forkless 76/108, Git Bash (gash 0.2.1 label in meta) 72/108**.
Forkless failures (32): argv-drive-path-existing, enc-cmd-echo,
enc-powershell, enc-dir-names, enc-git-paths, enc-subst-ansi,
enc-gnu-tools-short-names, crlf-sed-keeps, crlf-grep-sees-cr,
crlf-binary-pipe, crlf-heredoc-lf, size-many-args-ls,
size-many-args-grep, tool-make, tool-rg, tool-ps-pgrep, tool-file,
int-git-commit-no-message, int-pager, alike-subst-lone-cr,
alike-cmd-quoted-dev-null, alike-native-missing-path,
alike-npm-bash-script, scripts-cmd-local-bat, proc-pkill-pattern-case,
proc-bg-holds-output-note, tools-make-recipe, scripts-crlf-named,
scripts-bom-named, tools-uname-like-git-bash, paths-tmpdir-long,
errors-install-hint. Of these, forkless-only failures (gitbash label
passes): argv-drive-path-existing, crlf-grep-sees-cr, crlf-binary-pipe,
crlf-heredoc-lf, alike-subst-lone-cr, tools-uname-like-git-bash (6) —
the current engine-candidate shortlist; the rest are shared-environment
parity at this rung. Counted whole from `results.json` (76 pass /
32 fail), never sliced.

### Slice2 addendum — forkless-only 6 recount (Lane AV, 2026-12-13)

Bounded rerun of only the 6 forkless-only candidates above (`run.py --only ×6
--timeout 20`, clean env, build-before-measure: `target/debug/forkless.exe`
sha256 57d96f9d…, HEAD 37299bf5 + untouched fd-lane dirty tree; artifacts
`target/issue-suites/results/ledgerav-20261213/`). **Warning:
`tests/conformance/sill/results.json` is now stale** — it predates AF 689f8c36
and AO 37299bf5 (it still shows crlf-binary-pipe/crlf-heredoc-lf/alike-subst-lone-cr
as FAIL); full-suite regeneration was deliberately not run (unbounded rule).
Projected total 79/108 is labelled projection, not a re-ledger.

| case | verdict | attribution |
|---|---|---|
| crlf-heredoc-lf | PASS-NOW | AF heredoc fix 689f8c36 |
| crlf-binary-pipe | PASS-NOW | already PASS; AO tests-only 37299bf5 |
| alike-subst-lone-cr | PASS-NOW | AO d1; d2 CR-pop = documented #120 MSYS contract, pinned |
| argv-drive-path-existing | STILL-FAILS | `/cygdrive/c/...` verbatim to plain native exe (path.rs child_argv verbatim set); `/c/...` sibling translates. Next candidate. |
| tools-uname-like-git-bash | STILL-FAILS | Face+persona exist (builtins/uname.rs, identity.rs); registry Unresolvable=FailClosed (command_registry.rs:642) ⇒ 127 when no uname.exe on PATH. Policy adjudication needed. |
| crlf-grep-sees-cr | ENV-ONLY | External grep drops CR-only pattern; forkless argv byte-verified (AO). Not an engine strip. |

Root rulings kept: lexer #106 physical-line CR strip and subst #120 CR pop are
documented platform contracts (tests pin them) — no engine change proposed.

Classification of forkless failures at the original baseline (43):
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

## Slice 1 compatibility baseline ledgers (re-verified 2026-12-11)

### Differential ledger (forkless vs pristine rubash @8228d84)

- Lib suite: **1519 passed / 0 failed / 4 ignored** (re-run 2026-12-11,
  22.4s test time).
- `tests/audit_regressions.rs`: **28/30** (re-run 2026-12-11). The 2
  failures (`audit_b4_f01_bash_source_fullpath`,
  `b3_f01_return_trap_completion_classes`) reproduce identically on
  pristine rubash — upstream Windows engine gaps, not forkless
  regressions (see Slice 0 ledger above).

### GNU corpus ledger

- Harness A (compat corpus): `tests/gnu-compat/run-test.sh` vs static
  `.right` files (GNU bash 5.3.0 oracle). Re-run 2026-12-11 against
  `target/debug/forkless.exe`: **37 PASS / 1 TIMEOUT** across 38 cases
  (corpus grew by `fd-table` + `fuzz-divergences` since the 2026-09-13
  36/36 rubash run recorded in `tests/gnu-compat/RESULTS.md`).
  - `fd-table` — RESOLVED 2026-12-13: P1–P12 output matches `.right`
    byte-for-byte (verified against WSL GNU Bash 5.3, incl. P9
    `a=[] b=[first]` and P12's `3: Bad file descriptor` diagnostic —
    both are GNU-correct). The historical P9 hang no longer reproduces
    (heredoc fd binds shared offset; numbered heredoc reads sequence
    correctly); bounded full-file run completes rc=0.
- Harness B (83-suite true baseline): `scripts/true-baseline.sh` — GNU
  bash 5.3 at the vendored patchlevel under WSL, stdout-only ledger
  diff, helper-parity gate. Legacy 5.2.21 ledger:
  `scripts/true-baseline-521.sh`. The full 83-suite run requires WSL +
  `/usr/local/bin/bash` 5.3.x and was not run in this re-verification
  (scoped legs above); recorded as pending corpus run. Binary defaults
  fixed 2026-12-11 (`rubash.exe` → `forkless.exe` in true-baseline.sh,
  true-baseline-521.sh, tests/gnu-compat/run-test.sh,
  tests/gnu-compat/run-83.sh; `RUB_OVERRIDE` still honored).

## Slice 3 host crate (2026-12-11)

`crates/forkless-host` — niubash-modeled host layer: semantics in the
engine (`forkless::api::Session`), host owns line input, prompt
rendering, completion candidates, and SHELL inheritance. Ships the
`HostHooks` trait, `HeadlessHost` (iterator-backed, the agent/MCP-leg
shape), and `prepare_shell_env` / `build_session` over
`SessionBuilder`. The workspace dependency gate
(`scripts/check-workspace-deps.py`) was still pinning the pre-rename
`rubash` member names (live rc=1); updated for forkless + the host
edge `forkless-host -> forkless` (gate self-test 7/7, live rc=0).
Host crate tests 5/5. Interactive line editing remains
host-implemented per the niubash model (not duplicated here).

## Slice 5 publish decision (2026-12-13)

**Decision: publish to crates.io as `forkless` once maintainer token is
provided; npm deferred until release binaries exist.** Rationale: name
verified free (Slice 5 note); the crate is the distribution surface
embedders actually consume (Session API + host crate), while npm would
only wrap binaries that do not ship yet. Blockers are credential-side,
not code-side: `cargo publish` needs the owner's crates.io token
(never stored in-repo) and a `0.1.0`-style first release version
decision (`1.5.6-forkless.0` is a fork-internal version — publish as-is
or reset to `0.1.0` is the owner's call). CI workflows exist
(ci/captain-census/code-size/contributors-sync); no publish workflow
until the token decision lands. Recorded here so the gate is explicit,
not silently absent.

Integration triage (2026-12-13, full --tests run): lib suite green; the
483-FAILED-line parallel run was environment noise, decomposed as:
examples (10) = uninitialized third_party/bash submodule — fixed by
`git submodule update --init` (now 10/10); c_stub sed cases (3) and
carrier PUA cases (2) = LANG/LC_ALL locale + GNU PATH missing in runner
env — pass with C.UTF-8 + Git usr/bin; cli_tests 466 passed / 17 failed,
of which: version-hash (dirty tree at build time — passes clean),
type -t cat (Git PATH prepend makes cat a real file; upstream pin assumes
applet), pwsh (not installed), and 4 pre-existing upstream failures
verified byte-identical on pristine rubash @8228d84:
extensionless $0 absolutization, login -l -i stderr noise,
dev/stdin operand in comsub, external write-error-on-closed-stdout
status. Forkless console release: main() frees sole-attachment
auto-allocated consoles on non-interactive launches (niubash#379/#451
port) so GUI parents no longer flash a terminal (e3fbe342).

# transport-shim-10fail — findings card (2026-12-15, keiki w12)

Mission: `tests/transport_head_shim_regressions.rs` 2 pass / 10 fail under a
PATH reflex shim (`head`/`tail` = `#!/bin/sh … exec cat`). No commit/deploy.

## Reproductions (verbatim, bounded)

Suite: `2 passed; 10 failed … finished in 54.73s` (exit 101). Passes:
`heredoc_guards_stay_exact`, `tail_pipe_shim_prints_last_lines`.

| Test | Line | Verbatim signature |
|---|---|---|
| printf_pipe_head_bytes | :281 | `left: "abcdef\n" right: "abc\n" stderr: ""` |
| yes_pipe_head | :251 | `yes\|head did not terminate in 26.15s (shim pass-through)`; orphan `yes` PID burned 130s CPU (killed by PID) |
| builtin_loop_pipe_head | :272 | `builtin loop\|head hung under shim PATH` (20.08s, own deadline) |
| seq_pipe_head (×2) | :218,:233 | 100000 lines flooded (`left` 588,895 bytes), stderr `""` |
| head_lines_long_forms | :291 | all 100 lines, stderr `""` |
| head_negative_count | :304 | `1..10` all, stderr `""` |
| heredoc_pipe_head | :321 | `l1\nl2\nl3\n`, stderr `""` |
| printf_pipe_tail_bytes | :347 | `left: "abcdef\n" right: "def\n"`, stderr `""` |
| direct_head_bytes_stdin | :357 | `left: "abcdef\n" right: "abc\n"`, stderr = `[fluxling: stupid-script pattern truncation-read in \`head -c 3\` …]` |

Live probe (real `target/debug/forkless.exe`, hermetic shim rig):
`seq 1 100000 | head -5` → 588,895 stdout bytes, 0 stderr; `printf|head -c3`
→ `abcdef`; sequential-forced `seq|f|head -5` → 20 lines; `set -x` silent
(flood path is concurrent, not sequential).

## Trace — shim dispatch / stderr / termination ownership

No shim detection exists in `src/` (grep `REFLEX_SHIM|reflex_shim`: test only).
`--internal-head` is wired (main.rs:3002) but reachable only as the *fallback*
when `find_user_command` fails (`or_else`, pipeline_exec.rs:4189). Root cause:
**every dispatch resolves `head`/`tail` to the PATH script and trusts it**;
termination is owned by the consumer, so a pass-through shim never terminates
early stacks (P4 violation).

- **Flood class (8 fails, empty stderr):** all-external shapes take the
  concurrent path; spec prefers PATH binary over stand-in (`:4189`, twin
  `:6601`); shim `exec cat` floods real OS pipes. Byte/negative/long forms
  that decline the spec (builtin producers) take sequential arms:
  `parse_head_line_count` declines `-c` (`:10686`) → external stage spawns
  shim; Tail arm `can_execute` declines `-c` (`:9023`) → external stage.
  Standalone `head -c 3 <in` declines `can_builtin` (`builtins/head.rs:59`)
  → `execute_external` → shim.
- **Hang class (2 fails):** `yes|head`: concurrent path, shim never exits,
  producer orphaned (observed PIDs). Builtin loop: shell-writer path spawns
  shim consumer; loop writes forever (sequential arm would materialize).
- **fluxling interplay (:357 only):** the warning is emitted by the *outer*
  forkless process running the test binary (stupid-script pattern on
  `head -c 3`), inherited onto the test's stderr file. Not product-under-test
  stderr; harmless once stdout is correct. No fix needed product-side;
  noted for the record.
- **`tail` asymmetry:** `tail` has a sequential inline arm (marker+last-N,
  passing) but is NOT in `PIPELINE_STANDIN` (registry `command_registry.rs:2029`
  = head/wc/yes), so concurrent `tail` always spawns PATH. Precheck pin
  (`:3145`) documents tail's absence as a pinned exception.

## Fix (product-side, velamen `*.bak-20261215-w12`), TDD per class

1. **Spec preference** (`concurrent_external_stage_spec_inner` + Windows twin):
   when `head`/`tail` resolves to a *script* (`#!` sniff on resolved path —
   new `executor::path::candidate_is_script(path)` beside existing
   name-based `resolved_candidate_is_script`) and args are a representable
   pipe shape (no operands/`-f`/unknown opts), prefer the internal sentinel
   over the script. Unrepresentable shapes decline the spec (sequential owns).
   Sentinel spawn sites already handle `<rubash-internal-*>` (4 sites + twin).
2. **Internal utilities** (`src/main.rs`): extend `--internal-head` with
   signed lines (`-n -N`) + bytes (`-c`, negative = all-but-last-N bytes);
   add `--internal-tail` (last-N lines w/ reflex marker iff dropped — mirrors
   sequential arm; last-N bytes, no marker). Register `tail` in
   `PIPELINE_STANDIN` + registry claim + pin exception.
3. **Sequential arms:** `HeadLineCount` gains byte variants (transport
   decode via `shell_text_to_raw_bytes`, re-encode after selection — the
   `translate_tr` precedent); Tail arm gains byte selection when
   `can_execute` declines only for `-c` *and* candidate is a script.
   Gate: inline takeover only for script candidates — real binaries keep
   the external stage (byte-exact coreutils behavior preserved).
4. **Primary faces** (`builtins/head.rs`, `builtins/tail.rs`): accept `-c`
   (stream-and-stop for stdin; marker only for file line-mode per existing
   contract). Primary arms run the face when the resolved candidate is a
   script; otherwise decline to external as today.

Tests untouched: expected outputs are GNU-exact (head/tail byte & line
semantics verified against coreutils contract; tail marker is forkless's
documented Reflex contract, already pinned by the passing tail test).

## Receipt

- Suite: `cargo test --test transport_head_shim_regressions` →
  `12 passed; 0 failed … finished in 0.31s` (was 2/10 in 54.73s), exit 0.
  Re-verified after velamen A/B restore.
- Live probe (real `target/debug/forkless.exe`, hermetic shim rig): all 10
  failing shapes + guards PASS byte-exact (`seq5`, `seqps=141 0`, `yes`,
  `loop`, `headc`, `lines2`×2, `neg`, `heredoc`, `tail3` marker, `tailc`,
  `directc`), zero orphan processes.
- Lib pins: `cargo test --lib -- head tail command_registry pipeline` →
  54 passed, exit 0.
- Adjacent (serial): `issue2499` 5/5; `pipeline_streaming_regressions` 8/8;
  `fd0_consumption_cursor_transport_units` 4/4; `issue3785` 20/20.
  `issue761`: 11/12 — sole failure `unbounded_producer_pipestatus_is_sigpipe`
  (`yes|true` PS=0,0 vs GNU 141,0) **proven pre-existing** by velamen A/B:
  baseline sources (all 9 hunks reverted) reproduce `PS=0,0` ×5
  deterministically. Parallel-run flickers (`bounded_head_negative_control`,
  `nvm_ls_remote_shape`) pass serially — load flakes in real-binary suites.
- Files changed (SHA256[:12], velamen `*.bak-20261215-w12` beside each):
  `pipeline_exec.rs` 4825CF678CA5, `main.rs` DB2D6A5AF52E,
  `builtins/head.rs` 18609D7B5D2E, `builtins/tail.rs` E809259069A7,
  `lookup_paths.rs` 0876CBDF6C69, `path.rs` 8E053DCC3E88,
  `command_registry.rs` D89F52729574, `command_dispatch_primary.rs`
  A27F0150C3F2, `command_no_alias.rs` 55E268CE5653. Tests untouched.
  No commit/deploy (per brief).

## Open nutrients

- `issue761` PS=141 synthesis gap for absolute-path producers on Windows
  (pre-existing; candidate: `lingerer_sigpipe_status` arm keyed on the
  member's spawn class — absolute-path producer may take a different
  reap lane than bare-name).
- `yes` stand-in: if a *script* `yes` ever lands on PATH, the spec
  preference routes it to `--internal-yes`, whose EPIPE→exit(0) differs
  from GNU SIGPIPE-death 141 — same class as the PS gap; consider
  excluding producers from the script preference (consumers own
  termination; producers are terminated BY it).
- Head/tail faces now read staged stdin mirror (`face_stdin`) — other
  FaceSpec faces reading raw `io::stdin()` may share the `<file` gap
  (`head -n 2 < file` was silently empty pre-fix).

# forkless builtins — generated from FaceSpec (do not hand-edit contracts here)

Contract source of truth: `src/builtins/face_spec.rs` (one typed row per face).
This file is its rendered form. If behavior and this file disagree, the
registry + `doctor` probes win — fix the registry, regenerate this table.

Forkless (Rust) and Bun are the two fast substrates. The shell's job in this
estate: commands agents reach for first must be **native, fast, and honest** —
no PATH shim silently truncating, no timeout that looks like an empty result,
no detach that vanishes.

## Faces (from FaceSpec registry)

| Face | Version | Purpose | Marker stream | Exit codes | Stand-down forms |
|---|---|---|---|---|---|
| timeout | forkless timeout (LLM-labelled GNU-compatible) | Run a command with a time bound; kills the whole process tree on expiry (labelled, never silent). | stderr | 0, 124, 125, 126, 127 | — |
| nohup | forkless nohup (LLM-labelled GNU-compatible) | Run a command immune to hangups, detached, with its PID reported on stderr. | stderr | 0, 125, 126, 127 | — |
| setsid | forkless setsid (LLM-labelled GNU-compatible) | Run a command in a new session, detached from the caller's console. | stderr | 0, 125, 126, 127 | — |
| head | forkless head (Reflex labelled-cut face) | Print the first N lines; if lines are dropped, label exactly how many (Reflex cut). | stdout | 0, 1 | -c byte forms, multiple files |
| tail | forkless tail (Reflex labelled-cut face) | Print the last N lines; if lines are dropped, label exactly how many (Reflex cut). | stdout | 0, 1 | -f/-F follow, -c byte forms, multiple files |
| lsblk | forkless lsblk (native Windows enumeration) | List block devices / drives with sizes, types, filesystems, labels, and mountpoints. | none | 0, 1 | — |
| userland | forkless userland (owned GNU userland provisioner) | Provision and verify the forkless-owned GNU userland (coreutils set + agent bins). | none | 0, 1, 125 | — |

Examples per face: see `--help` output (generated from the same rows).

## Lane ownership (one authority per command shape)

| Shape | Owner | Contract |
|---|---|---|
| `grep`/`find` semantics | Reflex shims (PATH) | GNU BRE, fail-closed — forkless does not reimplement them |
| Pipeline `\| head` stages | forkless pipeline slot (inside forkless) | Inline labelled cut on pipe input; Reflex/Kairos strip applies outside forkless or inside `kairos run` argv |
| Pipeline `\| tail` stages | forkless pipeline slot | Last-N on pipe input, marker first |
| Failure suggestions (127) | fluxling hook (`executor/fluxling_hook.rs`) | Close matches on stderr via pens fluxling scoring; never auto-runs; `FORKLESS_NO_FLUXLING=1` opts out |

Composition rule inherited from Reflex: **no shape is rewritten twice.**
Unsupported forms stand down to the real external command — builtins never
fake success.

## Owned userland

The native `userland install` builtin provisions the GNU userland forkless
shells into (coreutils set + agent bins + MSYS runtime DLLs), sourced from a
donor bin dir (default Git for Windows `usr/bin`). Idempotent: existing bins
kept, missing copied, **every** present binary smoke-verified (`--version`);
zero installed + zero present is a loud failure, never a green noop.

PATH order (registry user PATH, deduped):
1. agent shims (`~/.local/bin`) — Reflex/kairos faces first
2. forkless userland root (`C:/Program Files/coreutils/bin`)
3. runtimes (Git, Python, cargo, bun)
4. System32 family last (Windows fallbacks never shadow userland)

Dupe rule: a name present in both 1 and 2 must be an intended Reflex pair
(`head`, `tail`); anything else is a shadow bug — remove the stale copy
(backup first). Hardlinked multicall exes must be de-linked per-name before
any replacement (copying over one link rewrites every applet's identity).

## Verification (executable, not prose)

- `doctor` — probes every FaceSpec claim live in subprocesses (31+ cells,
  shape matrix: direct/pipeline/capture/redirect/env-prefix/minimal-PATH/
  nested/command-prefix). Exit 1 names every broken cell.
- `cargo test --lib` for face unit suites.
- Live: `timeout 1 sleep-ish-cmd` → marker + rc 124; `printf 'a\nb\nc\n' | head -n2`
  → `a`, `b`, `[reflex: 1 of 3 lines omitted]`; `setsid true` → pid marker.

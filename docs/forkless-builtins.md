# forkless builtins — LLM-facing execution layer

Forkless (Rust) and Bun are the two fast substrates. The shell's job in this
estate is not just Bash semantics: the commands agents reach for first must
be **native, fast, and honest** — no PATH shim silently truncating, no
timeout that looks like an empty result, no detach that vanishes.

## Lane ownership (one authority per command shape)

| Shape | Owner | Contract |
|---|---|---|
| `timeout [-k][-s][-v][--preserve-status] DUR CMD` | forkless builtin | GNU exit contract (124 on expiry, 127 not-found, 126 not-runnable); kill prints `[forkless timeout: killed after Ns (SIGTERM); output above is complete as captured]` on stderr |
| `nohup [--foreground] CMD` | forkless builtin | Detached by default (Windows: DETACHED_PROCESS), `[forkless nohup: pid=N]` marker; tty stdout appends to `nohup.out`; `--foreground` propagates exit |
| `setsid [--wait] CMD` | forkless builtin | New-session detached spawn, `[forkless setsid: pid=N]` marker; `--wait` propagates exit |
| `head [-n N\|-nN\|--lines=N\|-NUM] [FILE]` | forkless builtin (Reflex contract) | First N lines exactly, then `[reflex: D of T lines omitted]` iff dropped (total = newline count, wc -l semantics) |
| `tail` (same forms) | forkless builtin (Reflex contract) | Marker first, then last N lines; `-f/-F` and `-c` stand down to external |
| `grep`/`find` semantics | Reflex shims (PATH) | GNU BRE, fail-closed — forkless does not reimplement them |
| Pipeline `\| head` stages | Reflex bash shim / Kairos MITM | Stripped silently in pipelines; labelled cut is for direct use only |

Composition rule inherited from Reflex: **no shape is rewritten twice.**
Unsupported forms (byte counts, multiple files, follow mode) stand down to
the real external command — builtins never fake success.

## Owned userland

the native `userland install` builtin provisions the GNU userland forkless shells
into (coreutils set + agent bins `diff/patch/sed/awk/tar/jq/rsync/...` +
MSYS runtime DLLs), sourced from a donor bin dir (default Git for Windows
`usr/bin`). Idempotent: existing bins are kept, missing ones copied, every
copied binary smoke-verified with `--version`.

PATH order (registry user PATH, deduped):
1. agent shims (`~/.local/bin`) — Reflex/kairos faces first
2. forkless userland root (`C:/Program Files/coreutils/bin`)
3. runtimes (Git, Python, cargo, bun)
4. System32 family last (Windows fallbacks never shadow userland)

Dupe rule: a name present in both 1 and 2 must be an intended Reflex pair
(`head`, `tail`); anything else is a shadow bug — remove the stale copy
(backup first), as was done for the old reflex strip-`timeout`.

## Verification

- `cargo test builtins::timeout builtins::nohup builtins::setsid builtins::head builtins::tail`
- Live: `timeout 1 sleep-ish-cmd` → marker + rc 124; `printf 'a\nb\nc\n' | head -n2`
  → `a`, `b`, `[reflex: 1 of 3 lines omitted]`; `setsid true` → pid marker.

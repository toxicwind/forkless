# forkless

**A Bash-compatible shell engine for Windows that agents can drive safely — native faces, a spawn governor, and no silent failures.**

[![CI](https://github.com/toxicwind/forkless/actions/workflows/ci.yml/badge.svg)](https://github.com/toxicwind/forkless/actions/workflows/ci.yml)
[![Version](https://img.shields.io/github/v/release/toxicwind/forkless?label=version)](https://github.com/toxicwind/forkless/releases)
[![Rust](https://img.shields.io/badge/rust-1.91%2B-blue)](https://www.rust-lang.org)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)
[![Sill conformance](https://img.shields.io/badge/sill%20conformance-76%2F108-brightgreen)](docs/forkless.md)

![forkless](assets/header.png)

`forkless` is a fork of [unixwin/rubash](https://github.com/unixwin/rubash): a
Bash engine rewritten from scratch in Rust, running natively on Windows with
no POSIX emulation layer. The upstream engine owns the hard contract —
in-process subshells, a real file-descriptor table, and real processes only
at true boundaries. This fork adds what automated agents actually trip on:

- **Labelled native faces** — 15 built-in commands (`timeout`, `nohup`,
  `setsid`, `head`, `tail`, `lsblk`, `ps`, `pgrep`, `pkill`, `killall`,
  `pstree`, `w`, `git`, `gitw`, `userland`) implemented natively in Rust.
  They say what they did: `timeout` names itself when it kills, `head`/`tail`
  report exactly how many lines they dropped, background jobs report their
  PID. No silent truncation, no vanishing commands. `git`/`gitw` delegate to
  the real git binary (`gitw` windowless).
- **Contracts as code** — one typed registry (`src/builtins/face_spec.rs`)
  generates each face's help/version text and gates dispatch. The `doctor`
  command probes every claim live:

  ```console
  $ forkless -c doctor
  doctor: 60 cells, all hold
  ```

- **Spawn governor** (`src/governor.rs`) — every process spawn (external
  commands, pipeline stages, command substitution, hooks, `timeout`, doctor
  probes, remote execution) must first obtain a lease: depth caps,
  cycle/budget/stale-epoch denial, hedged admission, and an optional JSONL
  audit ledger (`FORKLESS_GOV_LEDGER`). Denials and waits are loud, never
  empty output. Inspect it with `forkless --governor` or
  `forkless governor audit|head|replay|gossip|queue`.
- **Fair queueing behind the governor** (`src/govqueue.rs`) — a host-wide
  weighted-fair queue with complexity-weighted costs, priority lanes,
  per-flow lanes, and sojourn deadlines. Waiting work takes its turn instead
  of spinning or dying silently. Disable with `FORKLESS_GOV_QUEUE=off`.
- **Stupid-script watch** — before running a command, a classifier flags
  inline-code blobs, sleep-poll loops, truncation reads, and no-op lines
  with a plain rewrite hint on stderr. Nothing runs automatically;
  `FORKLESS_NO_FLUXLING=1` silences it. Failed commands get scored
  suggestions from a remote helper, failing open to a plain 127.
- **Native remote execution** (`forkless pens run|exec|put|log`) — quote-safe
  remote shell execution as a first-class command (base64 transport, login
  prologue, bounded SSH), governor-leased like every other spawn. Bare
  `forkless pens -c/-d/-l/-o/-H/-h/-p/--put/--exec` flags keep existing
  call sites working unchanged.
- **Contained one-shot runs** (`src/settle.rs`) — a `-c` invocation or script
  file reaps its descendant processes at exit, deepest first, so headless
  agent runs do not leak processes. Interactive sessions keep normal
  background-job behaviour.
- **Windowless on Windows** — headless tool shells spawn children with
  `CREATE_NO_WINDOW`: no console flashes, no focus theft.
- **Owned coreutils** — `userland install` copies the Git-for-Windows
  coreutils set into a forkless-owned directory instead of borrowing another
  tool's installation at runtime.
- **LF-canonical scripts** — LF line endings enforced in CI and pre-commit;
  one leading UTF-8 BOM stripped at the script boundary; CR preserved as
  data in heredoc bodies.

## Quickstart

```bash
git clone https://github.com/toxicwind/forkless.git
cd forkless
cargo build --release
export PATH="$PWD/target/release:$PATH"   # debug build: use target/debug
forkless -c 'doctor'                      # doctor: 60 cells, all hold
forkless -c 'lsblk -o NAME,SIZE,TYPE,FSTYPE,LABEL,UUID'
forkless --governor
```

On Windows the binary is `target\release\forkless.exe`. Run a script with
`forkless script.sh` (exit status is the script's, errors verbatim), embed
it as a Rust library via the `forkless` Session API, or use
`crates/forkless-host` as the reference host layer.

## Status — measured, dated

- **Sill conformance: 76/108** in the Dec 13 rerun ledger
  ([`docs/forkless.md`](docs/forkless.md)). The linked baseline report
  ([`tests/conformance/sill/report.md`](tests/conformance/sill/report.md))
  is the earlier Dec 11 run at 65/108; treat it as the baseline the Dec 13
  run improved on, not as the current number.
- **`doctor`: 60 cells, all hold** — re-probed live on 2026-12-15.
- Known residuals, the focus-stealer incident history, and what is not yet
  fixed are written down plainly in
  [`docs/retrospective-20261213.md`](docs/retrospective-20261213.md).
  Numbers there are dated; re-measure before quoting them as current.

## Upstream credit

The shell engine (lexer, parser, expansion, executor, builtins) is upstream
work from [unixwin/rubash](https://github.com/unixwin/rubash), forked and
extended here. Upstream's compatibility claims, benchmarks, and release
history belong to that project — read them there. Fork-specific behaviour
is documented in [`docs/forkless.md`](docs/forkless.md) and
[`docs/forkless-builtins.md`](docs/forkless-builtins.md). Remotes: `origin`
([toxicwind/forkless](https://github.com/toxicwind/forkless)) · `upstream`
([unixwin/rubash](https://github.com/unixwin/rubash)).

## Documentation

- [`docs/forkless.md`](docs/forkless.md) — fork ledger and design notes
- [`docs/forkless-builtins.md`](docs/forkless-builtins.md) — face surface
- [`docs/blocking-sleep-audit-20261215.md`](docs/blocking-sleep-audit-20261215.md) — governor funnel audit
- [`AGENTS.md`](AGENTS.md) — contributor rules (GNU Bash C source is the behavioural spec; no symptom-guard patches)
- [`CONTRIBUTING.md`](CONTRIBUTING.md) — how to build, test, and submit

## License

MIT — see [LICENSE](LICENSE).

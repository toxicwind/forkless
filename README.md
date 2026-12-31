<p align="center">
  <img src="assets/banner.png" alt="Ionone (formerly forkless) - Bash-compatible shell engine for Windows and AI agents" width="100%" />
</p>

# Ionone (formerly forkless)

[![CI](https://github.com/toxicwind/forkless/actions/workflows/ci.yml/badge.svg)](https://github.com/toxicwind/forkless/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/toxicwind/forkless?label=release)](https://github.com/toxicwind/forkless/releases)
[![Rust 1.91+](https://img.shields.io/badge/rust-1.91%2B-blue.svg)](Cargo.toml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Sill Conformance](https://img.shields.io/badge/sill%20conformance-76%2F108-brightgreen.svg)](docs/forkless.md)

**Ionone (formerly `forkless`) is a Bash-compatible shell engine in Rust built for Windows, Styrax terminal integration, and automated AI agents - 15 labelled native faces, a lease-based spawn governor, fair queueing, and no silent failures.**

`forkless` is a fork of [unixwin/rubash](https://github.com/unixwin/rubash): a Bash engine rewritten from scratch in Rust that runs natively on Windows without a POSIX emulation layer. The upstream engine provides in-process subshells, a real file-descriptor table, and explicit process boundaries; `forkless` layers on the operational safety rails automated agents need when running unattended shells.

## Architecture

```mermaid
flowchart TB
    IN["CLI / Script / Library Session API"]

    subgraph CORE["Rust Shell Engine"]
        LEX["Lexer · Parser · Expansion · Executor"]
        FACES["<b>15 Labelled Native Faces</b><br/>src/builtins/face_spec.rs<br/>timeout · nohup · setsid · head · tail<br/>lsblk · ps · pgrep · pkill · killall · pstree · w<br/>git · gitw · userland"]
        GOV["<b>Spawn Governor</b><br/>src/governor.rs<br/>depth caps · cycle/budget/epoch denial<br/>optional JSONL ledger"]
        QUEUE["<b>Weighted-Fair Queue</b><br/>src/govqueue.rs<br/>complexity costs · priority &amp; flow lanes<br/>sojourn deadlines"]
        SETTLE["<b>Contained Exit Reaping</b><br/>src/settle.rs<br/>deepest-first descendant cleanup on -c/script"]
    end

    REMOTE["<b>Native Remote Exec</b><br/>src/pens_remote.rs<br/>base64 transport · bounded SSH"]
    HOST["<b>Reference Host Layer</b><br/>crates/forkless-host"]

    IN --> LEX
    LEX --> FACES
    LEX --> GOV
    GOV --> QUEUE
    QUEUE --> SETTLE
    GOV --> REMOTE
    IN --> HOST
```

## Key Capabilities

- **Labelled native faces** ([`src/builtins/face_spec.rs`](src/builtins/face_spec.rs)) - 15 built-in commands (`timeout`, `nohup`, `setsid`, `head`, `tail`, `lsblk`, `ps`, `pgrep`, `pkill`, `killall`, `pstree`, `w`, `git`, `gitw`, `userland`) implemented natively in Rust. They report exactly what they did: `timeout` names itself when killing, `head`/`tail` report dropped line counts, and background jobs emit PIDs. `git`/`gitw` delegate to the real `git` binary (`gitw` windowless).
- **Contracts as code (`doctor`)** - One typed registry generates each face's help/version output and gates dispatch. Run `forkless -c doctor` to probe live contract cells.
- **Spawn governor** ([`src/governor.rs`](src/governor.rs)) - Every process spawn (external commands, pipelines, command substitution, hooks, `timeout`, `doctor` probes, remote execution) acquires a lease with depth caps, cycle/budget/stale-epoch denial, hedged admission, and optional JSONL ledger (`FORKLESS_GOV_LEDGER`). Inspect with `forkless --governor` or `forkless governor audit|head|replay|gossip|queue`.
- **Fair queueing** ([`src/govqueue.rs`](src/govqueue.rs)) - Host-wide weighted-fair queue with complexity-weighted costs, priority lanes, per-flow lanes, and sojourn deadlines. Disable with `FORKLESS_GOV_QUEUE=off`.
- **Pre-execution anti-pattern watch** - Classifies inline-code blobs, sleep-poll loops, truncation reads, and no-op lines with plain rewrite hints on stderr before execution (`FORKLESS_NO_FLUXLING=1` silences).
- **Native remote execution** ([`src/pens_remote.rs`](src/pens_remote.rs)) - Quote-safe, base64-transported, bounded SSH execution governed by the same lease system.
- **Contained one-shot runs** ([`src/settle.rs`](src/settle.rs)) - `-c` invocations and script runs reap descendant processes deepest-first on exit; interactive sessions keep normal background-job semantics.
- **Windowless on Windows** - Headless tool invocations spawn children with `CREATE_NO_WINDOW` to prevent console flashing and focus theft.
- **LF-canonical scripts** - LF line endings enforced in CI and pre-commit; leading UTF-8 BOM stripped at script boundary; CR preserved as data in heredocs.

## Quickstart

```bash
git clone https://github.com/toxicwind/forkless.git
cd forkless
cargo build --release
export PATH="$PWD/target/release:$PATH"   # debug build: use target/debug

forkless -c 'doctor'
forkless -c 'lsblk -o NAME,SIZE,TYPE,FSTYPE,LABEL,UUID'
forkless --governor
```

On Windows, the compiled binary is `target\release\forkless.exe`. Embed `forkless` as a Rust library via its `Session` API, or consume [`crates/forkless-host`](crates/forkless-host) as the reference host layer.

## Verified Status & Documentation

- **Sill conformance:** `76/108` in the Dec 13, 2026 rerun ledger ([`docs/forkless.md`](docs/forkless.md)); earlier baseline report at `65/108` lives in [`tests/conformance/sill/report.md`](tests/conformance/sill/report.md).
- **Known residuals & history:** [`docs/retrospective-20261213.md`](docs/retrospective-20261213.md) documents dated findings plainly.
- **Live `doctor` contract suite:** `64` cells probed via `forkless -c doctor` (`59/64` pass on Linux headless test hosts where `shape.*` probes expect Windows-style `lsblk` formatting).

| Topic | Path |
| --- | --- |
| Fork ledger & design notes | [`docs/forkless.md`](docs/forkless.md) |
| Native face surface | [`docs/forkless-builtins.md`](docs/forkless-builtins.md) |
| Governor funnel audit | [`docs/blocking-sleep-audit-20261215.md`](docs/blocking-sleep-audit-20261215.md) |
| Contracts registry | [`src/builtins/face_spec.rs`](src/builtins/face_spec.rs) |
| Spawn governor & queue | [`src/governor.rs`](src/governor.rs) · [`src/govqueue.rs`](src/govqueue.rs) |
| Process exit reaping | [`src/settle.rs`](src/settle.rs) |
| Contributor rules | [`AGENTS.md`](AGENTS.md) · [`CONTRIBUTING.md`](CONTRIBUTING.md) |
| Security policy | [`SECURITY.md`](SECURITY.md) |

## Upstream Credit

The core shell engine (lexer, parser, expansion, executor, builtins) originates from [unixwin/rubash](https://github.com/unixwin/rubash). Upstream compatibility claims, benchmarks, and release history belong to that project.

## License

MIT - see [LICENSE](LICENSE).

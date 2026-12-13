# Contributing to forkless

Forkless is a fork of unixwin/rubash. Engine semantics come from GNU Bash
5.3 C source (`third_party/bash/`) — cite the owning C function in every
semantic change (see AGENTS.md). When in doubt: probe WSL GNU Bash 5.3 from
a script file, then edit.

## Setup

```bash
git clone https://github.com/toxicwind/forkless.git
cd forkless
cargo build
```

Requires Rust 1.91+ (MSVC toolchain on Windows).

## Tests

```bash
cargo test --lib                      # unit suite (fast)
cargo test --test audit_regressions   # regression ledger
bash tests/conformance/runner.sh      # conformance slices (bounded runs)
```

Run your tests detached with a log file; poll the log, never sleep-wait.
Report before/after counts from raw output.

## Rules worth knowing

- **Cite GNU C** (`file:line function`) before semantic edits; WSL 5.3
  script-file probes, never Git Bash or the winuxsh shim as oracle.
- **No whack-a-mole guards** — fix the wrong invariant or invert admission
  to a whitelist that falls through to the real parser (AGENTS.md).
- **Contracts live in code** — faces declare behavior in
  `src/builtins/face_spec.rs`; `doctor` probes claims live. Docs describe,
  the registry enforces. Update both in the same commit.
- **Scoped commits** matching recent style (`fix(scope):`, `feat(faces):`).
  Never `git add -A` sweep strangers' staged work.
- rustfmt is a pre-commit hook (`scripts/git-hooks`); don't bypass it.

## Pull requests

One concern per PR. Include: GNU citation, WSL probe output, before/after
test counts. Expect the captain model on `src/lexer/continuation.rs`
(propose diffs there, don't edit directly).

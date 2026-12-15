# IMBIBE — forkless code map (2026-12-15)

Code-first snapshot. Md treated as outdated until re-verified
against this map; update this file from code, never the reverse.

## Dispatch (src/main.rs)

- Meta-verbs before shell startup: `governor audit|head|replay|gossip|queue`,
  `pens run|exec|put|log` (+ rsh-compatible bare flags).
- Shell personas: default msys, `RUBASH_IDENTITY=native`; embedded
  engine for omp bash tool (`$0=bash` 5.3.0, no faces).

## Faces (doctor-probed, src/builtins/doctor.rs)

15 faces (timeout, lsblk, userland, killall, git/gitw delegates,
ssh_guard, + spec-generated cells). Doctor cells: 57 baseline +
3 fluxling noop cells (suggest.live / stupid.sleep / stupid.inline)
= 60. README doctor count is stale until live doctor run confirms.

## Governor (src/governor.rs)

- Funnels: timeout, exec (x2), agent_exec, comsub fast-path,
  doctor probes, trap_exec, path, userland, ssh_guard — all loud
  err_line/err_str on Waiting/Forbidden (see
  docs/blocking-sleep-audit-20261215.md).
- Admission: `admit_verdict` wrapper -> `admit_verdict_inner`;
  pacemaker bucket (256 cap, 64/s refill) + GovQueue global slice.

## GovQueue (src/govqueue.rs)

- Host-wide WFQ ticket queue on disk (per-key ticket files,
  lockless): complexity cost, priority classes (hop lanes:
  HookLookup/governor/pens), per-flow lanes, sojourn deadlines
  (SALT fail-fast), token bucket files (rate refill, spent-window
  dedup). Env: `FORKLESS_GOV_QUEUE=off` disables;
  `FORKLESS_GOV_QUEUE_DIR` overrides state dir.
- Wired: pacemaker_try charges global bucket (bypass on grant);
  Waiting verdicts enqueue + wait bounded, then bypass-retry.

## Fluxling hook (src/executor/fluxling_hook.rs)

- Failure suggestions: `forkless pens run` transport (native face,
  script on stdin) -> pens fluxling difflib scoring -> stderr
  candidates. Fail-open to plain 127.
- Stupid-script watch: `warn_stupid` pre-dispatch classifier
  (inline-code / sleep-poll / truncation-read / noop-line) ->
  loud stderr hint, execution proceeds. Opt-out
  `FORKLESS_NO_FLUXLING=1`.

## Pens remote (src/pens_remote.rs)

- Native `forkless pens` primitive: run/exec/put/log + bare rsh
  flags (-c/-d/-l/-o/-H/-h/-p/--put/--exec). Base64 ship with
  login prologue, ssh bounds BatchMode/ConnectTimeout=5/
  ServerAlive. Shim `~/.local/bin/rsh` execs `forkless pens`;
  sh canonical retired to `~/.local/share/forkless/retired-20261215/`.

## Known md drift (hyper-update owed)

- README.md: REBUILT from scratch 2026-12-15 (was: forkless section stacked
  on a pasted upstream rubash README, 593 lines). Doctor count now live-probed:
  `forkless -c doctor` -> "60 cells, all hold" (2026-12-15,
  target/issue-suites/results-doctor-live4.txt). Governor section includes
  GovQueue. Pre-rebuild copy kept as README.md.bak-20261215-readme-rebuild.
  Note: `forkless doctor` as argv does NOT dispatch the builtin (treats it
  as a script path, exit 127); `-c doctor` is the working form.
- docs/performance.md: Linux VM scope only; Windows numbers are
  local interleaved bench (scripts/bench-interleaved.py).
- RSH-INTEGRATION.md / README-pens-mount.md: retired 2026-12-15
  (velamen in ~/.local/share/forkless/retired-20261215/); this
  file + pens_remote.rs module doc are the live contract.

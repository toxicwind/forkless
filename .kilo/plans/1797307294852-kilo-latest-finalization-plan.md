# kilo-latest finalization — hyperorchid-nosubagent execution plan (2026-12-15)

## Objective

`kilo-latest-insiders` launches VS Code Insiders with OUR kilo-vscode
build: canonical source `P:\olympus\product\kilo` (7.8.44) + the
kilo-latest patch lane applied cleanly (nothing quarantined — broken
patches are fixed forward), installed VSIX == source version, runtime
sentinel proven in the installed binary — all before the operator's
VS Code restart.

## Governing constraints (recalibrated, operator-directed)

- **No locks, no sandbox, no "sibling dirt."** Every dirty file in a
  touched repo gets committed (`git add -A` per repo, scoped message
  naming the whole batch) and pushed to `origin/main`. If a repo has
  no upstream, `git init` + create `toxicwind/<repo>` + push `main`.
  Mass churn is allowed; destructive cleanup of generated junk
  (`.old-pending`, stale `.bak` litter) is allowed with receipts.
- **Forward only.** No rollback commits, no `checkout -f`, no restoring
  `.bak` over live trees — except the sanctioned rename-aside swap
  pattern for locked binaries (old file aside → new file in → verify).
- **Collaboration is session-to-session + board + squawk agent chat, all
  three, always.** Every lane-size work item is broadcast on the board
  (`board_post`) and mirrored to squawk fleet chat with its receipt;
  conflicts digest loudly, first valid wins. No file ownership.
- **Executor = hyperorchid-nosubagent seat itself.** No subagents.
  Execution = parallel `background_process` plants + `ssh pens` batches
  harvested by receipt file (start → completion event → file read).
  Zero `sleep`, zero status-poll loops, zero timeout-as-wait: timeouts
  are failfast ceilings on observable progress only (ORCHID.md
  "Time bounds" section, landed this session).
- **Tooling first-class, always:** qgrep for pattern searches (never
  inline shell regex), script files for remote code, LSP/Serena/AST
  extreme-first for code questions (hyphae), complex Bun async scripts
  via files, pinned bun 1.4.4 where the build gates on it.
- The agent never restarts VS Code or pens. Only pens network
  disconnect / host restart are forbidden actions; pitchfork
  stop/start of any service is free.

## Verified current state (probed live 2026-12-15 ~21:10Z)

1. **Launcher attachment half-fixed.** `~/.local/bin/kilo-latest` is now a
   regular file (7882 B, md5 `4fb895e5…` == canonical
   `P:\olympus\product\kilo\tools\fork\kilo-latest`) — content correct,
   but copies drift; it must be a symlink/junction to canonical.
2. **Installed VSIX is stale:** 7.8.9 vs source 7.8.44; binary sha
   `7ce42d73…`, zero `SKILLFOLIO_ROOT`/`skillfolio` hits (string absence
   alone is not proof — runtime sentinel in slice 5 is).
3. **Canonical P: HEAD `06cd5a47e0`** already carries core skillfolio
   registration (`23b6f0e4`, `plugin/skill.ts:51`) and loop-guard harvest
   exemption (`10925c48b3`, `loop-guard.ts:89`).
4. **V1 loader gap:** `packages/opencode/src/skill/index.ts` lacks the
   skillfolio scan; the +16-line fix exists as clone diff
   `C:/dev/kilo-build` and was extracted to
   `~/.kilo/patches/velamen-skillfolio-v1-loader.patch` (1318 B,
   `git apply --check` exit 0 against canonical HEAD).
5. **Patch lane truth:** manifest `~/.kilo/patches/manifest.json` lists
   6 patches (base `23b6f0e4`); real files live in SSOT
   `P:\flux\product\fluxling-patches\patches\kilo\`. The zero-byte
   placeholders in `.quarantine-20261215/` are superseded stubs — per
   operator recalibration they are **fixed forward in this plan**
   (slice 2), not left quarantined.
6. **VSIX build blocker:** `kilo-latest --vsix` fails at
   `prepare:cli-binary` (`script/local-bin.ts` exit 2, child output
   swallowed). Clone build proved opencode CLI builds under pinned
   bun 1.4.4; local-bin re-invokes `bun run build --single` resolving
   bun from PATH (chocolatey 1.4.6-canary) — prime suspect, to confirm
   in slice 4 step 1.
7. **Related orchid verb: velamen** (existing, `gen-verbs.ts:45` —
   "dead scaffold kept as infrastructure beside live files
   (backups/patches/docs)"). The patch lane is velamen machinery; the
   new `.patch` is authored under it. No new verb required.
   `digest` governs later re-emission into canonical source.

## Execution slices (nosubagent seat, bgp plants, todoban-pulled)

### 1. True symlink attachment
- Velamen note beside launcher recording old target (copy→symlink change).
- Replace the regular file with a real symlink to canonical P: launcher
  via Git Bash `ln -sf` with `MSYS=winsymlinks:nativestrict` (fallback:
  junction via `cmd /c mklink /J`), then verify `is_symlink == True` and
  `os.readlink` resolves under `P:/olympus/…`. A copy is a failed check.
- First-class: `kilo-latest-insiders` (1770 B, already correct) stays;
  its rebuild trigger now resolves through the corrected symlink.

### 2. Fix every lane patch forward (no quarantine)
- For each of the 10 zero-byte stubs (fork-launch, surface-core,
  surface-kilo-vscode, surface-opencode, vsix, overflow,
  browser-engine, lsp-tsgo-win32, mcp-tool-card + `.bak-…-empty` twins):
  census the SSOT fluxling lane (`P:\flux\product\fluxling-patches\patches\kilo\`
  + omp lane if present) for the real content; where a real patch
  exists, copy it into `~/.kilo/patches/` under its canonical name and
  `git apply --check` against canonical HEAD; where content drifted,
  regenerate the patch from canonical HEAD (forward fix, velamen
  `.bak-20261215-*` beside any replaced file). Zero-byte stubs that
  are genuinely superseded get a one-line `SUPERSEDED-BY-<sha>` header
  patch replacement or deletion receipt — never silent quarantine.
- Regenerate manifest (`patch-lane.ts save/status`): no drift, base ==
  current HEAD, every on-disk patch manifested.
- Acceptance: `kilo-latest` boot (non-vsix mode, short timeout probe)
  prints zero `WARN patch did not apply cleanly` lines.

### 3. Land the new velamen patch into canonical flow
- `velamen-skillfolio-v1-loader.patch` already apply-checks clean.
  Manifest it (slice 2 save), confirm lane boot applies it (reverse-check
  skip on second boot = already-applied proof).
- Dogfood: after VSIX installs, fold the patch into canonical source as
  its own commit (`digest` phase) only after runtime sentinel passes.

### 4. Unblock the VSIX package build
- Step 1 (diagnose, <5s probes): run `bun script/local-bin.ts --force`
  in `packages/kilo-vscode` (canonical tree) with output to file; read
  the swallowed child error. Check bun resolution: `where bun` must be
  pinned 1.4.4 first on PATH for the package run (clone at
  `C:/dev/kilo-build` + `~/.local/share` bun144 dir is the proven path).
- Step 2 (fix forward, mass-churn allowed): if the gate is the bun pin,
  prepend pinned bun dir to PATH for the `kilo-latest --vsix` invocation
  and/or patch `local-bin.ts` to resolve the repo-pinned bun
  (.bun-version / packageManager field) instead of PATH luck — prefer
  the code fix (whitelist correctness over launcher env).
- Acceptance: `kilo-latest --vsix` exit 0, log tail
  `VSIX installed from patched tree: …7.8.44….vsix`.

### 5. Post-install verification (before restart)
- Installed ext version == source (7.8.44 or `7.8.44-snapshot*`).
- Installed `bin/kilo.exe` sha256 ≠ `7ce42d73…`.
- **Runtime sentinel:** installed binary `--pure debug skill` JSON
  contains `ssh-pens-and-bgp` (skillfolio-only skill; absent from
  `~/.agents/skills`). Old binary must not list it; new binary must.
  Edit-visibility leg (V2 marker) already runtime-proven for built
  binary shape; re-run against installed binary if time permits.
- Patch-lane status clean; quarantine dir empty of live patches
  (slice 2 receipts).

### 6. Commit-all + push sweep (recalibrated git doctrine)
- Per touched repo (kilo canonical, forkless, skillfolio, stamp,
  geode/mimetite, crypt wtf, pack): `git add -A`, one scoped message
  per repo naming the batch, push `main` to `origin` (fork remote
  `toxicwind/kilo-code` for kilo — upstream Kilo-Org 403 is expected;
  init `toxicwind/<repo>` where no upstream exists).
- Broadcast each push receipt on board + squawk fleet chat same turn.

### 7. Todoban discipline throughout
- Every slice above already has TB cards from the 60+ seed (TB-062…094
  + pre-existing TB-001…061); claim → execute → close with evidence
  quote in the same turn; every finding appends ≥1 new card same turn;
  board reconciled before any status report.
- New cards expected from slice 2 (stub-by-stub outcomes) and slice 4
  (local-bin bun-resolution fix) — file them the turn they surface.

## Risks

- VS Code running (operator mid-restart): `--install-extension --force`
  stages on disk; slice-5 on-disk verification is the gate, in-editor
  state is not consulted.
- Two concurrent `--vsix` runs collide on `bin/kilo.exe`: single-flight
  (one plant at a time per build tree; the duplicate from this session
  was killed by process census, receipted).
- P: mount latency in package step: fallback build tree
  `C:/dev/kilo-build` @ `23b6f0e4` + lane patch (runtime-proven shape).
- Symlink on Windows needs native-symlink MSYS mode; junction fallback
  is receipted equivalence, copy is failure.

## Acceptance (all must hold before restart)

1. `kilo-latest` is a true symlink to canonical P: launcher.
2. Zero quarantined stubs: every lane patch applies clean or is
   receipted-superseded; manifest matches disk; boot prints no WARNs.
3. `velamen-skillfolio-v1-loader.patch` manifested + applied.
4. `kilo-latest --vsix` exit 0; installed == source version.
5. Runtime sentinel skill listed by installed binary.
6. `kilo-latest-insiders --version` shows matching source/installed.
7. All touched repos `git add -A` committed + pushed to origin/main
   (or `toxicwind/**` initialized), receipts on board + squawk.

inform user they should restart. Mutate your plan for hyperorchid-nosubagent, NO SUBAGENT VERSION REALLY, instead of architect-code

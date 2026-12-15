# kilo-latest Insiders attachment + new patch plan (2026-12-15, hyperorchid-nosubagent execution)

## Objective

`kilo-latest-insiders` launches VS Code Insiders running OUR
`kilo-vscode` build (pens canonical, patched tree), with the patch lane
healthy — broken patches FIXED (never quarantined-as-state) — and one
explicit NEW `.patch` improving agent work. Executor:
**hyperorchid-nosubagent** seat, directly. No subagents, ever. Long
jobs run as background executors (forkless bash / ssh-pens script-file
receipts per the orchid-bgp skill); the seat works other cards
alongside and harvests whole receipt files on completion events.

Verb: **`splice`** (exists — `crypt/product/hyperorchid/doctrine/RHIZOME/SPLICE.md`,
in both AGENTS.md verb indexes, gen-verbs census-clean): cut a living
patch from current growth, store it in the lane, re-graft idempotently
at every boot. Related standing verbs: **velamen** (shed beside
edits), **hyphae** (LSP/AST-first navigation), **coil** (anchor when
spinning without receipt).

## Operating law (recalibrated 2026-12-15 — supersedes all prior framing)

1. **No locks, no sandbox, no "sibling dirt".** Dirty is dirty; whoever
   is in the tree commits it. "Not mine" is retired vocabulary.
2. **Git law (mass churn):** in every touched repo — `git add --all`,
   a fresh commit message covering ALL dirty files, push to the
   toxicwind upstream `main`. If a repo has no toxicwind remote:
   `git init` / `git remote add origin https://github.com/toxicwind/<repo>.git`,
   first commit on `main`, push. Known upstreams (probed): forkless
   `origin`=toxicwind/forkless ✓; kilo `fork`=toxicwind/kilo-code
   (push target; Kilo-Org `origin` is fetch-only upstream — push
   `fork main`, receipt it); crypt per its existing origin.
3. **Collaboration triad (all three, every milestone):** (a) session
   board (`board_post`/`board_read`), (b) squawk tasks (todoban lane
   flow: claim → execute → done with evidence quote citing TB-ID),
   (c) agent chat (squawk fleet / pens-chat surface). A silent channel
   is a loud marker in the receipt, never an omission.
4. **Tooling latitude:** complex Bun async scripts first (bun ==
   npm-compatible; canary/nightly deps allowed), binaries installed to
   PATH allowed, passwordless sudo allowed (user `toxic` on pens,
   `snackyslaptop` via gsudo locally), hyper regex replace allowed
   (`scripts/mass-replace.ts` standing tool), destructive edits
   allowed. Velamen `.bak-<date>-<slug>` beside load-bearing edits
   stays — as shed evidence, not as a permission gate.
5. **Hyphae law:** LSP/AST navigation first (`workspaceSymbol`,
   `documentSymbol`, `findReferences`, `hover`); text grep/flat reads
   are the last resort when no symbol path exists.
6. **Execute, don't audit-audit-audit.** Every step ends in a state
   change or a receipted blocker. Timeouts are ceilings inside
   scripts, never waits in the turn; no sleep-polling anywhere.
7. **≥3 new todoban cards per completion**, minted from findings
   (outside-the-box candidates are listed in step 7).

## Verified state (probed live 2026-12-15 — do not re-assume)

- Canonical tree: pens `~/pens/olympus/product/kilo`, HEAD `06cd5a47e0`
  (laptop `P:` SMB and pens-local agree). `C:/dev/kilo` RETIRED per
  AGENTS §6; laptop `~/.local/bin/kilo-latest` is the TB-027
  host-aware shim (pens-native on Linux, mount-candidate on Windows),
  symlink chain `kilo`, `kilo-code` → it.
- **Stale VSIX (the defect):** installed
  `kilocode.kilo-code-7.8.9-win32-x64` vs source `package.json`
  **7.8.44**; no fresh `.vsix` artifact in `packages/kilo-vscode/`.
- `kilo-latest-insiders` (laptop `~/.local/bin/`): version-guards,
  rebuilds via `kilo-latest --vsix` when stale (skip:
  `KILO_INSIDERS_SKIP_REBUILD=1`), execs Insiders. Not yet
  smoke-launched against a fresh VSIX.
- Patch lane (`~/.kilo/patches/`, manifest base `06cd5a47e0`):
  `0001-forkless-lanes.patch` (wake service + governor status service,
  registered in `extension.ts` activate), `velamen-skillfolio-v1-loader.patch`,
  `surface-core/-kilo-jetbrains/-kilo-vscode/-opencode.patch` (re-cut
  working copies in lane root). `overflow.patch` DEFECT: captures
  litter (`.tb027*` receipts, shim `.bak-*`) — capture mechanism is
  `patch-lane.ts:227 treeDirtyPaths` (excludes lockfiles +
  ignore-prefixes only). `.quarantine-20261215/` holds 10 ZERO-BYTE
  husks (`fork-launch`, `vsix`, old `surface-*`, `*.bak-20261213-empty`)
  + receipt README.
- Kilo tree dirty (32 entries): real work (loop-guard harvest reset,
  worker auth overwrite, steering rules, shell prompt routing,
  ego-backend, config.ts +13) + accidents: staged junk
  `packages/opencode/{2500,350,400,500,600,700,900}` (131–387 B
  redirect accidents) and staged `*.bak-20261215-*` velamen.
- Forkless tree dirty (4): two plan files, `src/executor/path.rs`,
  `.kilo/kilo.jsonc`.
- Flood-lane executor receipt TRUNCATED mid-compile (died with seat
  switches; `charge_weight` exists at `governor.rs:1488` via LSP):
  TB-051 test verdict UNVERIFIED — step 0 replants it serialized.
- Channels live: session board (participants + history readable),
  squawk fleet tasks (TB-001..103 flow all day), pens-chat per
  agent-chat skill (verify in step 0).

## Decisions (settled defaults — flip only on probe evidence)

1. **Build host = pens** (package on pens-local disk, scp `.vsix` down,
   install on laptop). SMB `P:` builds fallback only.
2. **Broken patches are fixed in-plan** (re-cut + apply-verify, or
   funeral receipt) — quarantine is never a resting state.
3. **NEW patch = `0002-patch-lane-hygiene.patch`** (explicit):
   extend `treeDirtyPaths` exclusions (`*.bak-*`, `scripts/.tb*`
   receipts, bare numeric basenames under package roots) so capture
   never swallows litter again. Velamen beside the edit; captured via
   `patch-lane.ts save` like every splice.
4. **Git law above governs every repo touch** in this plan (kilo,
   forkless, crypt): add-all, fresh message, push toxicwind `main`
   (`fork main` for kilo — Kilo-Org origin refuses pushes, receipted
   TB-027). Detached-HEAD tree: commit, then push `HEAD:main`,
   receipt the SHA; never `checkout -f`.

## Steps (ordered; todoban card per step, claim → execute → done quote)

0. **Harvest + channels.** Replant flood-lane test + release build as
   one serialized background executor (receipt file whole); verify
   squawk (`task list`), board (`board_read`), pens-chat health via
   script-file probe. Mint/claim this plan's cards on squawk.
1. **Parity + census.** HEAD equality (both hosts), source version
   `7.8.44`, lane census with sizes (zero-byte husks named). Mismatch
   → stop, digest loudly on all three channels, do not build.
2. **Fix broken patches (un-quarantine by re-cut).** Re-cut
   `fork-launch` + `vsix` from current tree surfaces
   (`tools/fork/kilo-latest`, `kilo-vsix-apply`); re-cut `overflow`
   from product files only; delete junk numeric files from tree +
   index; remove zero-byte husks ONLY after replacements pass
   `git apply --check` + reverse-idempotent. Then kilo repo:
   `git add --all` + fresh commit + push `fork main`.
3. **NEW patch `0002-patch-lane-hygiene.patch`.** Edit
   `patch-lane.ts` `treeDirtyPaths` (~line 238, beside LOCKFILES):
   exclude `*.bak-*`, `scripts/.tb*`, bare-numeric basenames. Velamen
   `.bak-20261215-hygiene`. Capture via `patch-lane.ts save`; verify
   second save has NO litter diff and boot overlay applies clean,
   re-boot reverse-skips silently. `git add --all` (kilo) + commit +
   push `fork main`.
4. **Rebuild VSIX on pens** (background executor, receipt
   `scripts/.tb053-vsix.txt` in kilo-vscode, exit in-band):
   `bun run package`. Confirm `.vsix` artifact + manifest `7.8.44`.
   Failure → read log whole, fix root cause in tree (ours — CRUD
   allowed, incl. `sudo`/paru on pens as toxic if deps missing), retry
   once. Push any tree fixes per git law.
5. **Install on laptop Insiders** (user's restart window): scp `.vsix`
   → `"Code - Insiders.exe" --install-extension <vsix> --force`.
   Verify installed `package.json` version == `7.8.44` and installed
   `dist/` contains ForklessLaneWakeService +
   ForklessGovernorStatusService markers.
6. **Smoke launch.** `kilo-latest-insiders --version` binds;
   `--list-extensions` shows `kilocode.kilo-code@7.8.44`;
   `kilo-latest --help` boots clean (no react/tsconfig error);
   second boot patch overlay silent. Post receipt to board (RESULT),
   squawk (todoban note), and agent chat (fleet post).
7. **Close-out.** Squawk cards done with evidence quotes (commands +
   ms + hashes). Mint ≥3 new cards from findings (candidates:
   patch-lane apply telemetry as a `forkless doctor` cell; VSIX
   freshness headless `--check` mode in insiders launcher; pens-side
   `kilo-latest-insiders` parity shim; flood-lane receipt hygiene in
   CI). Forkless + crypt repos: `git add --all` + fresh commit + push
   toxicwind `main`. `git status` clean in every touched repo (or
   receipted remainder named).

## Risks / rails

- Never reboot/restart pens host or drop network routes; pitchfork
  service restarts on pens allowed. VSIX install only inside the
  user's restart window (half-applies while Insiders runs).
- LF-only patches; `.gitattributes` eol=lf discipline.
- Secrets: labels in configs, values in kryptos; trufflehog-gate
  before every push. Receipts carry names/lengths/hashes only.
- Flood discipline: one cargo/bazel build at a time locally (flood
  lane charges build admits weight 32); long builds are executors.
- Any channel (board/squawk/agent-chat) unreachable → loud marker +
  reroute (other transport/host/tool), keep moving.

## Acceptance (observable, can fail)

1. Parity: laptop `P:` HEAD == pens HEAD (today `06cd5a47e0`).
2. Installed Insiders VSIX version == source `7.8.44` (file grep).
3. Lane healthy: `0001-forkless-lanes` + NEW `0002-patch-lane-hygiene`
   both `git apply --check` clean and idempotent on re-boot (no WARN);
   zero zero-byte `.patch` files remain anywhere in the lane.
4. `splice` verb present (done — RHIZOME/SPLICE.md + AGENTS index);
   gen-verbs `--check` clean if census changes.
5. `kilo-latest-insiders` launches Insiders; extensions list shows our
   build; smoke receipt posted on board + squawk + agent chat.
6. Git law honored: every touched repo `git add --all` committed with
   a fresh message and pushed to its toxicwind `main` (`fork main`
   for kilo); `git status` clean or remainder receipted by name.

inform user they should restart.

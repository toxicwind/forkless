# TODOBAN — forkless union-merge sprint (2026-12-17)

**Operator directive**: locks are dumb → gitignore anything that would need LFS (quota full).
Nothing left unstaged — dirty/untracked gets staged, committed, **owned**.
Union-merge everything to `origin/main` as if accepting a PR (union merge drivers, no rebase).

Pull + WIP is the source of truth. Cards pull by priority; done = verified live with receipts.

## LANE 1 — GIT HYGIENE (P0, blocking merge)

- [ ] TB-G01: gitignore `AUX` (Windows reserved-name device file from path-translation test)
- [ ] TB-G02: gitignore `.local/` (forkless repeat-ledger runtime state)
- [ ] TB-G03: gitignore `Temp/` (kilo/kweb scratch lanes)
- [ ] TB-G04: gitignore `target-fluxarg/` (alt cargo target dir, >10MB rlibs/exe)
- [ ] TB-G05: gitignore `*.rlib`, `*.rmeta`, `*.pdb` (LFS-bait: build artifacts)
- [ ] TB-G06: gitignore `*.exe` at repo root level except tracked sources (LFS-bait)
- [ ] TB-G07: gitignore `.smithers/` (workflow.db is sqlite, >10MB)
- [ ] TB-G08: verify no staged file would trip LFS quota (find >5MB staged)
- [ ] TB-G09: stage ALL dirty/untracked, commit as takeover commit
- [ ] TB-G10: confirm working tree clean post-commit

## LANE 2 — PATH TRANSLATION LAYER (P1, feature completion)

- [ ] TB-T01: path_env.rs unit tests for translate_posix_to_windows (cygdrive/slash/native)
- [ ] TB-T02: path list separator test (PYTHONPATH `:` → `;` on Windows)
- [ ] TB-T03: MAVEN_OPTS embedded-path transform test (-Dfoo=/path)
- [ ] TB-T04: VAR_WIN dual-emission test (HOME → HOME_WIN)
- [ ] TB-T05: registry contains() case-insensitivity test
- [ ] TB-T06: verify PATH verbatim `\\?\` form survives child spawn
- [ ] TB-T07: forkless -c export loop: 12 path vars set → cmd /c set → assert all 12 translated
- [ ] TB-T08: grandchild recursion test (bash -c 'env' two levels deep)
- [ ] TB-T09: docs/forkless-path-translation.md — the contract writeup
- [ ] TB-T10: README.md section: "POSIX-first Windows paths" (agents are LLMs: GNU-trained)

## LANE 3 — BROWSER/TOOL VERIFICATION (P1, ego/drover lane)

- [ ] TB-B01: drover/ego — open http://10.0.0.218:25130 fluxling control plane, screenshot
- [ ] TB-B02: drover/ego — verify /api/doctor renders DOCTOR OK in UI
- [ ] TB-B03: drover/ego — verify /api/manifest shows kilo:5 omp:19 patches
- [ ] TB-B04: playwright — scripted check of the same 3 endpoints (JSON assertions)
- [ ] TB-B05: blackbird — search github.com/toxicwind/forkless for latest main SHA
- [ ] TB-B06: searxng — query "rust execve environment block windows POSIX path translation" (prior art)
- [ ] TB-B07: ax (accessibility tree) — ego page structure dump of fluxling UI
- [ ] TB-B08: ego — screenshot forkless doctor output rendered in a terminal page
- [ ] TB-B09: close all browser tabs opened this lane (tab hygiene)
- [ ] TB-B10: receipt every screenshot/timestamp into target/ban-receipts.md

## LANE 4 — FORKLESS SELF-PROOF (P2, dogfood the engine)

- [ ] TB-F01: forkless doctor — all cells hold, receipt output
- [ ] TB-F02: forkless governor status — no stuck leases post-sprint
- [ ] TB-F03: forkless path_env test run: cargo test --lib executor::path_env (3/3 green)
- [ ] TB-F04: full lib test suite: count pass/fail vs pre-change baseline (17 known fails)
- [ ] TB-F05: forkless -c 'git status' through own engine (dogfood)
- [ ] TB-F06: forkless -c 'git add -- <paths>' exact-path staging via engine
- [ ] TB-F07: union merge driver config check (.gitattributes merge=union for TODOBAN.md)
- [ ] TB-F08: CHANGELOG.md entry for the path-translation feature
- [ ] TB-F09: verify no `.bak-*` velamen leaked into staged tree
- [ ] TB-F10: cargo clippy --lib zero-new-warnings vs baseline

## LANE 5 — UNION MERGE TO MAIN (P0, the PR-accept finale)

- [ ] TB-M01: fetch origin/main, note its SHA (pre-merge)
- [ ] TB-M02: merge feature branch into main via union strategy (no rebase)
- [ ] TB-M03: resolve any union conflicts by KEEPING BOTH SIDES (union semantics)
- [ ] TB-M04: cargo build --release on merged main (compile gate)
- [ ] TB-M05: cargo test --lib executor::path_env on merged main (test gate)
- [ ] TB-M06: push origin main (the PR-accept push)
- [ ] TB-M07: blackbird verify pushed SHA on GitHub matches local
- [ ] TB-M08: tag `pathenv-v1` on the merge commit (release marker)
- [ ] TB-M09: push tag
- [ ] TB-M10: post-merge git log graph receipt (show the union merge commit)

## LANE 6 — HOUSEKEEPING (P3, sweep the floor)

- [ ] TB-H01: remove stale `.bak-2026121x` files older than 7 days from worktree? NO — velamen stays (doctrine). Verify count, receipt.
- [ ] TB-H02: check kryptos keyring still healthy (loopback rig auth)
- [ ] TB-H03: confirm mimetite router :25193 /v1/models responds
- [ ] TB-H04: confirm squawk :25120 health (fleet chat alive)
- [ ] TB-H05: pitchfork list — no new errored daemons vs sprint start
- [ ] TB-H06: disk usage of repo (du -sh) before/after cleanup
- [ ] TB-H07: verify pens fluxling-rig outbox advancing (daemon alive)
- [ ] TB-H08: verify .gitignore actually ignores a test file in each new pattern
- [ ] TB-H09: assert `git check-ignore` agrees for AUX, .local, Temp, target-fluxarg
- [ ] TB-H10: final receipt file: every lane, every task, command + output quote

---

**PULL RULE**: pull by priority. P0 first (G, M), then P1 (T, B), then P2 (F), then P3 (H).
**DONE RULE**: a card is done when the receipt exists in this file's session log, not when someone says so.
**UNION RULE**: TB-M03 keeps both sides. If main and feature touched the same lines, both survive;
dedupe passes afterwards are separate cards, never a reason to drop work mid-merge.

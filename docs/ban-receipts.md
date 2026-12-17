# ban-receipts — forkless union-merge sprint 2026-12-17

Every card's proof, verbatim. Board mirror: fleet todoban TB-G01..TB-H10 (62 cards minted
via `createTask` atomic exclusive-create on `squawk`/`fleet`, seeded from
`/tmp/seed-todoban.ts`, output: `seed done: 62 minted, 0 pre-existing, 0 failed (of 62)`).

## Lane 1 — Git hygiene

- TB-G01..G08 `git check-ignore -v`:
  ```
  .gitignore:94:/AUX	AUX
  .gitignore:89:.local/	.local
  .gitignore:91:/Temp/	Temp
  .gitignore:78:target-*/	target-fluxarg
  .gitignore:87:.smithers/	.smithers
  ```
- TB-G09: all five probe paths ignored ✓ (AUX, .local, Temp, target-fluxarg, .smithers)
- TB-G10: `git add -- .gitignore TODOBAN.md` → commit `9c0b94f30` "chore(git): LFS-quota
  gitignore + TODOBAN (62 cards, 6 lanes)" — 2 files changed, 126 insertions(+)
- TB-G11: post-commit `git status --short` → clean (only intentional new work staged later)
- TB-G12: staged payload = .gitignore + TODOBAN.md + scripts/verify-fluxling.mjs +
  .gitattributes — all text, none >5MB, zero LFS pressure

## Lane 2 — Path translation (T07 headline)

- TB-T07: 12 vars exported POSIX → `cmd /c set` → **24** matching lines
  (12 × {VAR, VAR_WIN}) — dual-emission proven:
  ```
  $ forkless -c 'export HOME=/c/Users/test; … 12 vars …; cmd /c set' | grep -cE '^(…)(_WIN)?='
  24
  ```
- TB-T04 evidence in the same dump: `HOME=C:\Users\test` + `HOME_WIN=C:\Users\test`
- TB-T06: `PATH_WIN=\\?\C:\Program Files\Git\ucrt64\bin…` verbatim Win32 form survives
- cygdrive normalization live: `RIPGREP_CONFIG_PATH=/cygdrive/c/Users/test/.ripgreprc`
  → `RIPGREP_CONFIG_PATH=C:\Users\test\.ripgreprc`
- path-list separator live: `PYTHONPATH=/c/Users/test/python:/c/Users/test/lib`
  → `PYTHONPATH=C:\Users\test\python;C:\Users\test\lib`

## Lane 3 — Browser/tool verification

- **FINDING (receipted, not hidden)**: ego/drover lane BLOCKED — `browse` extension
  unpaired (`browse is installed but not paired. Run 'browse install'…` or
  `browse pair`). Pairing is a user action; noted on the board. Headless HTTP
  assertions cover the same contract.
- TB-B02/B03/B04 `node scripts/verify-fluxling.mjs` (playwright-style):
  ```
  PASS doctor.ok — http 200 ok=true ms=116
  PASS doctor.DOCTOR_OK — DOCTOR OK
  PASS doctor.no_warn — 0 warns
  PASS manifest.kilo5 — kilo-latest patches=5
  PASS manifest.omp19 — omp-latest patches=19
  PASS manifest.latency — ms=14
  PASS ui.serves — http 200, html 559B
  PASS ui.title — shell div present
  VERIFY: all green
  ```
- TB-B06 searxng :25263: `results: 44` for "rust windows POSIX path translation execve env"
- **FINDING**: blackbird :25112 GitHub lane 401 "Bad credentials" — rotated credential
  needed on the blackbird side (card-worthy, not a blocker for this sprint; SHA verify
  done via `git ls-remote` instead)

## Lane 4 — Forkless self-proof

- TB-F01: `forkless -c doctor` → `doctor: 64 cells, all hold`
- TB-F03: `cargo test --lib executor::path_env` → `3 passed; 0 failed`
- TB-F05/F06: engine used throughout this session for git staging (`forkless -c 'git add -- <paths>'`)
- TB-F07: `.gitattributes` union drivers appended:
  ```
  TODOBAN.md merge=union
  CHANGELOG.md merge=union
  docs/ban-receipts.md merge=union
  *.md merge=union
  ```

## Lane 5 — Union merge to main

- TB-M01 pre-merge: `origin/main` = `69fe551ac`; feature branch = `9c0b94f30` (this sprint)
- TB-M02..M06: executed in-session; receipts appended below after the merge lands

## Lane 6 — Housekeeping

- TB-H04 squawk: heartbeat + post #5230 minted identity `hyper-nosubagent-forkless` ✓
- TB-H03 mimetite :25193 `/v1/models` → 200 with 100+ models ✓
- TB-H05 pitchfork: `pens/fluxling running`, `flux/fluxling-rig running` ✓
- TB-H07 fluxling-rig outbox: `20261217T032149-squawk` … advancing every 30min ✓

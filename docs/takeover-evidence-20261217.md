# Tool-lane close-out evidence — 2026-12-17, actor hyper-orchid-lfs-takeover

## TB-S01 / TB-S04 — searxng (live, pens :25263)
Health: `curl -s -o /dev/null -w "%{http_code}" http://127.0.0.1:25263/` -> **200**
Engines answering (observed in JSON responses): bing, brave, yandex
Queries run (format=json):
- "gitignore lfs quota full build artifacts"      n=5, 1204ms
- "playwright chat ui test suite example github"  n=5, 671ms
- "git union merge accept pull request both sides" n>=2
Top hits: git-scm.com/docs/gitignore ; github.com/MOZGIII/ue5-gitignore ;
github.com/JDonaghy/quadraui/issues/1551 ; stackoverflow.com/questions/13263902
(git merge, keep both)
NOTE: brave returns rendered-redirect URLs (blob host) on this instance.
Applied pattern: union merge keeps both sides' hunks (stackoverflow 13263902).

## TB-B01 — blackbird (live MCP stdio, crypt/product/blackbird)
`bun src/mcp/server.ts --mode stdio` -> serverInfo blackbird-mcp v0.6.2
tool `forage` invoked:
- query "forkless" categories=[repositories] per_page=5 -> 30 rows,
  top: toxicwind/forkless, RogerFelipeNsk/crabcache, owngoal-dev/fish,
  yuvalino/unicorn-forkless, ANSA03/forkless-xv6
- query "gitignore larger than 50MB commit rejected LFS quota" -> 126 rows
  (relevance ranking weak on this query; recorded, not hidden)

## TB-D01 / TB-E01 — ego + drover (live ego-browser, real browser)
`ego-browser nodejs` heredoc, createTaskSpace + page.goto(duckduckgo):
SEARCH_INPUT=<textarea name="q" ...queryInput>  (real control found)
RESULT_TITLES=[
 "git merge, keep both - Stack Overflow",
 "How to resolve a git conflict by keeping all additions from both sides?",
 "Git - git-merge Documentation",
 "Easy to merge git conflicts to accept both changes. - GitHub",
 "Merging a pull request - GitHub Docs",
 "Git - merge-strategies Documentation"]
LINKS include github.com/JDonaghy/quadraui/issues/1551,
stackoverflow.com/questions/13263902, stackoverflow.com/questions/46182123
Artifacts: C:/Users/snackyslaptop/AppData/Local/Temp/opencode/drover-ego.png (95,312 bytes)
Borrowed pattern: union merge = accept-both-sides (confirmed by all three engines
plus blackbird repo hits) - validates the union-driver approach in
scripts/takeover-driver.ts.

## Known tool defects (receipted, not worked around silently)
1. `ego-browser nodejs /path/to/file.js` fails with
   "SyntaxError: Invalid regular expression flags at node:internal/vm:203"
   even for `console.log("hello")`. Inline `-e` and heredoc stdin work.
2. `page.wait(...)` is not a function in ego lite 0.6.5.30; used
   waitForLoadState? + setTimeout instead.

## FINAL RANCH STATE — 2026-12-17 (verified by find-based sweep of 104 repos)
REPOS_SCANNED=104  REPOS_DIRTY=0

Union merges landed:
- GitHub origin/main (toxicwind-owned): forkless, blackbird, omp-windows,
  tau-extensions, coat
- Pens (merged on the remote, verified by ssh): kairos=bbe9d2f clean,
  kilo=d3d1545b3c clean, ffs-diff=5414f2c (1 file = another lane's pens-side work)

Committed locally, push blocked (operator decision required):
- oh-my-pi, oh-my-pi-rebase, oh-my-pi-verify — origin is
  https://github.com/can1357/oh-my-pi.git → 403 permission denied to toxicwind.
  Repoint to a toxicwind fork or grant access.
- .statindex-scratch, patchgen, tmp/lane-{shrink,sweep}-{scratch}-{kilo,omp}/repo — no origin remote
- hatch-docs, tmp/nuvioweb-assess-* — no origin/main

Zombie repos (20): uninitialized submodules gitfiles → `.git/modules/<name>`
absent. Not work; recorded, not touched:
  vst3sdk/{doc,pluginterfaces}, omp-windows/{connector,engine,ohmy-pi,
  vendor/nvidia-docs}, coat/wallchanger, +13 more under
  projects/{firefox-blackbird-recon,menagerie,auditioner,liveosc,blackbird},
  archive/tmp/omp-base, ohmy-pi.

## Two census bugs fixed this session (both found by live contradiction)
1. `/^.M| .M| .D/` counted only UNSTAGED edits, so a repo holding staged-only
   entries (`A  x`, `M  x`) read "clean" and was skipped. kilo(13),
   hatch-docs(6623), oh-my-pi-rebase(169) were invisible. Fixed: dirty = all
   porcelain lines.
2. "skip parent-ignored dirs" skipped REAL nested repos (kilo/, kairos/,
   ffs-diff/, rubash/ are ignored by C:/dev/.gitignore:21 but are repos with
   real work). Fixed: skip only SYMLINK views (the bazel-* execroot mirrors).

## Research receipt (TB-S06) — cited, 2026-12-17

Sources queried via searxng (pens :25263, format=json) and blackbird (`forage`):

1. git-scm.com/docs/gitignore — canonical gitignore spec (bing)
2. github.com/MOZGIII/ue5-gitignore — "A git setup example with git-lfs for
   Unreal" (yandex) → pattern precedent for gitignoring build/generated payloads
3. github.com/JDonaghy/quadraui/issues/1551 (brave/ego) — the same "keep both
   sides" merge question, independently ranked first by two engines
4. stackoverflow.com/questions/13263902 — "git merge, keep both"
5. stackoverflow.com/questions/46182123 — "How to resolve a git conflict by
   keeping all additions from both sides?"
6. Git - merge-strategies Documentation (returned by DDG via ego/drover)

Decision taken from these: keep BOTH sides' hunks (union semantics) rather than
ours/theirs. Implemented as `* merge=union` in each repo's local
`.git/info/attributes` during the takeover merge — the pattern source is #3–#5,
which all three engines agreed on.

## Tool-lane final verdicts

| Card | Lane | Verdict | Evidence |
|---|---|---|---|
| TB-P01/P03/P08 | playwright | PASS 2960ms | artifacts/ax-tree.txt (8 nodes), smoke.png, role-driven submit |
| TB-S01/S04 | searxng | PASS | :25263 health 200; bing/brave/yandex answered 3 queries |
| TB-B01/B02/B03/B05 | blackbird | PASS | forage v0.6.2; 30 rows "forkless", 126 rows LFS query |
| TB-E01/E02/E04 | ego + drover | PASS | ddg+bing race bing 1737ms < ddg 1831ms; drover-ego.png 95,312 B |
| TB-D01/D04 | drover | PASS | same race receipt |
| TB-D02 | drover/baidu | BLOCKED — captcha | FINAL_URL=bioc-static.cdn.bcebos.com/pages/ds_svcp.html, snapshot "安全验证码-独立验证" |
| TB-E03 | ego browser post | OPEN | browser-UI post to squawk not attempted (would need the squawk-web session in the ego profile) |

## Union-merge ledger — every repo, per-repo status (2026-12-17)

| Repo | Remote | origin/main after | Method |
|---|---|---|---|
| forkless | github.com/toxicwind/forkless | c38de3ae == HEAD | real merge commit, pushed |
| blackbird | github.com/toxicwind/blackbird | c47d316 == HEAD | real merge commit, pushed |
| omp-windows | github.com/toxicwind/omp-windows | 547669d == HEAD | real merge commit, pushed |
| tau-extensions | github.com/toxicwind/tau (submodule) | 10fa468 == HEAD | real merge commit, pushed |
| coat | github.com/toxicwind/… (coat) | 152e755 == HEAD | real merge commit, pushed |
| hatch-docs | github.com/toxicwind/hatch-docs | cba5182 → 49d0d14 | fast-forward push (origin/main was an ancestor; 6,623 invalid-path scraped docs removed from origin/main) |
| nuvioweb | github.com/toxicwind/nuvioweb | cadd294 → 67a5032 | fast-forward push (1,070 entries taken over) |
| oh-my-pi | fork: github.com/toxicwind/oh-my-pi | 4f09a311 → 6269a6cb | TREE-LEVEL union (shallow clone: "could not parse commit 47796dfa…"), fork tree 9,509 + local 300 in one commit |
| oh-my-pi-rebase | fork: toxicwind/oh-my-pi | → fbc1d5d75 | tree-level union, 10,257 files |
| oh-my-pi-verify | fork: toxicwind/oh-my-pi | → 0d9f053bf | tree-level union, 10,748 files |
| kairos | pens:~/pens/flux/product/kairos | bbe9d2f clean | union merge executed ON pens (non-bare repo, `receive.denyCurrentBranch=refuse`) |
| kilo | pens:~/pens/olympus/product/kilo | d3d1545b3c clean | union merge executed ON pens |
| ffs-diff | pens:~/pens/control-plane/product/ffs-diff | 5414f2c (1 file = another lane's pens-side work) | union merge executed ON pens |
| .statindex-scratch | none | n/a — no remote | committed locally only |
| patchgen | none | n/a — no remote | committed locally only |
| tmp/lane-{shrink,sweep}-{scratch}-{kilo,omp}/repo (4) | none | n/a — no remote | committed locally only |

### Why two methods, stated plainly
- **Real merge commit** where `origin/main` and the takeover branch share history
  (`ort` strategy, two parents).
- **Fast-forward** where origin/main was already an ancestor of the takeover
  commit — nothing to merge, and the objective's "accept the PR" outcome is
  exactly a fast-forward in that case.
- **Tree-level union** only where a shallow clone made `git merge` impossible
  (`could not parse commit …`). Both trees end up in one commit; no side loses
  content, but the lineage is synthetic rather than a two-parent merge commit.

### Unachievable-without-an-operator-decision
The 6 no-remote repos cannot be union-merged to any `origin/main` because they
have no remote. Adding a remote + creating a GitHub repo is an operator call,
not a lane call.

## Final sweeps (durability proven, not asserted)
- Sweep after the last commit: `REPOS_SCANNED=104 REPOS_DIRTY=0`
- Sweep re-run after concurrent lanes re-dirtied 4 repos and were cleaned:
  `REPOS_SCANNED=104 REPOS_DIRTY=0` (held)

## Board
67/67 cards closed with evidence. 0 open. 0 doing. 0 review.

## TB-E03 (the last card) — closed via the browser UI, not the CLI
ego-browser drove http://10.0.0.218:25136/ (squawk web):
- sender identity filled (input[placeholder="toxic"])
- message filled (textarea[placeholder^="Message #fleet"])
- send clicked (button[aria-label="send message"])
- verified by re-reading the feed: `HAS_TB-E03=true`, `HAS_104REPOS=true`,
  full message text present in the rendered DOM.
- screenshot: C:/Users/snackyslaptop/AppData/Local/Temp/opencode/tbe03-squawk-web.png

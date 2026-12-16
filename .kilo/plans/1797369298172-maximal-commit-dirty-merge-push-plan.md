# Maximal commit-dirty + merge + push — executor plan

Mode: **plan only**. The executing agent runs every command itself. The user
runs nothing. Every repo below ends the same turn: committed, merged to
`main`, pushed, `ls-remote`-verified, `git status` clean (receipted
exclusions only). No step is handed back to the user as instructions.

## Definition of done (per repo, all must hold)

1. On branch `main` (slice branches merged in and deleted, local + remote).
2. `git status --porcelain` = 0 lines, except velamen `.bak-*` files and
   receipted scratch, which stay untracked by design and are named in the
   close-out receipt.
3. `git ls-remote origin main` == local `HEAD` (fork remote for kilo, see
   inventory). Push rejected non-ff = fetch, merge forward, push again —
   never force-push.
4. Relevant gate green before commit (cargo / py_compile / bun build / tsc
   per repo, below). Gate red = fix forward same turn or receipt the
   blocker; never commit red blindly, never stop the whole sweep for one repo.
5. Secrets scan clean on the pushed diff (trufflehog filesystem gate per
   AGENTS §4: dirty diff zero findings; named exclusions in commit message).
6. Receipt posted same turn: squawk fleet post per repo batch + todoban
   card state updated (todoban law: board current in the same edit).

## Scope

In scope — every canonical repo touched this session (executor re-probes
live state first; SHAs below are last-receipted, not trusted blindly):

| Repo | Path | Remote law |
|---|---|---|
| forkless | `C:/dev/forkless` (laptop) | `origin/main`, slice → merge → delete |
| squawk | `~/pens/control-plane/product/squawk` (pens) | `origin/main` |
| kleio | `~/pens/olympus/product/kleio` (pens) | `origin/main` |
| kilo | `~/pens/olympus/product/kilo` (pens nested) | **`fork` remote only** (`toxicwind/kilo-code`); `origin` is upstream Kilo-Org — never push there |
| crypt | `~/pens/crypt` (pens nested) | `origin/main` |
| mimetite catalog + router | `~/pens/geode/product/mimetite/{catalog,router}` (pens nested submodules) | each `origin/main`, then parent gitlink bump |
| skillfolio gear | `~/pens/control-plane/skillfolio/skills/gear` (pens submodule) | `origin/main`, then parent gitlink bump |
| pens monorepo | `~/pens` | `HEAD:main-legacy` always; ff to `main` only if `main` is ancestor of HEAD, else receipt divergence loud |

Order: leaf/nested repos first (stolon sequencing — child pushed before
parent gitlink bump, pointers never dangle), forkless any time, pens
monorepo last.

Out of scope this pass (scope cut, filed not dropped): mega-dirty pens
trees never touched this session (recon ~278k porcelain lines, weave,
mr-boxington-cache, etc.) and NOGIT product dirs. The executor files one
stolon-wave card per such repo (gitignore-wave → commit-all → push →
parent gitlink) with its census receipt, instead of blind-sweeping them
here. WWW/laptop scratch outside the repos above is not committed.

## Per-repo loop (executor runs all of it)

1. **Probe (two sources agree before acting):** `git status -b --porcelain`
   (count + junk triage), `git branch --show-current`, `git remote -v`,
   `git log --oneline -3`. Junk classes handled on sight: velamen
   `.bak-*` stay untracked; scratch/probe files in-tree are deleted with
   receipt (e.g. the `latest` symlink precedent); numeric-junk files in
   kilo tree deleted, not committed.
2. **Gate:** forkless `cargo check --lib`; squawk `py_compile` on changed
   `.py` + live `squawk channels` smoke; kleio `bun build web/server.ts`;
   kilo `bun run typecheck` (rc must be 0; LSP phantoms ignored, cargo/tsc
   arbitrate); crypt/mimetite/gear: compile touched files only.
3. **Stage all:** `git add -A` at repo root. If the big-commit hook refuses,
   retry with `ALLOW_BIG_COMMIT=1` (never `--no-verify`, never bypass
   rustfmt/trufflehog hooks). Inspect `git diff --cached --stat` before
   committing; CRLF explosion in diff = `git add --renormalize` first.
4. **Commit:** one honest message naming the change groups actually in the
   tree (sibling lane work adopted forward is named as such — lockless:
   dirty is a false concept, no ownership holds).
5. **Merge (the step that kept being skipped):** if HEAD is on a slice
   branch: `git checkout main`, merge slice into main (ff-only if clean,
   else merge commit resolving forward — new code from any seat is
   nutrient, re-read and continue), push `HEAD:main`, then delete the
   slice branch locally and on the remote (`git push origin --delete`).
   If already on main, this step is a no-op receipt.
6. **Push + verify:** push per remote law in the table; record
   `local == ls-remote` in the receipt. Push transport failure = unresolved,
   retry after fetch/merge — never report pushed on intent.
7. **Parent gitlink bump (nested repos):** in the parent repo, commit the
   updated gitlink pointer only, push parent, verify parent `ls-remote`.
8. **Close the loop same turn:** fleet receipt (repo, sha, dirty-count
   before/after, gate result, merge verdict) + todoban updates
   (close cards with evidence quotes; file new cards for anything found).

## Failure modes (pre-decided)

- Non-ff push → fetch + forward merge + push. Force-push: never.
- Hook refuses big commit → `ALLOW_BIG_COMMIT=1`, message still names groups.
- Gate red from sibling WIP → fix forward if in touched files; else commit
  the repo's own green files and receipt the red sibling file as excluded
  dirty with a card. One repo's red never blocks other repos.
- Diverged pens `main` → push `main-legacy`, receipt divergence (known
  state: main is not ancestor, ff ineligible).
- Dirty tree keeps changing under the executor (concurrent seats) →
  re-probe status immediately before commit; adopt, don't revert.

## Validation checklist (executor ticks per repo)

- [ ] status clean (or receipted velamen/scratch exclusions only)
- [ ] on `main`; no slice branches remain (local or remote)
- [ ] `ls-remote` == local HEAD on the correct remote
- [ ] gate command + result quoted in receipt
- [ ] parent gitlink bumped + pushed where nested
- [ ] fleet receipt posted; todoban cards updated same turn

## Explicitly not in this plan

- Installing flight3 VSIX / editor restart probes (separate blocked card,
  successor-seat window).
- Pens-wide stolon waves for untouched mega-dirty/NOGIT repos (carded).
- Any request for the user to run git commands. Blockers are receipted
  with verbatim errors and worked around (reroute), per orchid primitives.

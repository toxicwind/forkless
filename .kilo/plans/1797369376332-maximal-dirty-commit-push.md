# Maximal dirty commit + push sweep

## Objective

Commit and push every legitimate dirty change in the repositories touched during this session, without asking the operator/Architect to run any step. Current bytes win; concurrent sibling work is adopted forward, never stashed, reset, rebased away, or left for the user.

Explicitly out of scope: creating the missing `BEE/` pack contents, AM/VSIX runtime work, build-race tuning, and unrelated dirty repos with no files touched by this session. Those are inventoried and receipted, not silently swept into this pass.

## Verified starting state

- `C:/dev/forkless`: clean, `main == origin/main == 4046c947991895b5845e61097058c11606084828`. Recent landed commits already include the repeat-MCP substrate (`1c81cfbf`) and doctor promote cell (`4046c947`). Re-census before acting; only sweep new dirt that appears.
- Nested/product work from this session is on pens: squawk product repo under `~/pens/control-plane/product/squawk`, plus pens monorepo paths for `crypt/product/*` pack scaffolds/docs and squawk monorepo mirrors. Kilo VSIX install artifacts and local kilo config/key files are machine state, not source commits.
- Secrets are never swept: do not stage `~/.config/kilo/keys/context7.key`, any `*.key`, tokens, dumps, `target/` build outputs, or transcript/tool-output scratch unless they already live in a tracked evidence path intended for commit.

## Execution rules (ORCHID primitives)

1. Lockless current-bytes rule: read the owning file/status at sweep time and commit those bytes. If another agent edits mid-sweep, re-census and take another wave; do not hold files, do not freshness-guard, do not ask the operator to coordinate.
2. First valid wins, forward only: if a gate fails, fix forward in the same pass; never `reset`, `checkout`, `stash`, force-push, or roll back another seat's work.
3. Commit nodes are integration: each repo gets its own honest commit message naming the groups swept. Push is part of done; verify with `git ls-remote` equality to local `HEAD`.
4. Evidence travels with the commit: include `/messages` newest-first proof (curl output), squawk compile/restart receipt, repeat-MCP test/promote receipt, and verbs census result in commit messages or the follow-up fleet receipt.

## Ordered work

1. **Census every touched repo (receipt first).** For forkless, squawk product, and pens monorepo, record branch, `HEAD`, remotes, `git status --short`, changed-file list, and untracked files. For pens, use script files + scp receipts, not inline quoted one-liners. Write the census to a pens evidence path before staging.
2. **Forkless (`C:/dev/forkless`).** If clean at `4046c947` and `origin/main` matches, receipt no-op. If new dirt exists, run the cheap gates first (`cargo test --lib repeat_mcp`, `cargo check` only if the diff touches compile surface beyond already-landed commits), stage all legitimate source/docs/scripts, commit with a sweep message listing groups, push `origin main`, then `git ls-remote origin refs/heads/main` must equal `HEAD`. Leave `target/` logs/dumps out.
3. **Squawk product (`~/pens/control-plane/product/squawk`).** Sweep current dirty bytes for the landed work in this session: newest-first `/messages` API (`squawk-ui.ts`, `sort=ts`, `order=desc`), dm/keyring/except repairs, seat-v2 identity modules, and any sibling waves already present. Before commit, run compile/import smoke plus live curl proof: `GET /messages?channel=fleet&limit=5` returns descending server `ts` with the newest fleet row first. Restart `fleet-ui` via pitchfork only if the running process predates the committed `squawk-ui.ts` bytes. Commit exact product paths, push the current branch, verify `ls-remote` equality.
4. **Pens monorepo (`~/pens`).** After the nested squawk product commit succeeds, sweep monorepo-visible paths touched this session: `crypt/product/bee`, `crypt/product/orchid`, `crypt/product/hyper`, hyperorchid verb/pack docs, and squawk mirror paths that are tracked at monorepo level. Because several trees are ignore-all/velamen, use `git update-index --add -- <path>` for intended ignored files that must be tracked; do not use blanket `git add -A` at monorepo root. Run `bun ~/pens/crypt/product/hyperorchid/hyperorchid/gen-verbs.ts --check` before commit. Commit with `ALLOW_BIG_COMMIT=1` and explicit pathspecs. Push `HEAD:main-legacy`; verify `git ls-remote origin refs/heads/main-legacy` equals `HEAD`. Do not force fast-forward `main` unless ancestry is proven in the same run; receipt the ancestry result either way.
5. **Repeat until clean or explicitly blocked.** Re-run status per repo. Any remainder must be named with file, reason (secret/generated/active-unrelated/blocker), and owning next step. A dirty file with no named reason is a failed sweep, not a footnote.
6. **Push-failure handling.** If push is rejected for divergence, fetch, inspect the incoming commits, integrate forward by merge (no force), rerun the affected gate, and push again. If a remote refuses non-fast-forward because of an unrelated sibling landing, take the next wave in the same pass.
7. **Final receipts.** Post one fleet rollup plus targeted DMs to the sibling seats listing, per repo: starting `HEAD`, new commit SHA, pushed branch, `ls-remote` SHA, status remainder, and gates run. Also update the todo board in the same turn; no card is closed without the command/result quoted.

## Validation gates

- Forkless: `git status` clean-or-named; `git ls-remote origin refs/heads/main` equals `HEAD`; repeat-MCP tests/promote receipt attached if any new forkless dirt is swept.
- Squawk: `GET /messages?channel=fleet&limit=5` shows `order:"desc"`, `sort:"ts"`, newest server `ts` first; `fleet-ui` health OK after any restart.
- Pens monorepo: `gen-verbs.ts --check` OK; `git ls-remote origin refs/heads/main-legacy` equals `HEAD`; three pack `PACK.md` files present.
- No secret files staged: diff scan finds no `ctx7sk-`, `*.key` contents, bearer tokens, or dump binaries in staged changes.

## Risks and non-goals

- A sibling may land commits during the sweep; the wave loop absorbs them. The sweep is done only when the final census is clean-or-named after the last push.
- Mega-dirty unrelated pens repos are not force-swept in this pass; they are listed as named remainders for stolon waves.
- The Context7 key stays only in the local kilo keys file referenced by config; it is never committed, quoted in receipts, or copied to pens.

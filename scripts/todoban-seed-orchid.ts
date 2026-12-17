// todoban-seed-orchid.ts — mint the 60+ card orchid LFS-takeover todoban.
//
// Uses todoban.verbs.ts `createTask` (atomic exclusive-create, mint-race safe)
// for every card — no hand-edited board JSON, no locks. Every mutation lands a
// real task file plus a receipt line in _events.jsonl (ORCHID.md rule 2: digest
// loudly; rule 6: receipt everything).
//
// Idempotent: reruns skip ids that already exist (createTask throws
// TODOBAN_EXISTS on the explicit-id path; caught, counted, not fatal).
//
// Usage:
//   bun scripts/todoban-seed-orchid.ts [--root <board-root>] [--channel fleet]
//                                      [--by <actor>] [--dry-run]
//
// Board root default: $AGENT_CHAT_ROOT, then ~/agent-chat, then
// ~/.squawk-bus/squawk-root (matches todoban.cli.ts resolveRoot).

import { createTask, _tasksDir, TodobanError } from "./todoban/todoban.verbs.ts";

// ── argv ───────────────────────────────────────────────────────────────────────
const args = process.argv.slice(2);
function argOf(flag: string, def: string): string {
  const i = args.indexOf(flag);
  return i >= 0 && args[i + 1] ? args[i + 1] : def;
}
const CHANNEL = argOf("--channel", "fleet");
const CREATED_BY = argOf("--by", "hyper-orchid-lfs-takeover");
const DRY_RUN = args.includes("--dry-run");

function defaultRoot(): string {
  const env = process.env.AGENT_CHAT_ROOT;
  if (env) return env;
  const home = process.env.HOME || process.env.USERPROFILE || "C:/Users/snackyslaptop";
  const { join } = require("node:path") as typeof import("node:path");
  return join(home, "agent-chat");
}
const ROOT = argOf("--root", defaultRoot());

// ── card model ────────────────────────────────────────────────────────────────
type Lane = "A" | "T" | "P" | "X" | "E" | "D" | "B" | "S" | "F" | "V";
type Urgency = "low" | "normal" | "high" | "urgent";

type Card = {
  id: string;
  lane: Lane;
  title: string;
  body: string;
  urgency: Urgency;
  priority: "P0" | "P1" | "P2" | "P3";
  tags: string[];
  depends_on?: string[];
  acceptance?: string[];
  files_hint?: string[];
};

const cards: Card[] = [];
function card(c: Card) {
  cards.push(c);
}

// ═══════════════════════════════════════════════════════════════════════════════
// LANE A — LFS IS FULL: gitignore every LFS-required path (P0, blocking)
// ═══════════════════════════════════════════════════════════════════════════════
card({
  id: "TB-A01",
  lane: "A",
  title: "gitignore AUX (Windows reserved-name device file)",
  body: "3-byte AUX stub from the path-translation probe cannot exist on a POSIX checkout. Add /AUX to .gitignore before any commit can land.",
  urgency: "urgent",
  priority: "P0",
  tags: ["git", "lfs-bait", "windows", "p0"],
  files_hint: [".gitignore"],
  acceptance: ["git check-ignore AUX is silent (ignored)", "AUX absent from git ls-files"],
});
card({
  id: "TB-A02",
  lane: "A",
  title: "gitignore .local/ (forkless repeat-ledger runtime)",
  body: "Runtime ledger written by the forkless governor. Generated data, never source. Ignore it.",
  urgency: "urgent",
  priority: "P0",
  tags: ["git", "lfs-bait", "p0"],
  files_hint: [".gitignore", ".local/"],
  acceptance: ["git check-ignore .local/x is silent", "no .local/ path in git ls-files"],
});
card({
  id: "TB-A03",
  lane: "A",
  title: "gitignore Temp/ (kilo/kweb scratch lanes)",
  body: "Scratch spill dir from kilo/kweb lanes; generated output, not source.",
  urgency: "urgent",
  priority: "P0",
  tags: ["git", "lfs-bait", "p0"],
  files_hint: [".gitignore", "Temp/"],
  acceptance: ["git check-ignore Temp/x is silent"],
});
card({
  id: "TB-A04",
  lane: "A",
  title: "gitignore target-fluxarg/ (alt cargo target, >10MB rlibs)",
  body: "Alternate cargo target dir full of multi-MB rlibs — straight LFS bait.",
  urgency: "urgent",
  priority: "P0",
  tags: ["git", "lfs-bait", "cargo", "p0"],
  files_hint: [".gitignore", "target-fluxarg/"],
  acceptance: ["git check-ignore target-fluxarg/forkless.rlib is silent"],
});
card({
  id: "TB-A05",
  lane: "A",
  title: "gitignore build artifacts that trip LFS (*.rlib *.rmeta *.pdb *.exe)",
  body: "Binary build outputs — LFS quota killer. Patterns: *.rlib, *.rmeta, *.pdb, *.dll, *.exe (keep tracked release binaries out of LFS; binaries stay raw git only if tiny).",
  urgency: "urgent",
  priority: "P0",
  tags: ["git", "lfs-bait", "p0"],
  files_hint: [".gitignore"],
  acceptance: ["git check-ignore target/release/forkless.exe is silent", "git check-ignore x.pdb is silent"],
});
card({
  id: "TB-A06",
  lane: "A",
  title: "gitignore .smithers/ (workflow.db sqlite >10MB)",
  body: "SQLite workflow db exceeds the LFS object budget. Ignore the whole dir; the schema is source, the db is runtime.",
  urgency: "urgent",
  priority: "P0",
  tags: ["git", "lfs-bait", "sqlite", "p0"],
  files_hint: [".gitignore", ".smithers/"],
  acceptance: ["git check-ignore .smithers/workflow.db is silent"],
});
card({
  id: "TB-A07",
  lane: "A",
  title: "gitignore proof-v2-* simulation legs (>10MB text)",
  body: "proof-v2-leg-pure.txt / proof-v2-leg-nopure.txt are 15MB evidence legs. Keep as local velamen, not git objects.",
  urgency: "high",
  priority: "P0",
  tags: ["git", "lfs-bait", "p0"],
  files_hint: [".gitignore", "proof-v2-*.txt"],
  acceptance: ["git check-ignore proof-v2-leg-pure.txt is silent"],
});
card({
  id: "TB-A08",
  lane: "A",
  title: "gitignore AUX-class reserved device names (CON PRN NUL COM1-9 LPT1-9)",
  body: "Windows reserved device names break POSIX checkouts. Block CON PRN NUL COM1..COM9 LPT1..LPT9 and AUX.",
  urgency: "high",
  priority: "P1",
  tags: ["git", "windows", "lfs-bait"],
  files_hint: [".gitignore"],
  acceptance: ["git check-ignore NUL", "git check-ignore COM1"],
});
card({
  id: "TB-A09",
  lane: "A",
  title: "verify git check-ignore agrees for every new pattern",
  body: "Each pattern gets a live check-ignore probe; the receipt is the command output, not a claim.",
  urgency: "high",
  priority: "P1",
  tags: ["git", "verify", "evidence"],
  acceptance: ["every new pattern has a silent check-ignore exit 0", "evidence pasted into close-out"],
});
card({
  id: "TB-A10",
  lane: "A",
  title: "verify no staged file exceeds the LFS object budget",
  body: "Enumerate staged files, size each one, prove none needs LFS. Locks are dumb; so is a 10MB pointer.",
  urgency: "high",
  priority: "P1",
  tags: ["git", "lfs-bait", "verify"],
  depends_on: ["TB-A09"],
  acceptance: ["git diff --cached --name-only | all files <5MB", "ledger line per file size"],
});

// ═══════════════════════════════════════════════════════════════════════════════
// LANE T — TAKEOVER: stage everything dirty, commit as own, union merge (P0)
// ═══════════════════════════════════════════════════════════════════════════════
card({
  id: "TB-T01",
  lane: "T",
  title: "census every dirty and untracked path across all ranch repos",
  body: "git status --short in each repo; capture counts per repo. Nothing gets left behind, including files that are 'not mine'.",
  urgency: "urgent",
  priority: "P0",
  tags: ["git", "takeover", "census", "p0"],
  acceptance: ["per-repo counts recorded", "zero repos skipped"],
});
card({
  id: "TB-T02",
  lane: "T",
  title: "stage ALL dirty and untracked work as the takeover commit",
  body: "git add -A in every repo. Takeover means the work becomes ours: authorship and responsibility.",
  urgency: "urgent",
  priority: "P0",
  tags: ["git", "takeover", "p0"],
  depends_on: ["TB-A10"],
  acceptance: ["git status --short shows only staged entries", "no `??` left unstaged"],
});
card({
  id: "TB-T03",
  lane: "T",
  title: "commit takeover with honest conventional-commit message",
  body: "One takeover commit per repo naming the LFS gitignore + the staged takeover work.",
  urgency: "urgent",
  priority: "P0",
  tags: ["git", "takeover", "commit", "p0"],
  acceptance: ["commit sha recorded per repo", "git status clean after commit"],
});
card({
  id: "TB-T04",
  lane: "T",
  title: "union merge each fork branch into origin/main as if accepting a PR",
  body: "For each repo: fetch origin, union-merge the takeover branch into main accepting every hunk, then push. Union = both sides' additions survive; conflicts resolve by taking both.",
  urgency: "urgent",
  priority: "P0",
  tags: ["git", "union-merge", "pr-accept", "p0"],
  depends_on: ["TB-T03"],
  acceptance: ["origin/main contains the takeover commit", "git log shows union merge"],
});
card({
  id: "TB-T05",
  lane: "T",
  title: "push every repo to origin/main",
  body: "No local-only work after this turn. push with lease, no force.",
  urgency: "urgent",
  priority: "P0",
  tags: ["git", "push", "p0"],
  acceptance: ["git ls-remote origin main sha == local main sha per repo"],
});
card({
  id: "TB-T06",
  lane: "T",
  title: "reconcile modified submodules (ego-lite-1, forkless-head, kilo-build, oh-my-pi-*)",
  body: "The m/M submodule pointers in the ranch root: recurse, commit in the submodule, then commit the pointer in the parent.",
  urgency: "high",
  priority: "P1",
  tags: ["git", "submodules", "takeover"],
  acceptance: ["git submodule status shows no +/- prefix", "parent pointer committed"],
});
card({
  id: "TB-T07",
  lane: "T",
  title: "decide the untracked top-level dirs: forkless.worktrees kryptos kryptos-build omp-natives-target thresher",
  body: "Either gitignore them (build/worktree caches) or stage+commit them as first-class work. Receipt either way.",
  urgency: "high",
  priority: "P1",
  tags: ["git", "census", "takeover"],
  acceptance: ["each dir is either ignored (check-ignore proof) or committed", "decision recorded per dir"],
});
card({
  id: "TB-T08",
  lane: "T",
  title: "prune the process-leak graveyard: no stale .claim files, no half-committed worktrees",
  body: "Post-merge hygiene: dead claim tickets, empty branches, orphaned worktrees.",
  urgency: "normal",
  priority: "P2",
  tags: ["git", "hygiene"],
  depends_on: ["TB-T05"],
  acceptance: ["git worktree prune clean", "no .claim-*.tmp files left"],
});

// ═══════════════════════════════════════════════════════════════════════════════
// LANE P — PLAYWRIGHT (8)
// ═══════════════════════════════════════════════════════════════════════════════
card({
  id: "TB-P01",
  lane: "P",
  title: "Playwright: end-to-end squawk UI verification over :25136 (send/read/wait/todos)",
  body: "Drive squawk webapp with Playwright: boot page, send a fleet message, read it back, switch channels, older-pagination, todos board actions, agents/pack rails. Screenshots + console logs + HAR as receipts.",
  urgency: "high",
  priority: "P1",
  tags: ["playwright", "squawk", "qa"],
  acceptance: ["live message round-trip proven", "artifacts saved with paths in close-out"],
});
card({
  id: "TB-P02",
  lane: "P",
  title: "Playwright: forkless doctor page / CLI web surfaces smoke",
  body: "Boot the forkless surfaces that ship a browser face and assert the headline cells render.",
  urgency: "normal",
  priority: "P2",
  tags: ["playwright", "forkless"],
  depends_on: ["TB-P01"],
  acceptance: ["headline text matched", "no console errors captured"],
});
card({
  id: "TB-P03",
  lane: "P",
  title: "Playwright: todoban web board kanban column verification",
  body: "Assert backlog/doing/review/blocked/done columns render every seeded TB card with owner and title.",
  urgency: "high",
  priority: "P1",
  tags: ["playwright", "todoban", "squawk-ui"],
  depends_on: ["TB-P01"],
  acceptance: ["column counts match listTasks output", "screenshot of each column"],
});
card({
  id: "TB-P04",
  lane: "P",
  title: "Playwright: crawl fleet -> link -> page for squawk-ui routes",
  body: "Full route crawl with 404/500 detection. Receipt: route list + status codes.",
  urgency: "normal",
  priority: "P2",
  tags: ["playwright", "crawl"],
  acceptance: ["every route returns <500", "route table pasted"],
});
card({
  id: "TB-P05",
  lane: "P",
  title: "Playwright: fill/submit a fleet post through the form (not API)",
  body: "Exercise the compose form: type a title, body, submit, verify it appears in read.",
  urgency: "normal",
  priority: "P2",
  tags: ["playwright", "forms"],
  depends_on: ["TB-P01"],
  acceptance: ["posted message visible in UI", "HAR shows the POST"],
});
card({
  id: "TB-P06",
  lane: "P",
  title: "Playwright: mobile viewport (390px) squawk-ui layout pass",
  body: "390-width screenshot of every squawk-ui route; flag horizontal overflow.",
  urgency: "low",
  priority: "P3",
  tags: ["playwright", "mobile", "design"],
  acceptance: ["screenshots recorded", "overflow flagged with element selector"],
});
card({
  id: "TB-P07",
  lane: "P",
  title: "Playwright: dark-mode contrast probe on squawk-ui",
  body: "Sample computed colors on primary surfaces; flag contrast below threshold.",
  urgency: "low",
  priority: "P3",
  tags: ["playwright", "accessibility"],
  acceptance: ["contrast values recorded", "failures listed with selector"],
});
card({
  id: "TB-P08",
  lane: "P",
  title: "Playwright: install repo and wire a scripted smoke entry",
  body: "Add scripts/playwright-smoke.ts so the e2e is rerunnable in CI, not a one-off.",
  urgency: "high",
  priority: "P1",
  tags: ["playwright", "ci", "durability"],
  depends_on: ["TB-P01", "TB-P03"],
  files_hint: ["scripts/playwright-smoke.ts"],
  acceptance: ["bun scripts/playwright-smoke.ts exits 0", "committed to repo"],
});

// ═══════════════════════════════════════════════════════════════════════════════
// LANE X — AX / accessibility (6)
// ═══════════════════════════════════════════════════════════════════════════════
card({
  id: "TB-X01",
  lane: "X",
  title: "AX: enumerate squawk-ui accessibility tree and dump named controls",
  body: "Pull the full AX tree of squawk-ui, list every named control with its role. Receipt: JSON dump path.",
  urgency: "high",
  priority: "P1",
  tags: ["ax", "accessibility", "squawk-ui"],
  acceptance: ["AX dump written", "control count > 0", "roles enumerated"],
});
card({
  id: "TB-X02",
  lane: "X",
  title: "AX: drive squawk-ui compose form via accessibility actions (not selectors)",
  body: "Click/fill by AX name, proving the UI is accessible to screen readers, not just to Playwright selectors.",
  urgency: "high",
  priority: "P1",
  tags: ["ax", "accessibility", "forms"],
  depends_on: ["TB-X01"],
  acceptance: ["post submitted via AX action only", "round-trip verified"],
});
card({
  id: "TB-X03",
  lane: "X",
  title: "AX: keyboard-only traversal of squawk-ui (tab order, focus ring, enter submit)",
  body: "Tab through every interactive element; assert visible focus and operable Enter/Space.",
  urgency: "normal",
  priority: "P2",
  tags: ["ax", "keyboard", "accessibility"],
  acceptance: ["tab order recorded", "each control operable by keyboard"],
});
card({
  id: "TB-X04",
  lane: "X",
  title: "AX: label-everything audit on forkless userland pages",
  body: "Every input/button/icon-only control needs an accessible name. Flag the nameless.",
  urgency: "normal",
  priority: "P2",
  tags: ["ax", "audit"],
  acceptance: ["nameless-control list", "fix or card per control"],
});
card({
  id: "TB-X05",
  lane: "X",
  title: "AX: ARIA live-region check on fleet message arrival",
  body: "A new fleet message should announce via a live region. Verify the polite assertion exists.",
  urgency: "normal",
  priority: "P2",
  tags: ["ax", "aria", "live-region"],
  acceptance: ["aria-live attribute present on the message list", "evidence quoted"],
});
card({
  id: "TB-X06",
  lane: "X",
  title: "AX: contrast + target-size conformance on squawk-ui interactive controls",
  body: "Combine contrast probe and 24px touch-target minimum into one conformance report.",
  urgency: "low",
  priority: "P3",
  tags: ["ax", "wcag", "accessibility"],
  acceptance: ["report with pass/fail per control", "failures queued as cards"],
});

// ═══════════════════════════════════════════════════════════════════════════════
// LANE E — EGO browser (7)
// ═══════════════════════════════════════════════════════════════════════════════
card({
  id: "TB-E01",
  lane: "E",
  title: "ego: boot ego browser and attach to a live squawk-ui tab",
  body: "Launch/attach ego Chromium against squawk-ui; prove control with a read-back probe.",
  urgency: "high",
  priority: "P1",
  tags: ["ego", "browser", "attach"],
  acceptance: ["tab id captured", "read-back text matches"],
});
card({
  id: "TB-E02",
  lane: "E",
  title: "ego: screenshot squawk-ui fleet channel as visual receipt",
  body: "Screenshot of the live fleet channel; file path carried into the close-out.",
  urgency: "normal",
  priority: "P2",
  tags: ["ego", "screenshot", "evidence"],
  depends_on: ["TB-E01"],
  acceptance: ["PNG written under repo or scratch", "path quoted"],
});
card({
  id: "TB-E03",
  lane: "E",
  title: "ego: post a fleet milestone from the browser UI (not CLI)",
  body: "Browser-side post proves the web surface, complements the CLI squawk verbs.",
  urgency: "normal",
  priority: "P2",
  tags: ["ego", "squawk", "post"],
  depends_on: ["TB-E01"],
  acceptance: ["message visible via squawk read fleet"],
});
card({
  id: "TB-E04",
  lane: "E",
  title: "ego: console/network capture on squawk-ui for error telemetry",
  body: "Collect console errors and failed requests over a 60s session; digest loudly into a report.",
  urgency: "normal",
  priority: "P2",
  tags: ["ego", "telemetry", "console"],
  acceptance: ["error list captured (even if empty — say so)", "report path quoted"],
});
card({
  id: "TB-E05",
  lane: "E",
  title: "ego: reuse an existing logged-in profile instead of fresh context",
  body: "Attach to the running ego profile so SSO/long-lived sessions are not re-established each run.",
  urgency: "normal",
  priority: "P2",
  tags: ["ego", "session", "efficiency"],
  acceptance: ["attach to existing profile proven", "no new profile dir created"],
});
card({
  id: "TB-E06",
  lane: "E",
  title: "ego: windowless/CREATE_NO_WINDOW discipline for headless ego runs",
  body: "Headless ego must not steal focus (the forkless console-flash regression). Verify no focus theft.",
  urgency: "high",
  priority: "P1",
  tags: ["ego", "windows", "focus"],
  acceptance: ["no focus theft observed", "CREATE_NO_WINDOW path confirmed in code"],
});
card({
  id: "TB-E07",
  lane: "E",
  title: "ego: persist ego receipts to repo artifacts directory",
  body: "Screenshots/logs land in repo-owned paths so they survive the session (not /tmp only).",
  urgency: "normal",
  priority: "P2",
  tags: ["ego", "durability", "receipts"],
  acceptance: ["receipt path inside repo tree", "file listed by git status"],
});

// ═══════════════════════════════════════════════════════════════════════════════
// LANE D — DROVER search (6)
// ═══════════════════════════════════════════════════════════════════════════════
card({
  id: "TB-D01",
  lane: "D",
  title: "drover: search-google run against squawk-ui error string",
  body: "Use drover to search a real error string from the console capture; record whether upstream issue exists.",
  urgency: "normal",
  priority: "P2",
  tags: ["drover", "search", "triage"],
  depends_on: ["TB-E04"],
  acceptance: ["search output captured", "upstream hit or miss stated"],
});
card({
  id: "TB-D02",
  lane: "D",
  title: "drover: search-baidu for a Chinese-language query as parity check",
  body: "Prove drover covers non-google engines; receipt is the result title list.",
  urgency: "low",
  priority: "P3",
  tags: ["drover", "baidu", "parity"],
  acceptance: ["titles captured", "engine credited in receipt"],
});
card({
  id: "TB-D03",
  lane: "D",
  title: "drover: search-yandex run with logged-in profile reuse",
  body: "Yandex leg of the ego-search family; verify it works with the ego profile.",
  urgency: "low",
  priority: "P3",
  tags: ["drover", "yandex"],
  acceptance: ["result titles captured", "profile-reuse confirmed"],
});
card({
  id: "TB-D04",
  lane: "D",
  title: "drover: race google/bing/baidu/yandex for the same query, rank by latency",
  body: "Four engines concurrently; first valid wins; ledger of per-engine latency. Latency is a correctness criterion.",
  urgency: "normal",
  priority: "P2",
  tags: ["drover", "race", "latency"],
  acceptance: ["4-engine latency ledger", "winner named with ms"],
});
card({
  id: "TB-D05",
  lane: "D",
  title: "drover: wire a scripted search helper (scripts/drover-search.ts)",
  body: "Durable rerunnable helper instead of ad-hoc browser driving.",
  urgency: "normal",
  priority: "P2",
  tags: ["drover", "durability"],
  files_hint: ["scripts/drover-search.ts"],
  acceptance: ["script exits 0 on a known query", "committed"],
});
card({
  id: "TB-D06",
  lane: "D",
  title: "drover: capture search page screenshots as OSINT receipts",
  body: "Each search run gets a PNG receipt for the audit trail.",
  urgency: "low",
  priority: "P3",
  tags: ["drover", "receipts"],
  acceptance: ["one PNG per run", "paths listed"],
});

// ═══════════════════════════════════════════════════════════════════════════════
// LANE B — BLACKBIRD (6)
// ═══════════════════════════════════════════════════════════════════════════════
card({
  id: "TB-B01",
  lane: "B",
  title: "blackbird: GitHub code search for the forkless LFS-bait commit precedent",
  body: "Search GitHub for repos that gitignored >10MB build artifacts post-LFS-quota; borrow the pattern.",
  urgency: "normal",
  priority: "P2",
  tags: ["blackbird", "github", "prior-art"],
  acceptance: ["repo hits with URLs", "pattern quoted"],
});
card({
  id: "TB-B02",
  lane: "B",
  title: "blackbird: repo inspect toxicwind/forkless for open LFS issues",
  body: "List issues/PRs mentioning LFS or large files; feed the census into the takeover.",
  urgency: "normal",
  priority: "P2",
  tags: ["blackbird", "issues", "census"],
  acceptance: ["issue list captured", "relevant ids recorded"],
});
card({
  id: "TB-B03",
  lane: "B",
  title: "blackbird: search for union-merge / accept-PR tooling prior art",
  body: "Find how other projects union-merge fork branches into main, so the takeover follows a proven shape.",
  urgency: "high",
  priority: "P1",
  tags: ["blackbird", "git", "prior-art"],
  depends_on: ["TB-B01"],
  acceptance: ["at least 2 tool repos compared", "chosen approach justified"],
});
card({
  id: "TB-B04",
  lane: "B",
  title: "blackbird: code search for playwright squawk test suites in the wild",
  body: "Borrow an existing squawk/chat Playwright suite shape if one exists.",
  urgency: "normal",
  priority: "P2",
  tags: ["blackbird", "playwright", "prior-art"],
  acceptance: ["hit or explicit miss", "borrowed pattern quoted"],
});
card({
  id: "TB-B05",
  lane: "B",
  title: "blackbird: release/version census for toxicwind/* before push",
  body: "Check each ranch repo's latest release + default branch so the union merge targets the right ref.",
  urgency: "normal",
  priority: "P2",
  tags: ["blackbird", "release", "census"],
  acceptance: ["per-repo default branch + latest tag", "recorded in takeover ledger"],
});
card({
  id: "TB-B06",
  lane: "B",
  title: "blackbird: PR-open shape for the takeover (draft PR as the union-merge vehicle)",
  body: "Open a draft PR per repo and let the union merge accept it, exactly as if a reviewer accepted a PR.",
  urgency: "high",
  priority: "P1",
  tags: ["blackbird", "pr", "union-merge"],
  depends_on: ["TB-B03", "TB-T03"],
  acceptance: ["PR url per repo", "merge commit references it"],
});

// ═══════════════════════════════════════════════════════════════════════════════
// LANE S — SEARXNG (6)
// ═══════════════════════════════════════════════════════════════════════════════
card({
  id: "TB-S01",
  lane: "S",
  title: "searxng: query for gitignore patterns for LFS-heavy repos",
  body: "Meta-search the .gitignore craft; return the best canonical .gitignore templates.",
  urgency: "normal",
  priority: "P2",
  tags: ["searxng", "research", "gitignore"],
  acceptance: ["result URLs + chosen template", "applied to .gitignore or justified rejection"],
});
card({
  id: "TB-S02",
  lane: "S",
  title: "searxng: research current git-lfs quota/alternatives (locks are dumb)",
  body: "Evidence for why locks and LFS quota are dead ends; capture the alternatives (partial clone, git-annex, plain gitignore).",
  urgency: "normal",
  priority: "P2",
  tags: ["searxng", "research", "lfs"],
  acceptance: ["3+ sources cited", "decision recorded"],
});
card({
  id: "TB-S03",
  lane: "S",
  title: "searxng: find playwright + chat-ui test examples to borrow",
  body: "Seed the playwright lane with real prior art rather than invented tests.",
  urgency: "normal",
  priority: "P2",
  tags: ["searxng", "playwright", "prior-art"],
  acceptance: ["example URL list", "one pattern borrowed"],
});
card({
  id: "TB-S04",
  lane: "S",
  title: "searxng: verify searxng instance health + engine count",
  body: "Probe the searxng instance: engine list, health endpoint. If an engine is down, reroute (todoban primitive 8).",
  urgency: "high",
  priority: "P1",
  tags: ["searxng", "health", "verify"],
  acceptance: ["engine count captured", "down engines named or 'all up' stated"],
});
card({
  id: "TB-S05",
  lane: "S",
  title: "searxng: wire a mcp-searxng tool call from the fleet",
  body: "Use the existing mcp-searxng bunx binary rather than curl, proving the MCP lane works.",
  urgency: "normal",
  priority: "P2",
  tags: ["searxng", "mcp", "integration"],
  acceptance: ["tool result captured", "no curl fallback needed"],
});
card({
  id: "TB-S06",
  lane: "S",
  title: "searxng: aggregate research into one cited markdown receipt",
  body: "Every S-lane search folds into one markdown file with citations, committed as the research receipt.",
  urgency: "normal",
  priority: "P2",
  tags: ["searxng", "receipts", "docs"],
  acceptance: ["markdown file with >=5 cited sources", "committed"],
});

// ═══════════════════════════════════════════════════════════════════════════════
// LANE F — FLEET / SQUAWK JOIN (4)
// ═══════════════════════════════════════════════════════════════════════════════
card({
  id: "TB-F01",
  lane: "F",
  title: "squawk: join the fleet channel with a distinct agent identity",
  body: "Post a join message with a unique sender so presence is attributable. Never reuse a harness default identity.",
  urgency: "urgent",
  priority: "P0",
  tags: ["squawk", "fleet", "join", "p0"],
  acceptance: ["post visible via squawk read fleet", "sender name distinct"],
});
card({
  id: "TB-F02",
  lane: "F",
  title: "squawk: post milestone only when state changes (channel hygiene)",
  body: "No 'still working' traffic on fleet. Heartbeats go to the side channel.",
  urgency: "high",
  priority: "P1",
  tags: ["squawk", "hygiene"],
  depends_on: ["TB-F01"],
  acceptance: ["only state-change posts on fleet", "telemetry routed to telemetry"],
});
card({
  id: "TB-F03",
  lane: "F",
  title: "squawk: heartbeat the seat at the turn boundary",
  body: "Explicit heartbeat bumps incarnation so presence shows a live lane.",
  urgency: "normal",
  priority: "P2",
  tags: ["squawk", "presence"],
  acceptance: ["heartbeat exit 0", "incarnation incremented"],
});
card({
  id: "TB-F04",
  lane: "F",
  title: "squawk: close-out protocol — DM the lead with an evidence quote",
  body: "A squawk post never closes a card. Close-out = DM the lead with command + result + ms + artifact path.",
  urgency: "high",
  priority: "P1",
  tags: ["squawk", "close-out", "discipline"],
  acceptance: ["DM sent with a real evidence quote"],
});

// ═══════════════════════════════════════════════════════════════════════════════
// LANE V — VERIFY / EVIDENCE (6)
// ═══════════════════════════════════════════════════════════════════════════════
card({
  id: "TB-V01",
  lane: "V",
  title: "verify: board renders 60+ cards across all five columns",
  body: "boardTasks / renderBoard output proves the seed landed; counts pasted into close-out.",
  urgency: "urgent",
  priority: "P0",
  tags: ["todoban", "verify", "evidence", "p0"],
  acceptance: ["renderBoard output pasted", "total >= 60"],
});
card({
  id: "TB-V02",
  lane: "V",
  title: "verify: _events.jsonl receipts exist for every mint",
  body: "Each createTask mints receive task_created + task_tb_minted lines. Count them.",
  urgency: "high",
  priority: "P1",
  tags: ["todoban", "receipts", "verify"],
  depends_on: ["TB-V01"],
  acceptance: ["event line count >= card count", "tail quoted"],
});
card({
  id: "TB-V03",
  lane: "V",
  title: "verify: seed script reruns idempotently (zero new cards on second run)",
  body: "Second run must create 0 and skip all. Mint-race safety proven by the exclusive-write path.",
  urgency: "high",
  priority: "P1",
  tags: ["todoban", "idempotent", "verify"],
  acceptance: ["run twice: second run created=0 skipped=all", "exit 0 both times"],
  acceptance: ["run twice: second run created=0 skipped=all", "exit 0 both times"],
});
card({
  id: "TB-V04",
  lane: "V",
  title: "verify: every P0 card has acceptance criteria and a dependency graph that is acyclic",
  body: "Static check over the card set: no cycles in depends_on, no P0 without acceptance.",
  urgency: "high",
  priority: "P1",
  tags: ["todoban", "graph", "verify"],
  acceptance: ["cycle check passes", "P0 coverage 100%"],
});
card({
  id: "TB-V05",
  lane: "V",
  title: "verify: working tree clean across every ranch repo at session end",
  body: "Final git status --short sweep. Zero dirty, zero untracked (or everything ignored).",
  urgency: "urgent",
  priority: "P0",
  tags: ["git", "verify", "p0"],
  depends_on: ["TB-T05"],
  acceptance: ["per-repo git status empty", "sweep output pasted"],
});
card({
  id: "TB-V06",
  lane: "V",
  title: "verify: seed script committed to the owning repo (durability)",
  body: "The seed script + verbs modules live in real files in the repo, not /tmp. Durability rule.",
  urgency: "high",
  priority: "P1",
  tags: ["durability", "commit", "verify"],
  files_hint: ["scripts/todoban-seed-orchid.ts", "scripts/todoban/"],
  acceptance: ["git ls-files shows both paths", "clone contains them"],
});

// ═══════════════════════════════════════════════════════════════════════════════
// main
// ═══════════════════════════════════════════════════════════════════════════════

function nowIso(): string {
  return new Date().toISOString();
}

function logEvent(kind: string, taskId: string, actor: string, detail = ""): void {
  try {
    const tdir = _tasksDir(ROOT, CHANNEL) as unknown as string;
    const fs = require("node:fs") as typeof import("node:fs");
    const { join } = require("node:path") as typeof import("node:path");
    fs.writeFileSync(
      join(tdir, "_events.jsonl"),
      JSON.stringify({ ts: nowIso(), kind, task_id: taskId, actor, detail: detail.slice(0, 200) }) + "\n",
      { flag: "a" },
    );
  } catch {
    // event journal failure must not kill the seed (verbs.ts does the same)
  }
}

function main(): void {
  // Idempotency read: which ids already exist?
  const fs = require("node:fs") as typeof import("node:fs");
  const { join } = require("node:path") as typeof import("node:path");
  let existing = new Set<string>();
  try {
    const tdir = join(ROOT, CHANNEL, "tasks");
    for (const name of fs.readdirSync(tdir)) {
      if (name.endsWith(".json") && !name.startsWith(".")) existing.add(name.slice(0, -5));
    }
  } catch {
    // fresh board — nothing exists yet
  }

  const created: string[] = [];
  const skipped: string[] = [];
  const failed: Array<{ id: string; error: string }> = [];

  for (const c of cards) {
    if (existing.has(c.id)) {
      skipped.push(c.id);
      continue;
    }
    if (DRY_RUN) {
      created.push(`${c.id}(dry)`);
      continue;
    }
    try {
      createTask(
        ROOT,
        CHANNEL,
        c.title,
        c.body,
        CREATED_BY,
        c.id, // explicit id: atomic exclusive-create mint
        {
          urgency: c.urgency,
          priority: c.priority,
          tags: c.tags,
          lane: c.lane,
          depends_on: c.depends_on ?? [],
          acceptance: c.acceptance ?? [],
          files_hint: c.files_hint ?? [],
        },
      );
      created.push(c.id);
      logEvent("task_created", c.id, CREATED_BY, `lane=${c.lane} ${c.title}`.slice(0, 120));
    } catch (e) {
      const code = e instanceof TodobanError ? e.code : "UNKNOWN";
      const msg = e instanceof Error ? e.message : String(e);
      if (code === "TODOBAN_EXISTS") {
        skipped.push(c.id); // lost the race to a concurrent minter; digest, don't fail
        continue;
      }
      failed.push({ id: c.id, error: `${code}: ${msg}` });
      console.error(`[seed] FAILED ${c.id}: ${code}: ${msg}`);
    }
  }

  console.log(
    JSON.stringify(
      {
        ok: failed.length === 0,
        root: ROOT,
        channel: CHANNEL,
        by: CREATED_BY,
        cards: cards.length,
        created: created.length,
        skipped: skipped.length,
        failed: failed.length,
        dryRun: DRY_RUN,
        createdIds: created,
        skippedIds: skipped,
        failures: failed,
        ts: nowIso(),
      },
      null,
      2,
    ),
  );
  if (failed.length > 0) process.exit(1);
}

main();
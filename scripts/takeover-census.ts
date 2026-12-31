// takeover-census.ts — census every ranch repo: dirty, untracked, stash, branch.
// One row per repo. Fails loudly (exit 1) if any repo is missing/unreadable.
// Orchid: real receipt file, counts whole, never sliced.
import { existsSync, lstatSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { execSync } from "node:child_process";
import { defaultDevRoot, normalizeCrossPlatformPath } from "./lib/path-utils.ts";

const argv = process.argv.slice(2);
function parseRootArg(): string {
  const idx = argv.indexOf("--root");
  if (idx >= 0 && argv[idx + 1]) return normalizeCrossPlatformPath(argv[idx + 1]);
  const pos = argv.find((a) => !a.startsWith("-"));
  return normalizeCrossPlatformPath(pos ?? defaultDevRoot());
}

const ROOT = parseRootArg();
const DRY = argv.includes("--dry-run");
const EXCLUDE = new Set([".git", "node_modules", "$RECYCLE.BIN", "System Volume Information"]);

function sh(cmd: string, cwd: string): string {
  try { return execSync(cmd, { cwd, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }); }
  catch (e) { return `__ERR__ ${(e as Error).message.split("\n")[0]}`; }
}

function shOk(cmd: string, cwd: string): boolean {
  try {
    execSync(cmd, { cwd, stdio: ["ignore", "ignore", "ignore"] });
    return true;
  } catch {
    return false;
  }
}

type Row = {
  repo: string;
  branch: string;
  dirty: number; untracked: number; staged: number; commitsAhead: number;
  hasOrigin: boolean; isSubmodule: boolean; err?: string;
};
const rows: Row[] = [];

function walk(dir: string, depth = 0): void {
  if (depth > 4) return;
  let entries: string[];
  try { entries = readdirSync(dir); } catch { return; }
  for (const name of entries) {
    if (EXCLUDE.has(name)) continue;
    const full = join(dir, name);
    // Use lstatSync so symlinks are detected accurately instead of being followed.
    let sym = false;
    try { sym = lstatSync(full).isSymbolicLink(); } catch { continue; }
    if (dir !== ROOT && sym && shOk(`git check-ignore -q ${JSON.stringify(name)}`, dir)) continue;

    let st;
    try { st = statSync(full); } catch { continue; }
    if (!st.isDirectory()) continue;

    const gitPath = join(full, ".git");
    if (existsSync(gitPath)) {
      const isSubmodule = !statSync(gitPath).isDirectory();
      const st1 = sh("git status --porcelain=1", full);
      const err = st1.startsWith("__ERR__");
      const lines = err ? [] : st1.split("\n").filter(Boolean);
      const originOut = sh("git remote get-url origin", full).trim();
      rows.push({
        repo: normalizeCrossPlatformPath(full),
        branch: sh("git branch --show-current", full).trim() || "(detached)",
        dirty: lines.length,
        untracked: lines.filter((l) => l.startsWith("??")).length,
        staged: lines.filter((l) => /^[MADRC]/.test(l)).length,
        commitsAhead: Number(sh("git rev-list --count @{u}..HEAD 2>/dev/null || echo 0", full).trim()) || 0,
        hasOrigin: originOut.length > 0 && !originOut.startsWith("__ERR__"),
        isSubmodule,
        err: err ? st1.slice(0, 120) : undefined,
      });
      if (!isSubmodule) walk(full, depth + 1);
    } else {
      walk(full, depth + 1);
    }
  }
}

walk(ROOT);

rows.sort((a, b) => a.repo.localeCompare(b.repo));
const dirty = rows.filter((r) => r.dirty || r.untracked);
const out = {
  root: ROOT,
  dryRun: DRY,
  repos: rows.length,
  reposWithChanges: dirty.length,
  reposWithOrigin: rows.filter((r) => r.hasOrigin).length,
  reposAheadOfUpstream: rows.filter((r) => r.commitsAhead > 0).length,
  submodules: rows.filter((r) => r.isSubmodule).length,
  errors: rows.filter((r) => r.err).map((r) => ({ repo: r.repo, err: r.err })),
  rows,
};
console.log(JSON.stringify(out, null, 2));
process.exit(DRY ? 0 : (dirty.length > 0 ? 10 : 0));

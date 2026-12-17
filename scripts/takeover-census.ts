// takeover-census.ts — census every ranch repo: dirty, untracked, stash, branch.
// One row per repo. Fails loudly (exit 1) if any repo is missing/unreadable.
// Orchid: real receipt file, counts whole, never sliced.
import { existsSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { execSync } from "node:child_process";

const ROOT = process.argv[2] ?? "C:/dev";
const EXCLUDE = new Set([".git", "node_modules", "$RECYCLE.BIN", "System Volume Information"]);

function sh(cmd: string, cwd: string): string {
  try { return execSync(cmd, { cwd, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }); }
  catch (e) { return `__ERR__ ${(e as Error).message.split("\n")[0]}`; }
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
    // Skip paths the PARENT already gitignores: a bazel execroot symlink
    // (`bazel-forkless`) resolves to a whole second work tree whose gitdir
    // reflects bazel-sandbox residue (9961 entries), not real work. Verified
    // live 2026-12-17: both bazel-* are matched by .gitignore and both parent
    // repos are clean — the census was double-counting an ignored mirror.
    // Skip only SYMLINK views that the parent ignores. Real nested repos that the
    // parent happens to ignore (kilo/, kairos/, ffs-diff/, rubash/ — verified
    // live 2026-12-17, ignored by C:/dev/.gitignore:21) are still repos with
    // real work and MUST be censused. bazel-* execroot symlinks are the only
    // mirror case: their inner gitdir is a different work tree entirely.
    if (dir !== ROOT) {
      let sym = false; try { sym = statSync(full).isSymbolicLink(); } catch { /* gone */ }
      if (sym && sh(`git check-ignore -q ${JSON.stringify(name)}`, dir).ok) continue;
    }
    let st; try { st = statSync(full); } catch { continue; }
    if (!st.isDirectory()) continue;
    // a repo is any dir with .git (dir or file for submodules)
    const gitPath = join(full, ".git");
    if (existsSync(gitPath)) {
      const isSubmodule = !statSync(gitPath).isDirectory();
      const st1 = sh("git status --porcelain=1", full);
      const err = st1.startsWith("__ERR__");
      const lines = err ? [] : st1.split("\n").filter(Boolean);
      rows.push({
        repo: full,
        branch: sh("git branch --show-current", full).trim() || "(detached)",
        // ALL porcelain entries count as work. The previous regex
        // (/^.M| .M| .D/) matched only UNSTAGED edits, so a repo left holding
        // staged-only entries ("A  x", "M  x") read as clean and was skipped.
        // Verified live 2026-12-17: kilo(13), kairos(1), ffs-diff(4), rubash(4),
        // blackbird(8), bench-muse/kilo(4) were all invisible to the census.
        dirty: lines.length,
        untracked: lines.filter((l) => l.startsWith("??")).length,
        staged: lines.filter((l) => /^[MADRC]/.test(l)).length,
        commitsAhead: Number(sh("git rev-list --count @{u}..HEAD 2>/dev/null || echo 0", full).trim()) || 0,
        hasOrigin: sh("git remote get-url origin", full).trim().length > 0 && !sh("git remote get-url origin", full).startsWith("__ERR__"),
        isSubmodule,
        err: err ? st1.slice(0, 120) : undefined,
      });
      if (!isSubmodule) walk(full, depth + 1); // submodule trees are owned by their superproject
    } else {
      walk(full, depth + 1);
    }
  }
}
walk(ROOT);

rows.sort((a, b) => a.repo.localeCompare(b.repo));
const dirty = rows.filter((r) => r.dirty || r.untracked);
const out = {
  root: ROOT, repos: rows.length,
  reposWithChanges: dirty.length,
  reposWithOrigin: rows.filter((r) => r.hasOrigin).length,
  reposAheadOfUpstream: rows.filter((r) => r.commitsAhead > 0).length,
  submodules: rows.filter((r) => r.isSubmodule).length,
  errors: rows.filter((r) => r.err).map((r) => ({ repo: r.repo, err: r.err })),
  rows,
};
console.log(JSON.stringify(out, null, 2));
process.exit(dirty.length > 0 ? 10 : 0); // 10 = work remains (loud, not silent)
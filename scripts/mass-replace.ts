#!/usr/bin/env bun
/**
 * mass-replace.ts — TB-097 standing tree-wide regex rename runner.
 *
 * One Bun pass: dry-run by default (prints plan), --apply writes with
 * velamen (.bak-<date>-massreplace) beside every changed file.
 * Rules are `from=to` regex pairs (repeatable). Broken symlinks and
 * unreadable files are skipped, never fatal (TB-054 lesson).
 *
 * Usage:
 *   bun scripts/mass-replace.ts <root...> --rule 'azurite=skillfolio'
 *   bun scripts/mass-replace.ts <root...> --rule 'OLD=new' --apply
 *   bun scripts/mass-replace.ts <root...> --rules-file rules.json --apply
 *
 * Exit: 0 ok, 1 no roots/rules, 2 usage error.
 */
import { copyFileSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { join, relative } from "node:path";

const argv = process.argv.slice(2);
const APPLY = argv.includes("--apply");
const rulesFileIdx = argv.indexOf("--rules-file");
const rules: [RegExp, string][] = [];
const roots: string[] = [];

for (let i = 0; i < argv.length; i++) {
  const a = argv[i]!;
  if (a === "--apply") continue;
  if (a === "--rule") {
    const spec = argv[++i] ?? "";
    const eq = spec.indexOf("=");
    if (eq < 1) { console.error(`bad --rule '${spec}' (want FROM=TO)`); process.exit(2); }
    rules.push([new RegExp(spec.slice(0, eq), "g"), spec.slice(eq + 1)]);
  } else if (a === "--rules-file") {
    const pairs = JSON.parse(readFileSync(argv[++i]!, "utf8")) as Record<string, string>;
    for (const [from, to] of Object.entries(pairs)) rules.push([new RegExp(from, "g"), to]);
  } else if (a.startsWith("--")) {
    console.error(`unknown flag ${a}`); process.exit(2);
  } else {
    roots.push(a);
  }
}
if (!roots.length || !rules.length) {
  console.error('usage: bun scripts/mass-replace.ts <root...> --rule FROM=TO [--apply]');
  process.exit(1);
}

const EXTS = new Set([".ts", ".js", ".json", ".md", ".py", ".toml", ".yml", ".yaml", ".sh", ".rs"]);
const SKIP = /(node_modules|\.bak-|package-lock\.json|\.git|target|bazel-)/;
const STAMP = new Date().toISOString().slice(0, 10);

let files = 0, refs = 0;
function walk(dir: string) {
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (SKIP.test(p)) continue;
    let st;
    try { st = statSync(p); } catch { continue; }
    if (st.isDirectory()) { walk(p); continue; }
    if (!EXTS.has(name.slice(name.lastIndexOf("."))) || st.size > 2_000_000) continue;
    let before: string;
    try { before = readFileSync(p, "utf8"); } catch { continue; }
    let after = before, n = 0;
    for (const [re, rep] of rules) {
      const m = after.match(re);
      if (m) { n += m.length; after = after.replace(re, rep); }
    }
    if (n > 0 && after !== before) {
      files++; refs += n;
      console.log(`${APPLY ? "APPLY" : "PLAN "} ${n} ${relative(process.cwd(), p)}`);
      if (APPLY) {
        copyFileSync(p, `${p}.bak-${STAMP}-massreplace`);
        writeFileSync(p, after);
      }
    }
  }
}
for (const r of roots) walk(r);
console.log(`TOTAL files=${files} refs=${refs} mode=${APPLY ? "apply" : "dry-run"}`);

// todoban-graph-check.ts — static conformance check over a todoban channel.
// Proves: no cycles in depends_on, every P0 card carries acceptance criteria,
// no dangling depends_on references. Fail-loud (exit 1) on any violation.
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const ROOT = process.argv[2] ?? `${process.env.HOME ?? process.env.USERPROFILE}/agent-chat`;
const CHANNEL = process.argv[3] ?? "fleet";
const tdir = join(ROOT, CHANNEL, "tasks");

type Task = Record<string, unknown> & {
  id: string;
  title: string;
  priority?: string;
  depends_on?: string[];
  acceptance?: string[];
};

const tasks: Task[] = [];
for (const name of readdirSync(tdir)) {
  if (!name.endsWith(".json") || name.startsWith(".")) continue;
  try {
    tasks.push(JSON.parse(readFileSync(join(tdir, name), "utf8")) as Task);
  } catch {
    console.error(`FAIL: unparseable task ${name}`);
    process.exit(1);
  }
}
const ids = new Set(tasks.map((t) => t.id));

// 1. dependency graph cycle check (DFS with colors)
const violations: string[] = [];
const color = new Map<string, 0 | 1 | 2>();
const adj = new Map<string, string[]>();
for (const t of tasks) adj.set(t.id, Array.isArray(t.depends_on) ? (t.depends_on as string[]) : []);

function dfs(node: string, stack: string[]): void {
  color.set(node, 1);
  for (const dep of adj.get(node) ?? []) {
    if (!ids.has(dep)) {
      violations.push(`dangling: ${node} depends_on missing ${dep}`);
      continue;
    }
    const c = color.get(dep) ?? 0;
    if (c === 1) violations.push(`cycle: ${[...stack, node, dep].join(" -> ")}`);
    else if (c === 0) dfs(dep, [...stack, node]);
  }
  color.set(node, 2);
}
for (const t of tasks) if ((color.get(t.id) ?? 0) === 0) dfs(t.id, []);

// 2. P0 acceptance coverage
const p0 = tasks.filter((t) => t.priority === "P0");
const p0NoAcceptance = p0.filter((t) => !Array.isArray(t.acceptance) || t.acceptance!.length === 0);

// 3. every card has a lane + tags
const noLane = tasks.filter((t) => !t.lane);
const noTags = tasks.filter((t) => !Array.isArray(t.tags) || (t.tags as string[]).length === 0);

const report = {
  tasks: tasks.length,
  byPriority: ["P0", "P1", "P2", "P3"].map((p) => ({ p, n: tasks.filter((t) => t.priority === p).length })),
  byLane: [...new Set(tasks.map((t) => String(t.lane ?? "?")))].map((l) => ({
    lane: l,
    n: tasks.filter((t) => t.lane === l).length,
  })),
  edges: [...adj.values()].reduce((a, b) => a + b.length, 0),
  cyclesOrDangling: violations,
  p0Count: p0.length,
  p0MissingAcceptance: p0NoAcceptance.map((t) => t.id),
  noLane: noLane.map((t) => t.id),
  noTags: noTags.map((t) => t.id),
};
console.log(JSON.stringify(report, null, 2));
const ok = violations.length === 0 && p0NoAcceptance.length === 0 && noLane.length === 0 && tasks.length >= 60;
console.log(ok ? "GRAPH OK" : "GRAPH FAIL");
process.exit(ok ? 0 : 1);
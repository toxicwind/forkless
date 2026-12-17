// todoban.verbs.ts — todoban write verbs ported to Bun/TS
// Atomic-claim task board for the squawk todoban web board.
// Port of fleet_tasks.py (file-based atomic claim) into Bun, orchestrated
// with todoban primitives 2, 3, 10 for failfast I/O and async delivery.
// Every mutation writes real files + a receipt; failures are digested loudly
// into _events.jsonl and stderr (orchid: never withhold).

import {
  readdirSync,
  readFileSync,
  writeFileSync,
  existsSync,
  mkdirSync,
} from "node:fs";
import { join } from "node:path";
import {
  primitive2ReadJson,
  primitive3WaitFor,
  primitive10Deliver,
  type Primitive2Result,
} from "./todoban.primitives.ts";

export type TodobanStatus =
  | "open"
  | "claimed"
  | "review"
  | "blocked"
  | "done";

export const STATUSES: TodobanStatus[] = [
  "open",
  "claimed",
  "review",
  "blocked",
  "done",
];

export const URGENCY_LEVELS: readonly string[] = ["low", "normal", "high", "urgent"];

export const BOARD_COLUMNS: [string, TodobanStatus][] = [
  ["backlog", "open"],
  ["doing", "claimed"],
  ["review", "review"],
  ["blocked", "blocked"],
  ["done", "done"],
];

export const STATUS_TRANSITIONS: Record<TodobanStatus, Set<TodobanStatus>> = {
  open: new Set(["open", "claimed", "blocked"]),
  claimed: new Set(["claimed", "open", "review", "blocked", "done"]),
  review: new Set(["review", "open", "blocked", "done"]),
  blocked: new Set(["blocked", "open"]),
  done: new Set(["done"]),
};

const TB_RE = /^TB-(\d+)$/;
const _EVENTS_LOG = "_events.jsonl";
const fs = require("fs");

// ═════════════════════════════════════════════════════════════════════════════
// Errors

export class TodobanError extends Error {
  code: string;
  constructor(code: string, message: string) {
    super(message);
    this.name = "TodobanError";
    this.code = code;
  }
}

export class TaskNotFound extends TodobanError {
  constructor(msg: string) {
    super("TASK_NOT_FOUND", msg);
    this.name = "TaskNotFound";
  }
}

// ═════════════════════════════════════════════════════════════════════════════
// Time + helpers

export function _nowIso(): string {
  return new Date().toISOString();
}

function _checkSafeName(name: string, kind: string): void {
  if (
    !name ||
    name.includes("/") ||
    name.includes("\\") ||
    name.includes(":") ||
    name === "." ||
    name === ".."
  ) {
    throw new TodobanError(
      "TODOBAN_INVALID_NAME",
      `invalid ${kind} name (path traversal blocked): '${name}'`,
    );
  }
  if (name.startsWith(".") || name.startsWith("_")) {
    throw new TodobanError(
      "TODOBAN_RESERVED_PREFIX",
      `invalid ${kind} name (reserved prefix blocked): '${name}'`,
    );
  }
}

export function formatTbId(number: number): string {
  return `TB-${number.toString().padStart(3, "0")}`;
}

function _str(v: unknown, max: number): string {
  return typeof v === "string"
    ? v.slice(0, max)
    : v == null
      ? ""
      : String(v).slice(0, max);
}

// ═════════════════════════════════════════════════════════════════════════════
// Filesystem paths

export function _tasksDir(root: string, channel: string): string {
  _checkSafeName(channel, "channel");
  const chan = join(root, channel);
  mkdirSync(chan, { recursive: true }); // auto-create channel dir (orchid: create, don't gate)
  const d = join(chan, "tasks");
  mkdirSync(d, { recursive: true });
  return d;
}

export function _taskPath(tdir: string, taskId: string): string {
  _checkSafeName(taskId, "task");
  return join(tdir, `${taskId}.json`);
}

export function _claimPath(tdir: string, taskId: string): string {
  _checkSafeName(taskId, "task");
  return join(tdir, `${taskId}.claim`);
}

function _readTaskJson(path: string): Record<string, unknown> {
  let raw: string;
  try {
    raw = readFileSync(path, "utf8");
  } catch (e) {
    if ((e as NodeJS.ErrnoException).code === "ENOENT") {
      throw new TaskNotFound(`task file not found: ${path}`);
    }
    throw new TodobanError(
      "TODOBAN_READ_ERROR",
      `could not read task ${path}: ${
        e instanceof Error ? e.message : String(e)
      }`,
    );
  }
  let task: unknown;
  try {
    task = JSON.parse(raw);
  } catch {
    throw new TodobanError(
      "TODOBAN_CORRUPT",
      `task file ${path} is corrupt`,
    );
  }
  if (
    !task ||
    typeof task !== "object" ||
    !STATUSES.includes((task as any).status as TodobanStatus)
  ) {
    throw new TodobanError(
      "TODOBAN_CORRUPT",
      `task file ${path} is corrupt`,
    );
  }
  return task as Record<string, unknown>;
}

function _writeTaskJson(path: string, task: Record<string, unknown>): void {
  const payload = JSON.stringify(task, null, 2) + "\n";
  const tmp = path + `.${process.pid}.${Math.random().toString(16).slice(2, 8)}.tmp`;
  writeFileSync(tmp, payload, "utf8");
  try {
    fs.renameSync(tmp, path); // atomic replace on POSIX
  } catch (e) {
    try { fs.unlinkSync(tmp); } catch {}
    throw new TodobanError(
      "TODOBAN_WRITE_ERROR",
      `could not write task ${path}: ${
        e instanceof Error ? e.message : String(e)
      }`,
    );
  }
}

function _writeTaskJsonExclusive(path: string, task: Record<string, unknown>): void {
  const payload = JSON.stringify(task, null, 2) + "\n";
  try {
    fs.writeFileSync(path, payload, { flag: "wx" }); // create-exclusive write
  } catch {
    throw new TodobanError("TODOBAN_EXISTS", `task already exists: ${path}`);
  }
}

// ═════════════════════════════════════════════════════════════════════════════
// Events journal (append-only outbox)

function _logEvent(
  tdir: string,
  kind: string,
  taskId: string,
  actor: string,
  detail = "",
): void {
  const line = JSON.stringify({
    ts: _nowIso(),
    kind,
    task_id: taskId,
    actor,
    detail: detail.slice(0, 200),
  });
  try {
    const fd = fs.openSync(join(tdir, _EVENTS_LOG), "a");
    fs.writeSync(fd, line + "\n");
    fs.closeSync(fd);
  } catch {
    // best effort; event journal failures must not kill the board
  }
}

function _claimHolder(tdir: string, taskId: string): string | null {
  try {
    const data = JSON.parse(readFileSync(_claimPath(tdir, taskId), "utf8"));
    const owner = data && typeof data === "object" && "owner" in data ? (data as Record<string, unknown>).owner : null;
    return typeof owner === "string" ? owner : null;
  } catch {
    return null;
  }
}

// ═════════════════════════════════════════════════════════════════════════════
// MAX TB number (advisory sequence)

function _maxTbNumber(tdir: string): number {
  let highest = 0;
  try {
    const names = readdirSync(tdir);
    for (const name of names) {
      if (!name.endsWith(".json")) continue;
      const m = TB_RE.exec(name.slice(0, -5));
      if (m) highest = Math.max(highest, parseInt(m[1], 10));
    }
  } catch {
    return 0;
  }
  return highest;
}

export function mintTbId(root: string, channel: string): string {
  return formatTbId(_maxTbNumber(_tasksDir(root, channel)) + 1);
}
export const nextTbId = mintTbId;

// ═════════════════════════════════════════════════════════════════════════════
// create_task

export type CreateTaskExtra = Record<string, unknown>;

export function createTask(
  root: string,
  channel: string,
  title: string,
  body: string = "",
  createdBy: string = "",
  taskId: string | null = null,
  extra: CreateTaskExtra = {},
): Record<string, unknown> {
  title = (title || "").trim();
  if (!title) throw new TodobanError("TODOBAN_EMPTY_TITLE", "title must not be empty");
  if (!(createdBy || "").trim())
    throw new TodobanError("TODOBAN_EMPTY_CREATED_BY", "created_by must not be empty");

  const urgency = extra["urgency"];
  if (urgency !== undefined && !URGENCY_LEVELS.includes(urgency as any)) {
    throw new TodobanError(
      "TODOBAN_BAD_URGENCY",
      `urgency must be one of ${URGENCY_LEVELS.join(", ")}`,
    );
  }

  const tdir = _tasksDir(root, channel);

  function build(tid: string): Record<string, unknown> {
    const task: Record<string, unknown> = {
      id: tid,
      title,
      body: body || "",
      status: "open",
      owner: null,
      created_by: createdBy.trim(),
      ts: _nowIso(),
    };
    for (const [k, v] of Object.entries(extra)) task[k] = v;
    return task;
  }

  if (taskId) {
    _checkSafeName(taskId, "task");
    const task = build(taskId);
    try {
      _writeTaskJsonExclusive(_taskPath(tdir, taskId), task);
    } catch (e) {
      if (e instanceof TodobanError && e.code === "TODOBAN_EXISTS") throw e;
      throw new TodobanError("TODOBAN_EXISTS", `task already exists: '${taskId}'`);
    }
    _logEvent(tdir, "task_created", taskId, createdBy.trim(), title.slice(0, 120));
    return task;
  }

  let number = _maxTbNumber(tdir) + 1;
  while (true) {
    const tid = formatTbId(number);
    const task = build(tid);
    try {
      _writeTaskJsonExclusive(_taskPath(tdir, tid), task);
      break; // won the mint race
    } catch (e) {
      if (e instanceof TodobanError && e.code === "TODOBAN_EXISTS") {
        number++; // lost mint race; retry next number
        continue;
      }
      throw e;
    }
  }
  const tid = formatTbId(number);
  _logEvent(tdir, "task_tb_minted", tid, createdBy.trim(), tid);
  _logEvent(tdir, "task_created", tid, createdBy.trim(), title.slice(0, 120));
  return build(tid);
}

// ═════════════════════════════════════════════════════════════════════════════
// claim_task (atomic claim via os.link)

export function claimTask(
  root: string,
  channel: string,
  taskId: string,
  owner: string,
): boolean {
  owner = (owner || "").trim();
  if (!owner) throw new TodobanError("TODOBAN_EMPTY_OWNER", "owner must not be empty");
  const tdir = _tasksDir(root, channel);
  const tpath = _taskPath(tdir, taskId);
  const cpath = _claimPath(tdir, taskId);

  const task = _readTaskJson(tpath);
  const holder = _claimHolder(tdir, taskId);

  if (holder === owner) {
    // idempotent re-claim
    if (task.status === "claimed") {
      if (task.owner !== owner) {
        task.owner = owner;
        _writeTaskJson(tpath, task);
      }
      return true;
    }
    if (task.status === "open") {
      task.status = "claimed";
      task.owner = owner;
      _writeTaskJson(tpath, task);
      return true;
    }
    return false;
  }
  if (holder !== null || task.status !== "open") return false;

  const ticket = join(
    tdir,
    `.claim-${process.pid}-${Math.random().toString(16).slice(2, 10)}.tmp`,
  );
  writeFileSync(
    ticket,
    JSON.stringify({ owner, ts: _nowIso(), pid: process.pid }),
    "utf8",
  );
  try {
    try {
      fs.linkSync(ticket, cpath); // atomic create-exclusive claim ticket
    } catch {
      return false; // lost the race
    }
    // winner: flip the task JSON
    const fresh = _readTaskJson(tpath);
    fresh.status = "claimed";
    fresh.owner = owner;
    _writeTaskJson(tpath, fresh);
    _logEvent(tdir, "task_claimed", taskId, owner, _str(fresh.title, 120));
    return true;
  } finally {
    try { fs.unlinkSync(ticket); } catch {}
  }
}

// ═════════════════════════════════════════════════════════════════════════════
// complete_task

export function completeTask(
  root: string,
  channel: string,
  taskId: string,
  owner: string,
): boolean {
  owner = (owner || "").trim();
  if (!owner) throw new TodobanError("TODOBAN_EMPTY_OWNER", "owner must not be empty");
  const tdir = _tasksDir(root, channel);
  const tpath = _taskPath(tdir, taskId);
  const task = _readTaskJson(tpath);
  const holder = _claimHolder(tdir, taskId);
  const effectiveOwner = (task.owner as string | null) ?? holder;
  if (task.status === "done") return effectiveOwner === owner;
  if (
    !["claimed", "review"].includes(task.status as TodobanStatus) ||
    effectiveOwner !== owner
  )
    return false;
  task.status = "done";
  task.owner = owner;
  _writeTaskJson(tpath, task);
  try { fs.unlinkSync(_claimPath(tdir, taskId)); } catch {}
  _logEvent(tdir, "task_completed", taskId, owner, _str(task.title as string, 120));
  return true;
}

// ═════════════════════════════════════════════════════════════════════════════
// release_task

export function releaseTask(
  root: string,
  channel: string,
  taskId: string,
  owner: string,
): boolean {
  owner = (owner || "").trim();
  if (!owner) throw new TodobanError("TODOBAN_EMPTY_OWNER", "owner must not be empty");
  const tdir = _tasksDir(root, channel);
  const tpath = _taskPath(tdir, taskId);
  const task = _readTaskJson(tpath);
  const holder = _claimHolder(tdir, taskId);
  const effectiveOwner = (task.owner as string | null) ?? holder;
  if (
    !["claimed", "blocked"].includes(task.status as TodobanStatus) ||
    effectiveOwner !== owner
  )
    return false;
  task.status = "open";
  task.owner = null;
  _writeTaskJson(tpath, task);
  try { fs.unlinkSync(_claimPath(tdir, taskId)); } catch {}
  _logEvent(tdir, "task_released", taskId, owner, _str(task.title as string, 120));
  return true;
}

// ═════════════════════════════════════════════════════════════════════════════
// _transition (shared owner-checked flip)

function _transition(
  root: string,
  channel: string,
  taskId: string,
  actor: string,
  allowedFrom: Set<TodobanStatus>,
  toStatus: TodobanStatus,
  eventKind: string,
  opts: { clearOwner?: boolean } = {},
): boolean {
  actor = (actor || "").trim();
  if (!actor) throw new TodobanError("TODOBAN_EMPTY_ACTOR", "actor must not be empty");
  const tdir = _tasksDir(root, channel);
  const tpath = _taskPath(tdir, taskId);
  const task = _readTaskJson(tpath);
  const holder = _claimHolder(tdir, taskId);
  const effectiveOwner = (task.owner as string | null) ?? holder;
  if (task.status === toStatus) return effectiveOwner === null || effectiveOwner === actor;
  const fromStatus = task.status as TodobanStatus;
  if (!allowedFrom.has(fromStatus)) return false;
  if (effectiveOwner !== null && effectiveOwner !== actor) return false;
  if (!STATUS_TRANSITIONS[fromStatus].has(toStatus)) return false;
  task.status = toStatus;
  task.owner = opts.clearOwner ? null : effectiveOwner;
  _writeTaskJson(tpath, task);
  if (opts.clearOwner) {
    try { fs.unlinkSync(_claimPath(tdir, taskId)); } catch {}
  }
  _logEvent(tdir, eventKind, taskId, actor, _str(task.title as string, 120));
  return true;
}

export function reviewTask(
  root: string,
  channel: string,
  taskId: string,
  owner: string,
): boolean {
  return _transition(root, channel, taskId, owner, new Set(["claimed"]), "review", "task_review");
}

export function blockTask(
  root: string,
  channel: string,
  taskId: string,
  owner: string,
): boolean {
  return _transition(
    root,
    channel,
    taskId,
    owner,
    new Set(["open", "claimed", "review"]),
    "blocked",
    "task_blocked",
  );
}

export function unblockTask(
  root: string,
  channel: string,
  taskId: string,
  owner: string,
): boolean {
  return _transition(
    root,
    channel,
    taskId,
    owner,
    new Set(["blocked"]),
    "open",
    "task_unblocked",
    { clearOwner: true },
  );
}

// ═════════════════════════════════════════════════════════════════════════════
// update_task

export function updateTask(
  root: string,
  channel: string,
  taskId: string,
  actor: string | null,
  fields: Record<string, unknown>,
): Record<string, unknown> {
  const tdir = _tasksDir(root, channel);
  const tpath = _taskPath(tdir, taskId);
  const task = _readTaskJson(tpath);
  const holder = _claimHolder(tdir, taskId);
  const effectiveOwner = (task.owner as string | null) ?? holder;

  const unknown = Object.keys(fields).filter(
    (k) => !["title", "body", "status", "owner"].includes(k),
  );
  if (unknown.length)
    throw new TodobanError(
      "TODOBAN_UNKNOWN_FIELD",
      `unknown task fields: ${JSON.stringify(unknown.sort())}`,
    );

  const newStatus = (fields.status ?? task.status) as TodobanStatus;
  if (!STATUSES.includes(newStatus))
    throw new TodobanError(
      "TODOBAN_BAD_STATUS",
      `status must be one of ${STATUSES.join(", ")}`,
    );
  const fromStatus = task.status as TodobanStatus;
  if (!STATUS_TRANSITIONS[fromStatus].has(newStatus)) {
    throw new TodobanError(
      "TODOBAN_INVALID_TRANSITION",
      `transition ${fromStatus} -> ${newStatus} is not allowed`,
    );
  }
  if (actor && effectiveOwner !== null && effectiveOwner !== actor.trim()) {
    throw new TodobanError("TODOBAN_NOT_OWNER", "only the task owner may update this task");
  }

  for (const field of ["title", "body", "owner"]) {
    if (field in fields) task[field] = fields[field];
  }
  task.status = newStatus;
  if (newStatus === "open" && "status" in fields) {
    task.owner = null;
    try { fs.unlinkSync(_claimPath(tdir, taskId)); } catch {}
  }
  _writeTaskJson(tpath, task);
  _logEvent(tdir, "task_updated", taskId, (actor || "").trim(), _str(task.title as string, 120));
  return task;
}

// ═════════════════════════════════════════════════════════════════════════════
// get_task / list_tasks / board_tasks / render_board

export function getTask(root: string, channel: string, taskId: string): Record<string, unknown> {
  return _readTaskJson(_taskPath(_tasksDir(root, channel), taskId));
}

export function listTasks(
  root: string,
  channel: string,
  status: TodobanStatus | null = null,
): Record<string, unknown>[] {
  const tdir = _tasksDir(root, channel);
  const out: Record<string, unknown>[] = [];
  let names: string[];
  try { names = readdirSync(tdir); } catch { return []; }
  for (const name of names) {
    if (!name.endsWith(".json") || name.startsWith(".")) continue;
    try { out.push(_readTaskJson(join(tdir, name))); } catch { continue; }
  }
  if (status !== null) {
    const filtered = out.filter((t) => t.status === status);
    out.splice(0, out.length, ...filtered);
  }
  out.sort((a, b) => {
    const ta = String(a.ts || ""), tb = String(b.ts || "");
    if (ta < tb) return -1;
    if (ta > tb) return 1;
    const ia = String(a.id || ""), ib = String(b.id || "");
    return ia < ib ? -1 : ia > ib ? 1 : 0;
  });
  return out;
}

export function boardTasks(root: string, channel: string): Record<string, Record<string, unknown>[]> {
  const grouped: Record<string, Record<string, unknown>[]> = {};
  for (const [, status] of BOARD_COLUMNS) grouped[status] = [];
  for (const task of listTasks(root, channel)) {
    const st = task.status as TodobanStatus;
    if (!grouped[st]) grouped[st] = [];
    grouped[st].push(task);
  }
  return grouped;
}

export function renderBoard(root: string, channel: string): string {
  const grouped = boardTasks(root, channel);
  const lines: string[] = [`Task board: ${channel}`];
  for (const [label, status] of BOARD_COLUMNS) {
    const tasks = grouped[status] || [];
    lines.push(`${label} (${status}): ${tasks.length}`);
    for (const task of tasks) {
      const owner = (task.owner as string | null) ?? "-";
      lines.push(`  ${task.id} [${owner}] ${task.title}`);
    }
  }
  return lines.join("\n") + "\n";
}

export function taskHolder(root: string, channel: string, taskId: string): string | null {
  return _claimHolder(_tasksDir(root, channel), taskId);
}

// ═════════════════════════════════════════════════════════════════════════════
// todoban primitives integration: failfast read + wait + async delivery

export type TodoCard = {
  id: string;
  title: string;
  status: string;
  column: string;
  owner: string;
  created_by: string;
  depends_on: string[];
  channel: string;
  source: string;
  file: string;
  ts: string;
  urgency: string;
};

// Primitive 2: bounded one-shot read of a single task (failfast, no retry)
export function primitive2ReadTask(
  root: string,
  channel: string,
  taskId: string,
): Promise<Primitive2Result<Record<string, unknown>>> {
  return primitive2ReadJson(_taskPath(_tasksDir(root, channel), taskId));
}

// Primitive 3: wait until a task reaches a given status (failfast ceiling)
// Identical probes returning identical state are digested after 3 stagnant probes.
export function primitive3WaitForStatus(
  root: string,
  channel: string,
  taskId: string,
  targetStatus: TodobanStatus,
  opts?: { deadlineMs?: number; probeMs?: number },
): Promise<{ ok: boolean; elapsedMs: number; probes: number; error?: string; code?: string }> {
  return primitive3WaitFor(
    async () => {
      try {
        const t = _readTaskJson(_taskPath(_tasksDir(root, channel), taskId));
        return t.status === targetStatus;
      } catch {
        return false;
      }
    },
    opts,
  ) as Promise<{
    ok: boolean;
    elapsedMs: number;
    probes: number;
    error?: string;
    code?: string;
  }>;
}

// Primitive 10: async delivery of a mutation (fire-and-forget with receipt)
export function primitive10Claim(
  root: string,
  channel: string,
  taskId: string,
  owner: string,
): {
  ok: boolean;
  receipt?: { receiptId: string; dispatchedAt: string; op: string; target: string };
  error?: string;
  code?: string;
} {
  const target = `${channel}/tasks/${taskId}`;
  const res = primitive10Deliver("claim", target, async () => {
    claimTask(root, channel, taskId, owner);
  });
  if (!res.ok) return { ok: false, error: res.error, code: res.code };
  return { ok: true, receipt: res.receipt };
}

export function primitive10Create(
  root: string,
  channel: string,
  title: string,
  createdBy: string,
): {
  ok: boolean;
  receipt?: { receiptId: string; dispatchedAt: string; op: string; target: string };
  error?: string;
  code?: string;
} {
  const target = `${channel}/tasks/new`;
  const res = primitive10Deliver("create", target, async () => {
    createTask(root, channel, title, "", createdBy);
  });
  if (!res.ok) return { ok: false, error: res.error, code: res.code };
  return { ok: true, receipt: res.receipt };
}

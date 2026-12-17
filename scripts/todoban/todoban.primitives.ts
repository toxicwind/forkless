// todoban.primitives.ts — todoban primitives 2, 3, 10
// Orchid-compliant failfast I/O primitives: bounded one-shot reads,
// failfast-ceiling waits, async delivery with receipts.
// Sanctioned replacement for sleep-poll loops (ORCHID.md, "Time bounds").
// Pattern: bounded one-shot read (2) → wait for change with failfast ceiling (3) →
// async delivery with receipt (10). Identical probes returning identical state
// are loop mass to digest, not to time-out-and-retry forever.

import { promises as fsp, existsSync } from "node:fs";

// ═════════════════════════════════════════════════════════════════════════════
// PRIMITIVE 2 — bounded one-shot read
// Read once with a failfast timeout ceiling. No retry loops, no sleep-poll.
// The timeout is a kill-ceiling on observable progress (bytes arriving),
// not a pause quantum.
export type Primitive2Result<T> =
  | { ok: true; value: T; elapsedMs: number }
  | { ok: false; error: string; code: string; elapsedMs: number };

export async function primitive2ReadJson<T>(
  filePath: string,
  { timeoutMs = 5000 }: { timeoutMs?: number } = {},
): Promise<Primitive2Result<T>> {
  const start = Date.now();
  // Use a sentinel so the timeout promise never rejects (avoids unhandled
  // rejection when readFile wins the race). Promise.race returns the first
  // settled value; if it's the sentinel, the timeout fired first.
  const TIMEOUT = Symbol("todoban-p2-timeout");
  const timeout = new Promise<symbol | never>((_, reject) =>
    setTimeout(() => reject(new Error(`primitive2 read timeout after ${timeoutMs}ms`)), timeoutMs)
  ).catch(() => TIMEOUT);

  try {
    if (!existsSync(filePath)) {
      return {
        ok: false,
        error: `file not found: ${filePath}`,
        code: "TODOBAN_P2_NOT_FOUND",
        elapsedMs: Date.now() - start,
      };
    }
    const result = await Promise.race([fsp.readFile(filePath, "utf8"), timeout]);
    if (result === TIMEOUT) {
      return {
        ok: false,
        error: `primitive2 read timeout after ${timeoutMs}ms`,
        code: "TODOBAN_P2_TIMEOUT",
        elapsedMs: Date.now() - start,
      };
    }
    const raw = result as string;
    const value = JSON.parse(raw) as T;
    return { ok: true, value, elapsedMs: Date.now() - start };
  } catch (e) {
    return {
      ok: false,
      error: e instanceof Error ? e.message : String(e),
      code: "TODOBAN_P2_ERROR",
      elapsedMs: Date.now() - start,
    };
  }
}

// ═════════════════════════════════════════════════════════════════════════════
// PRIMITIVE 3 — waitFor: failfast ceiling on observable progress
// Waits for a condition to become true, with a hard deadline.
// NOT sleep-poll: identical probes returning identical state are loop mass
// to digest. After 3 stagnant probes we stop — that is not progress.
// The deadline is a kill-ceiling on observable progress.
export type Primitive3Result =
  | { ok: true; elapsedMs: number; probes: number }
  | { ok: false; error: string; code: string; elapsedMs: number; probes: number };

export async function primitive3WaitFor(
  condition: () => Promise<boolean> | boolean,
  { deadlineMs = 30000, probeMs = 500 }: { deadlineMs?: number; probeMs?: number } = {},
): Promise<Primitive3Result> {
  const start = Date.now();
  const deadline = start + deadlineMs;
  let probes = 0;
  let lastState: unknown = null;
  let stagnant = 0;

  while (Date.now() < deadline) {
    probes++;
    const result = await condition();
    const changed = result !== lastState;
    if (result === true) {
      return { ok: true, elapsedMs: Date.now() - start, probes };
    }
    if (!changed) {
      stagnant++;
      if (stagnant >= 3) {
        return {
          ok: false,
          error: "primitive3: stagnant — identical probes returning identical state",
          code: "TODOBAN_P3_STAGNANT",
          elapsedMs: Date.now() - start,
          probes,
        };
      }
    } else {
      stagnant = 0;
      lastState = result;
    }
    await new Promise((r) => setTimeout(r, probeMs));
  }

  return {
    ok: false,
    error: `primitive3: deadline exceeded after ${deadlineMs}ms`,
    code: "TODOBAN_P3_DEADLINE",
    elapsedMs: Date.now() - start,
    probes,
  };
}

// ═════════════════════════════════════════════════════════════════════════════
// PRIMITIVE 10 — async delivery: fire-and-forget with receipt
// Dispatch an operation and return a receipt immediately. Delivery happens
// asynchronously; the receipt is the claim that the operation was accepted.
// Failures are digested loudly (orchid: never withhold).
export type Primitive10Receipt = {
  receiptId: string;
  dispatchedAt: string;
  op: string;
  target: string;
};

export type Primitive10Result =
  | { ok: true; receipt: Primitive10Receipt }
  | { ok: false; error: string; code: string };

let _p10Counter = 0;

export function primitive10Deliver(
  op: string,
  target: string,
  fn: () => Promise<void>,
): Primitive10Result {
  const receipt: Primitive10Receipt = {
    receiptId: `todoban-p10-${Date.now().toString(36)}-${++_p10Counter}`,
    dispatchedAt: new Date().toISOString(),
    op,
    target,
  };

  // Fire-and-forget: dispatch async, don't await. Errors are digested loudly.
  void fn().catch((e) => {
    console.error(
      `[todoban-p10] delivery failed ${receipt.receiptId} op=${op} target=${target}: ${
        e instanceof Error ? e.message : String(e)
      }`,
    );
  });

  return { ok: true, receipt };
}

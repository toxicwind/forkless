import { describe, expect, test } from "bun:test";
import { hasPathCollision, rankAnomalousBm25, tokenizeOddity } from "./anomalous-bm25.ts";

describe("anomalous-bm25", () => {
  test("preserves MSYS, Cygwin, Windows, and flag tokens", () => {
    const toks = tokenizeOddity("cd /c/dev/forkless && C:\\dev\\a.ts --hard error");
    expect(toks).toContain("/c/dev/forkless");
    expect(toks).toContain("c:\\dev\\a.ts");
    expect(toks).toContain("--hard");
  });

  test("detects mixed MSYS/Windows path collisions", () => {
    expect(hasPathCollision("cd /c/dev/forkless && edit C:\\dev\\forkless\\a.ts")).toBe(true);
    expect(hasPathCollision("cd /home/user/workspace && ls")).toBe(false);
  });

  test("promotes anomalous error/path-collision turn above repetitive benign turn", () => {
    const hits = rankAnomalousBm25(
      [
        {
          id: "benign",
          text: "forkless error error error status check running ok normal output steady state",
          toolError: false,
          cacheHitRatio: 0.98,
        },
        {
          id: "anomaly",
          text: "forkless error cd /c/dev/forkless edit C:\\dev\\forkless\\scripts\\takeover-driver.ts",
          toolError: true,
          compactionAdjacent: true,
          cacheHitRatio: 0.25,
          reasoningTokens: 32768,
          outputTokens: 0,
        },
      ],
      ["forkless", "error"],
    );
    expect(hits[0].id).toBe("anomaly");
    expect(hits[0].flags).toContain("tool-error");
    expect(hits[0].flags).toContain("path-collision");
    expect(hits[0].flags).toContain("compaction-adjacent");
    expect(hits[0].flags).toContain("reasoning-exhaust");
    expect(hits[0].rankDelta).toBeGreaterThanOrEqual(0);
  });
});

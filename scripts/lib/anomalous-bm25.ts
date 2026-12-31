// anomalous-bm25.ts — Emergent / Anomalous BM25 (BM25-A) oddity ranker.
// Mutates Okapi BM25 away from topical relevance toward structural surprise:
//   1. Low-k1 saturation prevents repetitive boilerplate from dominating.
//   2. Bimodal length surprise |ln((dl+1)/(avgdl+1))| surfaces BOTH terse
//      crashes (0-token aborts) AND bloated dumps (160K+ context spikes).
//   3. Shannon byte-entropy deviation |H(D) - mu_H| / sd_H modulates IDF.
//   4. Harness-transition multiplier Phi(D) amplifies compaction-adjacent
//      turns, tool errors, cache misses, MSYS/Windows path collisions, and
//      reasoning-exhaustion stalls (reasoning >= 16k && output == 0).

export interface OddityDoc {
  id: string;
  text: string;
  toolError?: boolean;
  compactionAdjacent?: boolean;
  cacheHitRatio?: number;
  reasoningTokens?: number;
  outputTokens?: number;
}

export interface RankedHit {
  id: string;
  score: number;
  standardScore: number;
  rankDelta: number;
  flags: string[];
}

export interface Bm25AnomalyOptions {
  k1?: number;
  bAnom?: number;
  entropyWeight?: number;
  standardK1?: number;
  standardB?: number;
}

const TOKEN_RE =
  /\/(?:c|cygdrive)\/[a-z0-9_./-]+|[a-z]:\\[a-z0-9_.\\-]+|--[a-z-]+|[a-z_][a-z0-9_.-]{2,32}|<\/[a-z]+/gi;

export function tokenizeOddity(text: string): string[] {
  return (text.toLowerCase().match(TOKEN_RE) ?? []);
}

export function shannonByteEntropy(text: string): number {
  const sample = text.slice(0, 2000);
  if (!sample.length) return 0;
  const bytes = new TextEncoder().encode(sample);
  const counts = new Map<number, number>();
  for (const b of bytes) counts.set(b, (counts.get(b) ?? 0) + 1);
  let h = 0;
  const n = bytes.length;
  for (const c of counts.values()) {
    const p = c / n;
    h -= p * Math.log2(p);
  }
  return h;
}

export function hasPathCollision(text: string): boolean {
  const hasMsysOrCyg = /\/c\/(?:users|dev)|\/cygdrive\//i.test(text);
  const hasWin = /[a-zA-Z]:\\/.test(text);
  return hasMsysOrCyg && hasWin;
}

function idfRsj(nDocs: number, docFreq: number): number {
  return Math.log((nDocs - docFreq + 0.5) / (docFreq + 0.5) + 1.0);
}

/**
 * Ranks documents with both Standard Okapi BM25 and mutated BM25-A,
 * returning BM25-A sorted results with rankDelta = standardRank - anomRank.
 */
export function rankAnomalousBm25(
  docs: OddityDoc[],
  queryTerms: string[],
  opts: Bm25AnomalyOptions = {},
): RankedHit[] {
  const n = docs.length;
  if (n === 0) return [];

  const k1 = opts.k1 ?? 0.6;
  const bAnom = opts.bAnom ?? 0.35;
  const entropyWeight = opts.entropyWeight ?? 0.5;
  const stdK1 = opts.standardK1 ?? 1.5;
  const stdB = opts.standardB ?? 0.75;
  const qLower = queryTerms.map((t) => t.toLowerCase());

  const df = new Map<string, number>();
  const tfs: Map<string, number>[] = [];
  const lengths: number[] = [];
  const entropies: number[] = [];

  for (const d of docs) {
    const toks = tokenizeOddity(d.text);
    lengths.push(toks.length);
    entropies.push(shannonByteEntropy(d.text));
    const tf = new Map<string, number>();
    for (const t of toks) tf.set(t, (tf.get(t) ?? 0) + 1);
    tfs.push(tf);
    for (const t of tf.keys()) df.set(t, (df.get(t) ?? 0) + 1);
  }

  const avgdl = lengths.reduce((a, b) => a + b, 0) / n;
  const muEnt = entropies.reduce((a, b) => a + b, 0) / n;
  const varEnt = entropies.reduce((a, e) => a + (e - muEnt) ** 2, 0) / n;
  const sdEnt = Math.sqrt(varEnt) + 1e-9;

  const stdScores = docs.map((d, i) => {
    const tf = tfs[i];
    const dl = lengths[i];
    let s = 0;
    for (const t of qLower) {
      const f = tf.get(t) ?? 0;
      if (f === 0) continue;
      const idf = idfRsj(n, df.get(t) ?? 0);
      s += idf * ((f * (stdK1 + 1)) / (f + stdK1 * (1 - stdB + stdB * (dl / (avgdl + 1e-9)))));
    }
    return { id: d.id, score: s };
  });

  const stdOrder = [...stdScores].sort((a, b) => b.score - a.score);
  const stdRank = new Map<string, number>();
  stdOrder.forEach((row, idx) => stdRank.set(row.id, idx + 1));

  const anomRows = docs.map((d, i) => {
    const tf = tfs[i];
    const dl = lengths[i];
    const lenSurprise = 1 + bAnom * Math.abs(Math.log((dl + 1) / (avgdl + 1)));
    const entMod = 1 + entropyWeight * (Math.abs(entropies[i] - muEnt) / sdEnt);
    const cacheMiss = d.cacheHitRatio === undefined ? 0 : Math.max(0, 1 - d.cacheHitRatio);
    const pathCol = hasPathCollision(d.text);
    const reasExhaust = (d.reasoningTokens ?? 0) >= 16000 && (d.outputTokens ?? 0) === 0;

    const flags: string[] = [];
    if (d.compactionAdjacent) flags.push("compaction-adjacent");
    if (d.toolError) flags.push("tool-error");
    if (cacheMiss >= 0.3) flags.push("cache-miss");
    if (pathCol) flags.push("path-collision");
    if (reasExhaust) flags.push("reasoning-exhaust");

    const phi =
      1 +
      0.8 * (d.compactionAdjacent ? 1 : 0) +
      1.2 * (d.toolError ? 1 : 0) +
      0.7 * cacheMiss +
      1.5 * (pathCol ? 1 : 0) +
      0.9 * (reasExhaust ? 1 : 0);

    let base = 0;
    for (const t of qLower) {
      const f = tf.get(t) ?? 0;
      if (f === 0) continue;
      base += idfRsj(n, df.get(t) ?? 0) * ((f * (k1 + 1)) / (f + k1));
    }
    return {
      id: d.id,
      score: base * lenSurprise * entMod * phi,
      standardScore: stdScores[i].score,
      flags,
    };
  });

  anomRows.sort((a, b) => b.score - a.score);
  return anomRows.map((row, idx) => ({
    ...row,
    rankDelta: (stdRank.get(row.id) ?? idx + 1) - (idx + 1),
  }));
}

#!/usr/bin/env python3
"""depth-race: race 3 dynamic depth-cap strategies in-process (virtual admits).

Strategies (all plug governor.rs effective_cap):
  static   - hard_depth_cap() env-or-8 (baseline incumbent)
  aimd     - additive up on success streak, multiplicative down on deny/budget pressure
  pressure - cap scaled by bucket fill fraction (bucket_tokens/256)
  rep      - cap scaled by parent lineage image_rep sum (trusted lineages deeper)
Metrics per strategy over synthetic workload: admits, depth-denies, maxDepth reached,
mean cap. Workload deterministic seeded. Winner = highest admits at zero budget-denies
budget pressure aside; output JSON lines + verdict. No governor binary needed:
pure model of the admit gate (depth check only; pacemaker unchanged).
"""
import json, random, sys

HARD = 8
CEIL = 64

class Parent:
    __slots__ = ("depth", "rep")
    def __init__(self, depth=0, rep=0):
        self.depth = depth
        self.rep = rep

def run(strategy, workload, env_cap=HARD):
    parent = Parent()
    aimd_cap = float(env_cap)
    admits = denies = 0
    max_depth = 0
    cap_sum = 0
    for step in workload:
        kind = step["kind"]
        bucket_frac = step["bucket_frac"]
        if kind == "reset":
            parent = Parent()
            continue
        if kind == "fork":
            child = Parent(parent.depth + 1, parent.rep + step.get("rep_gain", 1))
            parent = child
            max_depth = max(max_depth, parent.depth)
            continue
        # admit attempt at child depth
        child_depth = parent.depth + 1
        if strategy == "static":
            cap = env_cap
        elif strategy == "aimd":
            cap = max(2, min(CEIL, int(aimd_cap)))
        elif strategy == "pressure":
            cap = max(2, min(CEIL, int(env_cap + round(24 * bucket_frac))))
        elif strategy == "rep":
            cap = max(2, min(CEIL, env_cap + parent.rep // 4))
        else:
            raise ValueError(strategy)
        cap_sum += cap
        if child_depth > cap:
            denies += 1
            if strategy == "aimd":
                aimd_cap = max(2.0, aimd_cap * 0.5)
        else:
            admits += 1
            if strategy == "aimd":
                aimd_cap = min(float(CEIL), aimd_cap + 0.25)
            parent = Parent(child_depth, parent.rep + step.get("rep_gain", 1))
            max_depth = max(max_depth, parent.depth)
    n = max(1, admits + denies)
    return {"strategy": strategy, "admits": admits, "denies": denies,
            "max_depth": max_depth, "mean_cap": round(cap_sum / n, 2)}

def main():
    rng = random.Random(42)
    workload = []
    for _ in range(4000):
        r = rng.random()
        if r < 0.04:
            workload.append({"kind": "reset", "bucket_frac": 1.0})
        elif r < 0.30:
            workload.append({"kind": "fork", "bucket_frac": rng.random(), "rep_gain": rng.choice([1, 1, 2])})
        else:
            workload.append({"kind": "admit", "bucket_frac": rng.choice([0.05, 0.25, 0.5, 0.9, 1.0]), "rep_gain": rng.choice([1, 2, 3])})
    results = [run(s, workload) for s in ("static", "aimd", "pressure", "rep")]
    for r in results:
        print(json.dumps(r))
    best = max(results, key=lambda r: (r["admits"] - 2 * r["denies"], r["max_depth"]))
    print(json.dumps({"winner": best["strategy"], "note": "env FORKLESS_DEPTH_STRATEGY=aimd|pressure|rep|static; default set after race"}))
    return 0

if __name__ == "__main__":
    sys.exit(main())

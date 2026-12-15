#!/usr/bin/env python3
"""HyperBuiltProof1: built kilo.exe V2 edit-visibility proof.

Reuses temp SKILLFOLIO_ROOT skillfolio-proof-701b4fbd, rewrites SKILL.md
with UNIQUE_MARKER_V2, runs the built binary `debug skill` with --pure
and without (fresh processes), receipts verdict. Run:
  python -u proof-v2.py > proof-v2-out.txt 2>&1
"""
import hashlib
import json
import os
import statistics
import subprocess
import sys
import time
from pathlib import Path

BIN = Path(r"C:/dev/kilo-build/packages/opencode/dist/@kilocode/cli-windows-x64/bin/kilo.exe")
EXPECTED_SHA = "88898d6f9c1a0c5659057ca55f949154bdaafb3e0d22c38a28d946ec1071a434"
TEMP_ROOT = Path(r"C:/Users/snackyslaptop/AppData/Local/Temp/kilo/skillfolio-proof-701b4fbd")
SKILL_DIR = TEMP_ROOT / "zz-skillfolio-proof-701b4fbd"
SKILL_MD = SKILL_DIR / "SKILL.md"
SKILL_NAME = "zz-skillfolio-proof-701b4fbd"
MARKER_V2 = "UNIQUE_MARKER_V2"
MARKER_V1 = "UNIQUE_MARKER_V1"
OUT_DIR = Path(r"C:/dev/forkless")
TIMEOUT = 300

V2_CONTENT = (
    "---\n"
    f"name: {SKILL_NAME}\n"
    f"description: {MARKER_V2} unique runtime proof\n"
    "---\n"
    "# Proof\n"
    f"{MARKER_V2}\n"
)


def sha256_file(p: Path) -> str:
    h = hashlib.sha256()
    with p.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def log(*a):
    print(*a, flush=True)


def main() -> int:
    log("=== HyperBuiltProof1 proof-v2 ===")
    log(f"binary: {BIN}")
    log(f"binary_exists: {BIN.exists()}")
    if not BIN.exists():
        log("VERDICT: FAIL binary missing")
        return 1
    st = BIN.stat()
    log(f"binary_size: {st.st_size}")
    log(f"binary_mtime: {st.st_mtime}")
    actual_sha = sha256_file(BIN)
    log(f"binary_sha256_actual: {actual_sha}")
    log(f"binary_sha256_brief_expected: {EXPECTED_SHA}")
    log(f"binary_sha_match_brief: {actual_sha == EXPECTED_SHA}")

    log(f"temp_root: {TEMP_ROOT} exists={TEMP_ROOT.exists()}")
    log(f"skill_md: {SKILL_MD} exists={SKILL_MD.exists()}")
    before = SKILL_MD.read_text(encoding="utf-8", errors="replace") if SKILL_MD.exists() else ""
    log(f"skill_before_contains_V2: {MARKER_V2 in before}")
    log(f"skill_before_contains_V1: {MARKER_V1 in before}")
    log("--- skill_before ---")
    log(before.rstrip())
    log("--- end skill_before ---")

    SKILL_DIR.mkdir(parents=True, exist_ok=True)
    SKILL_MD.write_text(V2_CONTENT, encoding="utf-8", newline="\n")
    with SKILL_MD.open("r+b") as f:
        f.flush()
        os.fsync(f.fileno())
    after = SKILL_MD.read_text(encoding="utf-8")
    sst = SKILL_MD.stat()
    log(f"skill_after_contains_V2: {MARKER_V2 in after}")
    log(f"skill_after_size: {sst.st_size} mtime: {sst.st_mtime}")
    log(f"skill_after_sha256: {hashlib.sha256(after.encode()).hexdigest()}")
    log("--- skill_after ---")
    log(after.rstrip())
    log("--- end skill_after ---")

    env = dict(os.environ)
    env["SKILLFOLIO_ROOT"] = str(TEMP_ROOT).replace("\\", "/")
    log(f"SKILLFOLIO_ROOT={env['SKILLFOLIO_ROOT']}")

    legs = [
        ("pure", [str(BIN), "--pure", "debug", "skill"]),
        ("nopure", [str(BIN), "debug", "skill"]),
    ]
    results = {}
    for label, cmd in legs:
        log(f"=== LEG {label} ===")
        log(f"argv: {cmd}")
        t0 = time.perf_counter()
        try:
            proc = subprocess.run(
                cmd,
                cwd=str(TEMP_ROOT),
                env=env,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                timeout=TIMEOUT,
            )
            out = proc.stdout.decode("utf-8", errors="replace")
            err = proc.stderr.decode("utf-8", errors="replace")
            rc = proc.returncode
        except subprocess.TimeoutExpired as e:
            out = (e.stdout or b"").decode("utf-8", errors="replace")
            err = (e.stderr or b"").decode("utf-8", errors="replace")
            rc = f"TIMEOUT>{TIMEOUT}s"
        ms = (time.perf_counter() - t0) * 1000
        log(f"leg={label} exit={rc} elapsed_ms={ms:.1f}")
        log(f"leg={label} stdout_bytes={len(out.encode('utf-8', errors='replace'))} sha256={hashlib.sha256(out.encode('utf-8', errors='replace')).hexdigest()}")
        log(f"leg={label} stderr_bytes={len(err.encode('utf-8', errors='replace'))}")
        if err.strip():
            log(f"--- leg {label} stderr (first 4000) ---")
            log(err[:4000].rstrip())
            log(f"--- end leg {label} stderr ---")
        raw_path = OUT_DIR / f"proof-v2-leg-{label}.txt"
        raw_path.write_text(
            f"argv: {cmd}\nexit: {rc}\nelapsed_ms: {ms:.1f}\n--- stdout ---\n{out}\n--- stderr ---\n{err}\n",
            encoding="utf-8",
        )
        log(f"leg={label} raw_file: {raw_path}")

        found_name = SKILL_NAME in out
        found_v2 = MARKER_V2 in out
        found_v1 = MARKER_V1 in out
        log(f"leg={label} found_skill_name: {found_name}")
        log(f"leg={label} found_V2_marker: {found_v2}")
        log(f"leg={label} found_V1_marker: {found_v1}")

        entry = None
        try:
            parsed = json.loads(out)
            if isinstance(parsed, list):
                for item in parsed:
                    if isinstance(item, dict) and item.get("name") == SKILL_NAME:
                        entry = item
                        break
                log(f"leg={label} parsed_json_list_len: {len(parsed)}")
            else:
                log(f"leg={label} parsed_json_type: {type(parsed).__name__}")
        except Exception as ex:
            log(f"leg={label} json_parse_failed: {ex!r}")
        if entry is not None:
            log(f"--- leg {label} matching entry ---")
            log(json.dumps(entry, indent=2)[:8000])
            log(f"--- end leg {label} matching entry ---")
            blob = json.dumps(entry)
            entry_v2 = MARKER_V2 in blob
            entry_v1 = MARKER_V1 in blob
        else:
            entry_v2 = False
            entry_v1 = False
        log(f"leg={label} entry_contains_V2: {entry_v2}")
        log(f"leg={label} entry_contains_V1: {entry_v1}")
        ok = bool(rc == 0 and found_name and found_v2 and entry_v2 and not entry_v1)
        results[label] = ok
        log(f"leg={label} PASS: {ok}")

    log("=== loader-path finding (source, receipted pre-proof) ===")
    log("debug skill handler: packages/opencode/src/cli/cmd/debug/skill.ts imports Skill from ../../../skill (V1 loader)")
    log("V1 loader: packages/opencode/src/skill/index.ts:308-315 scans SKILLFOLIO_ROOT with SKILL_PATTERN=**/SKILL.md; no fingerprint cache in V1 loader; discovery is per-process InstanceState (index.ts:358-378)")
    log("core V2 loader: packages/core/src/skill.ts:81-156 fingerprint=path+mtimeMs+size, in-process Map cache, reloads on fingerprint change; NOT exercised by debug skill")

    all_ok = all(results.values()) and len(results) == 2
    log(f"RESULTS: {results}")
    log(f"VERDICT: {'PASS' if all_ok else 'FAIL'}")
    return 0 if all_ok else 2


if __name__ == "__main__":
    sys.exit(main())

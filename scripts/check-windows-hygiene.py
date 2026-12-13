#!/usr/bin/env python3
"""Windows hygiene gate in the forkless substrate (2026-12-13).

Line endings are only the first Windows oddity. This gate audits TRACKED
files (git ls-files) for the whole family that breaks Linux-mimicry or
Windows execution:

  1. CRLF in ANY text file incl. .bat/.cmd (LF is canonical everywhere;
     modern cmd.exe parses LF batches fine — live-tested 2026-12-13
     blocks/labels/goto. CRLF is typewriter heritage, not a requirement).
  2. (retired) Bat-LF was flagged 13:xx same day on the old "cmd needs
     CRLF" belief; disproven by live test, rule removed.
  3. Reserved device names (CON/PRN/AUX/NUL/COM1-9/LPT1-9, any ext).
  4. Trailing dot/space in file names (Win32 strips them silently).
  5. Colon in file names (ADS stream separator on Windows).
  6. Case collisions (paths equal under .lower() — breaks Linux CI).
  7. Paths > 240 chars (MAX_PATH margin for build tooling).

Byte-pinned goldens (.gitattributes -text dirs: tests/regression/
{golden,snapshots,corpus}, tests/gnu-compat/upstream-rights/*.right)
are skipped for the CRLF rule only — their bytes are fixtures.

Usage: check-windows-hygiene.py [--self-test] [repo-root]
Exit 1 on any violation.
"""
import os
import subprocess
import sys
import tempfile

BINARY_EXT = {
    ".png", ".jpg", ".jpeg", ".gif", ".webp", ".ico", ".pdf", ".zip",
    ".gz", ".tgz", ".bz2", ".xz", ".7z", ".rar", ".woff", ".woff2",
    ".ttf", ".otf", ".eot", ".mp3", ".mp4", ".wav", ".ogg", ".bin",
    ".exe", ".dll", ".so", ".dylib", ".node", ".wasm", ".dat", ".db",
    ".sqlite",
}
RESERVED = {"con", "prn", "aux", "nul"} | {f"com{i}" for i in range(1, 10)} | {f"lpt{i}" for i in range(1, 10)}
PINNED_PREFIXES = (
    "tests/regression/golden/",
    "tests/regression/snapshots/",
    "tests/regression/corpus/",
    "tests/gnu-compat/upstream-rights/",
)
FIXTURE_MARKERS = ("fixtures",)
# Vendored upstream launchers whose blobs are byte-pinned CRLF by their
# authors (Gradle wrapper). Exempt by exact path, LF rule still applies
# to everything authored here.
VENDORED_PINNED = ("gradlew.bat", "gradlew")


def is_fixture(path_posix):
    parts = path_posix.split("/")
    return any(m in parts for m in FIXTURE_MARKERS)


def audit(root, files):
    """files: posix relpaths (tracked). Returns (violations, counts)."""
    violations = []
    counts = {"crlf": 0, "bat_lf": 0, "reserved": 0, "trailing": 0,
              "colon": 0, "collision": 0, "longpath": 0}
    seen_lower = {}
    for rel in files:
        low = rel.lower()
        if low in seen_lower and seen_lower[low] != rel:
            violations.append(f"case-collision: {seen_lower[low]} vs {rel}")
            counts["collision"] += 1
        seen_lower[low] = rel
        base = rel.split("/")[-1]
        stem = base.split(".")[0].lower()
        if stem in RESERVED:
            violations.append(f"reserved-name: {rel}")
            counts["reserved"] += 1
        if base != base.strip() or base.endswith(".") or base.endswith(" "):
            violations.append(f"trailing-dot-space: {rel}")
            counts["trailing"] += 1
        if ":" in base:
            violations.append(f"colon-in-name: {rel}")
            counts["colon"] += 1
        if len(rel) > 240:
            violations.append(f"long-path[{len(rel)}]: {rel}")
            counts["longpath"] += 1
        ext = os.path.splitext(rel)[1].lower()
        path = os.path.join(root, rel.replace("/", os.sep))
        try:
            with open(path, "rb") as fh:
                data = fh.read()
        except OSError:
            continue
        if b"\x00" in data:
            continue
        if base in VENDORED_PINNED:
            continue
        if ext in (".bat", ".cmd"):
            # LF everywhere incl. batch (live-tested): CRLF still violates.
            if b"\r\n" in data and not is_fixture(rel):
                violations.append(f"crlf: {rel}")
                counts["crlf"] += 1
            continue
        if ext in BINARY_EXT:
            continue
        if rel.startswith(PINNED_PREFIXES):
            continue
        if b"\r\n" in data:
            violations.append(f"crlf: {rel}")
            counts["crlf"] += 1
    return violations, counts


def tracked_files(root):
    r = subprocess.run(["git", "-C", root, "ls-files", "-z"], capture_output=True, timeout=120)
    if r.returncode != 0:
        raise RuntimeError(f"git ls-files failed in {root}: {r.stderr[:300]!r}")
    return [x.decode("utf-8", "replace") for x in r.stdout.split(b"\x00") if x]


def self_test():
    with tempfile.TemporaryDirectory(prefix="winhyg-") as td:
        def w(rel, data):
            p = os.path.join(td, rel.replace("/", os.sep))
            os.makedirs(os.path.dirname(p), exist_ok=True)
            with open(p, "wb") as fh:
                fh.write(data)
        w("clean.rs", b"fn main() {}\n")
        w("bad.rs", b"fn main() {}\r\n")
        w("launch.cmd", b"@echo off\necho hi\n")
        w("good.cmd", b"@echo off\necho hi\n")
        w("CON.txt", b"x\n")
        w("trailing.", b"x\n")
        w("Code.rs", b"x\n")
        w("code.rs", b"y\n")
        w("fixtures/min.cmd", b"@echo off\necho fixture\n")
        w("tests/regression/golden/pinned.rs", b"pinned\r\n")
        files = ["clean.rs", "bad.rs", "launch.cmd", "good.cmd", "CON.txt",
                 "trailing.", "Code.rs", "code.rs", "fixtures/min.cmd",
                 "tests/regression/golden/pinned.rs"]
        v, c = audit(td, files)
        expect = ["crlf: bad.rs",
                  "reserved-name: CON.txt", "trailing-dot-space: trailing."]
        ok = all(any(e in x for x in v) for e in expect)
        ok = ok and c["collision"] == 1 and c["bat_lf"] == 0
        ok = ok and not any("pinned" in x or "fixtures/min" in x for x in v)
        print(f"self-test {'PASS' if ok else 'FAIL'} counts={c} violations={v}")
        return 0 if ok else 1


def main(argv):
    if "--self-test" in argv:
        return self_test()
    root = os.path.abspath(argv[0]) if argv else os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    files = tracked_files(root)
    violations, counts = audit(root, files)
    for v in violations:
        print(v)
    print(f"check-windows-hygiene: {len(violations)} violation(s) {counts} ({len(files)} tracked, root={root})")
    return 1 if violations else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

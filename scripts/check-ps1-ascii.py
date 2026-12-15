#!/usr/bin/env python3
"""check-ps1-ascii.py — TB-100 lint gate: .ps1 files must be pure ASCII.

Windows PowerShell 5.1 reads BOM-less UTF-8 .ps1 files as the legacy
ANSI codepage; any non-ASCII byte (em dash receipted 2026-12-15 in
scripts/deploy-forkless.ps1) corrupts parsing with misleading errors
far from the cause. Gate: every .ps1 under the repo roots must decode
as ASCII; failures list file:line:col + codepoint.

Usage: python3 scripts/check-ps1-ascii.py [root...]
Exit: 0 clean, 1 violations, 2 usage/tooling error.
"""
import pathlib
import sys


def main() -> int:
    roots = [pathlib.Path(a) for a in sys.argv[1:]] or [pathlib.Path("scripts")]
    bad = 0
    for root in roots:
        if not root.exists():
            print(f"check-ps1-ascii: root missing: {root}")
            return 2
        for p in sorted(root.rglob("*.ps1")):
            if ".git" in p.parts or "target" in p.parts:
                continue
            data = p.read_bytes()
            for i, b in enumerate(data):
                if b > 127:
                    line = data.count(b"\n", 0, i) + 1
                    col = i - data.rfind(b"\n", 0, i)
                    print(f"{p}:{line}:{col} non-ascii byte 0x{b:02x} (U+{b:04X} sequence start)")
                    bad += 1
                    break
    if bad:
        print(f"check-ps1-ascii: FAIL {bad} file(s) with non-ASCII bytes")
        return 1
    print("check-ps1-ascii: OK all .ps1 pure ASCII")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

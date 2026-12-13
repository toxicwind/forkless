#!/usr/bin/env python3
"""CRLF gate in the forkless substrate (not git).

Rationale (2026-12-13): line-ending correctness was being enforced by
git attributes + opt-in lint in the kilo repo. That is the wrong layer:
forkless is the agent execution substrate deprecating lock-based git
workflows, so the gate lives here with the other scripts/check-* gates
(check-rustfmt.py, check-utf8-boundary-hygiene.sh).

Walks the tree (skips .git, node_modules, vendor, dist, target, build,
out, .next/.nuxt, .turbo, .worktrees/.wt/.omp, .gradle) for CRLF in
text files. Binary sniff: NUL byte. Extension denylist mirrors the
kilo crlf-fix policy (.bat/.cmd legitimately require CRLF).

Usage:
  check-crlf.py [--write] [root]   # root defaults to repo root (parent of scripts/)
Exit 1 if any CRLF found (check mode); --write rewrites CRLF->LF in place.
"""
import os
import sys

BINARY_EXT = {
    ".png", ".jpg", ".jpeg", ".gif", ".webp", ".ico", ".pdf", ".zip",
    ".gz", ".tgz", ".bz2", ".xz", ".7z", ".rar", ".woff", ".woff2",
    ".ttf", ".otf", ".eot", ".mp3", ".mp4", ".wav", ".ogg", ".bin",
    ".exe", ".dll", ".so", ".dylib", ".node", ".wasm", ".dat", ".db",
    ".sqlite", ".bat", ".cmd",
}
SKIP_DIRS = {
    ".git", "node_modules", "vendor", "dist", "target", "build", "out",
    ".next", ".nuxt", ".turbo", ".worktrees", ".wt", ".omp", ".gradle",
}


def find_crlf(root):
    dirty = []
    scanned = 0
    for dirpath, dirs, files in os.walk(root):
        dirs[:] = [d for d in dirs if d not in SKIP_DIRS and not d.startswith("bazel-")]
        for name in files:
            scanned += 1
            ext = os.path.splitext(name)[1].lower()
            if ext in BINARY_EXT:
                continue
            path = os.path.join(dirpath, name)
            try:
                with open(path, "rb") as fh:
                    buf = fh.read()
            except OSError:
                continue
            if b"\x00" in buf:
                continue
            if b"\r\n" in buf:
                dirty.append(path)
    return dirty, scanned


def main(argv):
    write = "--write" in argv
    args = [a for a in argv if a != "--write"]
    root = args[0] if args else os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    root = os.path.abspath(root)
    dirty, scanned = find_crlf(root)
    for path in dirty:
        rel = os.path.relpath(path, root)
        print(f"CRLF {rel}")
        if write:
            with open(path, "rb") as fh:
                data = fh.read()
            with open(path, "wb") as fh:
                fh.write(data.replace(b"\r\n", b"\n"))
    print(f"check-crlf: {len(dirty)} file(s) with CRLF{' rewritten' if write else ''} ({scanned} scanned, root={root})")
    return 1 if (dirty and not write) else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

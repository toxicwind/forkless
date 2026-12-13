# Doctor cells honest — task requirements

## 1. As Is
`doctor` (forkless builtin) reports 3 FAIL cells that are probe defects, not face defects:
- `timeout.help.stdout` asserts legacy "Usage: timeout" prefix; faces now emit FaceSpec-generated help ("timeout — ... Examples:").
- `head.help.face` asserts "--lines"; generated help lists examples instead.
- `shape.redirect` probe writes to a relative path that does not resolve under `-c` cwd semantics.
Serena: bins present (serena.exe etc.) but no Serena MCP tools registered in this session (manifest has serena http :39300) — continuing without activation, noted per skill step 1.

## 2. To Be
Doctor probes assert the generated-help contract (Examples present, face name present) for every face, and the redirect probe uses an absolute temp path. All 32 cells PASS on a healthy binary; a genuinely broken face still FAILs by name.

## 3. Requirements
R1. timeout.help.stdout passes when `timeout --help` stdout contains generated Examples.
R2. head.help.face passes when `head --help` stdout contains generated Examples + example line.
R3. shape.redirect passes with absolute temp path; file content asserted non-empty via wc.
R4. No other doctor cell behavior changes.

## 4. Acceptance Criteria
- AC1: `doctor` exits 0, "32 cells, all hold" (counts may grow if probes added).
- AC2: Deliberately breaking a face (revert check) still FAILs that cell by name (spot-check timeout).

## 5. Testing Plan (TDD)
Red first: run current doctor, capture the 3 FAIL lines as the failing test.
Green: fix probes only (no face behavior change). Re-run doctor.
Regression: `cargo test --lib doctor face_spec` + lsblk/head/timeout unit suites.

## 6. Implementation Plan
1. Fix timeout.help.stdout assertion string (doctor.rs).
2. Fix head.help.face assertion string.
3. Fix shape.redirect probe to absolute temp path.
Each step: rebuild debug, run doctor probe cell, confirm PASS. Then full doctor + unit tests. Commit scoped.

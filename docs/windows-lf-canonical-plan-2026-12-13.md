# Windows LF-canonical plan — 2026-12-13

Author: ember (ember pack), root session. Status: design + audit; no code
changes in this document. Companion artifacts (whole, unsliced):
`~/AppData/Local/Temp/kilo/forkplan-20261213/` (census, probes, papers).

One-line thesis: **CRLF is a 1960s typewriter artifact (CR = carriage
home, LF = paper advance; the pair existed so the heavy carriage had time
to travel). Unix dropped to LF-only by 1970. Windows kept CRLF via
CP/M/MS-DOS backward compatibility. Forkless is a GNU-bash-shaped engine:
its canonical line ending is LF (`\n`) on every platform. Windows is an
I/O boundary that *translates*, never a second dialect the engine thinks
in.** The repo already knows this for files (`.gitattributes` pins
`eol=lf` for `*.sh/*.rs/*.py`, `eol=crlf` only for `*.bat/*.cmd` where
cmd.exe labels genuinely require it, lines 7-15, 32-34). This plan extends
the same doctrine from *files on disk* to *streams in memory*.

---

## 1. What the engine does today (audit, W1)

Every site below was read whole this session. Classification:
**CODE-line** = script/control lines (tolerance is a product decision,
currently `cfg!(windows)`-gated); **DATA-line** = bytes the user/script
produced (GNU keeps verbatim; stripping is a fidelity bug unless the
producer is a Windows-native text-mode tool); **PROTOCOL** = wire formats
that legitimately *are* CRLF (DAP headers, console control).

| # | Site | Class | Current rule | Verdict |
|---|---|---|---|---|
| 1 | `lexer/mod.rs:1538-1542` logical-line feed | CODE | Windows: strip one trailing `\r` per physical line (niubash#106); unix: keep as word data (rubash#140, GNU `parse.y` has no CR branch) | Keep as *ingestion translator*; name it, don't sprinkle `cfg!` |
| 2 | `lexer/mod.rs:1261-1267` heredoc delimiter compare | CODE | Windows: strip single trailing CR for comparison only; body verbatim (AF fix `689f8c36`, GNU `make_cmd.c:512,602,622`) | Correct shape already: compare-form vs body-form split. Generalize the helper, keep semantics |
| 3 | `lexer/mod.rs:2817` line-continuation probe | CODE | strip `\n` then `\r` before checking trailing `\` | Ingestion translator; fold into canonical helper |
| 4 | `lexer/quotes.rs:1562,3235` `\<CRLF>` elision in `$'…'`/quotes | CODE | `\`+CRLF elides like `\`+LF | Correct; helper-owned |
| 5 | `command_prepare.rs:7558,8004` backtick spans | CODE | `\<newline>`/`\<CRLF>` elision | Correct; helper-owned |
| 6 | `command_subst_helpers.rs:583-605` capture trim | DATA | Strip trailing `\n`s; Windows also strips preceding `\r` (niubash#120, mirrors GNU `__MSYS__` branch `subst.c:6788-6797`) | **Known intentional divergence, test-pinned** (`subst_cr_before_lf_platform_contract`). Producer-aware refinement is slice W6's question |
| 7 | `read_helpers.rs:2042-2059` `trim_read_input_literal` | DATA | Windows: `trim_end_matches('\r')` after split + permissive lone-CR pop (wave-2); unix: delimiter only (GNU `read.def`: `printf 'a\r\n' \| read x` → `a\r`) | **Known divergence, documented in-code** (cr-816 NIT-2: CRLF pipe NOT byte-GNU, `${#x}` 5 vs 6). The permissive pop exists because pipe readers don't report "delimiter was preceded by CR" — fix is to carry that fact, then pop becomes exact |
| 8 | `read_helpers.rs:1866-1870` console CR→LF translation | CODE (console) | One-char reads: CR unit becomes LF (ConPTY delivers VK_RETURN as CR in every mode) | Correct boundary translator; keep, name it |
| 9 | `mapfile_helpers.rs:200` | DATA | Comment: mapfile preserves CRs from CRLF files (generic path differs) | Audit confirms DATA-verbatim intent; W6 probe seals it |
| 10 | `substitution_metadata.rs:177-179` readback | DATA | Delegates to #6 (`trim_capture_terminator_bytes`) | Inherits #6 verdict |
| 11 | `builtins/complete.rs:2715,2728` completion lines | CODE | trim trailing `\r` | Ingestion; helper-owned |
| 12 | `expand/tilde/tilde.rs:370` `~user` lookup lines | CODE | strip trailing `\r` | Ingestion; helper-owned |
| 13 | `debugger/dap.rs:174,235` + tests | PROTOCOL | DAP headers are CRLF by spec (`Content-Length: N\r\n\r\n`) | **Keep CRLF.** Protocol bytes are not line endings. Same for any HTTP-ish surface |
| 14 | `console_readline.rs:40-41,166,170` | CODE (console) | VK_RETURN → `\r` char; cursor-home emits `\r` | Terminal control, not text lines; keep |
| 15 | `lexer/heredoc.rs:171`, `command_input_scope.rs:3163-3168` | CODE | `\r` peek in delimiter/blank checks | Ingestion; helper-owned |
| 16 | `script_driver.rs:7234` raw-mode CRLF note | CODE | Raw console mode turns NL translation off; CRLF arrives raw (`\r\n` = CR data + LF) | Boundary fact for W3: console-out translator must not double-translate |
| 17 | Lexer whitespace sets (`scanner.rs`, `skip.rs`, `classification.rs`, ~20 sites): `' ' \| '\t' \| '\n' \| '\r'` | CODE | CR treated as blank/IFS-ish separator in scanner contexts | **Mixed**: in *script tokenization* CR-as-blank is the #106 tolerance by another name (keep, helper-owned); in *data contexts* (case patterns, `read` IFS) CR-as-blank silently eats data — W6 must split these two uses |

**Net audit verdict:** the engine already thinks LF-canonical in the
right places (heredoc body verbatim #2, DATA intent #9) and compensates
for Windows-native text-mode producers in exactly three places (#6
capture, #7 read, #1 code lines). The debt is not *policy* — policy is
mostly right and test-pinned — it is *shape*: the same
`cfg!(windows)` + `strip_suffix('\r')` incantation re-implemented at
~8 sites with subtly different populations (single-CR strip vs
trim-all vs pop-loop), plus #17's blank-set conflation. W6 unifies shape;
policy changes need GNU citations per site, not adjectives.

---

## 2. Windows-vs-GNU oddity inventory (W2) — beyond CRLF

Each row: the oddity, why Windows-native tools trip it, the forkless
current posture (evidence), and the canonical rule this plan proposes.
[INFERENCE] marks rows whose current-posture cell needs a W4 probe to
confirm; nothing here is guessed into code.

| # | Oddity | Mechanism | Current posture | Canonical rule |
|---|---|---|---|---|
| O1 | Path separators `/` vs `\` | Win32 accepts both; MSYS-style `/c/...` is not a Win32 path | Extensive translation layer exists (`shell_path_to_windows`, `/mnt/X`, `/cygdrive/X` argv translation shipped `0f1cbc7d`); sill `argv-drive-path-existing` PASS | Internal paths canonical POSIX-style; translate at native-child argv boundary only; existence-gated (never translate what doesn't exist — a literal `/cygdrive/nosuch` stays literal) |
| O2 | Drive letters + UNC + `\\?\` long paths | `C:rel` is drive-relative, `\\?\` disables parsing, UNC `\\host\share` | Partially handled in path layer [INFERENCE: UNC/long-path edge coverage unknown] | Probe matrix in W4; rule: internal form never carries a drive; drive-relative forms are data, preserved verbatim unless existence-gated translation proves a native target |
| O3 | Argv quoting (`CommandLineToArgvW` rules) | Naive `"` joining breaks args with spaces/quotes/backslash-before-quote; `cmd.exe` adds `%VAR%` expansion + metachars | `push_external_args` exists; sill quoting family largely green | One quoting owner (already `path.rs`); probe: args ending in backslash, embedded quotes, `%`, `^`, `&` round-trip through a native echo-argv child |
| O4 | PATHEXT + extensionless scripts | Windows `CreateProcess` needs real images; `.sh`/extensionless scripts can't exec directly | Shell-wrap path (`shell_wrapped_command`, governor ShellWrap leases) | Script-exec is a *translation boundary*: wrap under forkless itself with governor lease; never fall through to cmd.exe auto-exec |
| O5 | Shebang absence at OS level | Kernel `#\!` doesn't exist on Windows; `#!/bin/sh` is inert text | ENOEXEC mailbox + in-process re-entry (governor EnoexecReentry leases) | Same as O4: forkless *is* the shebang interpreter; cap re-entry by lease, not by env depth |
| O6 | Signals & job control | No POSIX signals; fake via TerminateProcess/GenerateConsoleCtrlEvent; process groups ≠ pgrps | Signal mailbox (`%LOCALAPPDATA%\rubash-signals`), job-control emulation exists | Canonical rule: signals are *messages with provenance* (mailbox), never OS-signal cosplay; kill grammar = handle-first only (2026-12-13 incident rule) |
| O7 | Environment variable case-insensitivity | `Path` == `PATH` == `path`; duplicates differ | [INFERENCE] env composition preserves case-sensitive map | Canonical store case-insensitive on Windows with last-write-wins + original-case emission for native children; probe `export Foo=1; echo $FOO` |
| O8 | Text-mode stdio translation (`_setmode`, CRT `\n`→`\r\n`) | Native tools emit CRLF; pipes are binary but producers translate | Compensated at capture/read (#6/#7) — the *only* principled CRLF debt | Producer-aware boundary: compensation belongs to *native-child output ingestion*, tagged by producer class at spawn (native vs forkless-child), not a blanket `cfg!(windows)` on data. This is W3's core design move |
| O9 | Console in/out (ConPTY/Win32 Console) | VK_RETURN arrives as CR in every mode; cooked mode translates; codepages (CP437/65001) mangle UTF-8 | CR→LF translation at one-char read (#8); raw-mode note #16 | Console is a named boundary translator both ways: in (CR→LF for reads), out (LF→CRLF only when attached to a cooked console, never to pipes/files) |
| O10 | BOM + encoding sniffing | UTF-8 BOM breaks shebangs/commands (`﻿#!/bin/sh`: no such file); UTF-16 text from PowerShell (`Out-File` defaults) | [INFERENCE] partial (sill `scripts-bom-named` fails in shared-env set) | Ingestion: strip one leading UTF-8 BOM at script-read boundary only (never in data streams); UTF-16 producers are native-boundary transcoders, out of engine scope until probed |
| O11 | Reserved device names (`CON`, `NUL`, `AUX`, `COM1`…) | `echo x > NUL` works; `> con` hijacks console; file named `NUL` unaddressable | [INFERENCE] mostly inherited from OS | Canonical rule: reserved names are *devices*, pass through verbatim; never create/read them as files; probe `echo hi > NUL` + `cat NUL` shapes |
| O12 | Trailing dots/spaces + `file.txt ` truncation | Win32 strips trailing `.`/space in path components | [INFERENCE] unknown coverage | Internal byte-exact names; translation only at open() boundary with `\\?\` escape when the literal name must survive |
| O13 | Case-only rename + case-insensitive FS | `mv Foo foo` no-ops/fails; `Foo` and `foo` same file | [INFERENCE] two-step rename dance may be needed in builtins | Builtins that rename must do temp-hop on case-insensitive volumes; probe `mv` case-only |
| O14 | File locking + pending delete + sharing violations | Open files can't be replaced/deleted (the CF incident's locked-binary family); AV scanners hold handles | Governor/rename-aside patterns exist in lanes, not engine | Engine rule: replace-by-rename-aside + retry-with-backoff is the *only* overwrite idiom for running images; honest `Device or resource busy` diagnostic otherwise (GNU `mv`/`install` semantics on locked targets = error, not silent loop) |
| O15 | Timestamps (FAT 2s granularity, DST gaps, no birth time on some volumes) | `touch -r`, `test -nt`, `find -newer` flake at boundaries | [INFERENCE] inherited stat passthrough | Canonical rule: forkless compares in *its* time domain consistently (as-observed ticks per file, same as GNU stat), never synthesizes; probes only where sill is red |
| O16 | `cmd.exe` as accidental shell (`.bat/.cmd` execution, `COMSPEC`) | `.bat` files run under cmd with `%VAR%` expansion, delayed-expansion off, CRLF-required labels | `.gitattributes` pins CRLF for launchers; forkless wraps scripts itself | Canonical rule: forkless never delegates script execution to cmd.exe; `.bat/.cmd` operands are data/native-boundary, executed only via explicit native-child path with argv quarantine (O3) |
| O17 | Exit-code space (signed 32-bit, `0xC0000005` etc.) | Windows NTSTATUS codes leak into `$?` where GNU caps 0-255 | [INFERENCE] wait-status mapping exists | Canonical rule: `$?` is the GNU 0-255 model; NTSTATUS maps through the existing wait-status owner, never raw |
| O18 | Long paths (>260) without `\\?\` | `MAX_PATH` ENOENT on deep trees (`node_modules`!) | [INFERENCE] partial | Internal paths are `\\?\`-escaped at the Win32 syscall boundary only; POSIX layer never sees `\\?\` |

**Pattern across O1–O18:** every oddity is a *boundary translation*
problem wearing a *dialect* costume. The engine thinks GNU/POSIX/LF;
exactly four named translators touch Windows reality: **path/argv
(OUT to native children), script ingestion (IN: BOM/CRLF/code-lines),
native-output ingestion (IN: producer-tagged CRLF compensation), console
(IN/OUT: CR↔LF + codepage)**. Everything else is data that passes
through byte-exact. That is the design in one paragraph.

---

## 3. Design (W3)

### 3.1 Canonical forms

- **Internal streams are LF.** Script text, logical lines, heredoc
  bodies, captures, `read` records, mapfile arrays: LF-terminated,
  CR preserved iff it is *data* (not before LF, or produced by a
  forkless-internal writer, or explicitly quoted/escaped).
- **Code-lines vs data-lines are different types.** The lexer consumes
  *code-lines* (ingestion translator active); every other consumer
  holds *data-lines* (verbatim). Today both are `String`/`Vec<u8>` —
  the conflation is why `cfg!(windows)` strips leak. W6 slice 1
  introduces the distinction at the two hottest seams (lexer feed,
  capture readback) without a type-system revolution: named helper
  fns `strip_code_line_terminator` / `data_line_verbatim` with the
  policy in one place each.
- **Producer tags.** Spawns record `ProducerClass::{Native, ForklessChild,
  Script}` (governor lease already knows kind+image; extend, don't
  parallel-track). Capture/read compensation (#6/#7) applies *iff*
  `ProducerClass == Native` **and** the bytes end CRLF. Forkless-child
  output is already LF-canonical: zero compensation, zero data loss —
  this retires the cr-816 NIT-2 divergence (`${#x}` 5 vs 6) on the
  forkless side while keeping #120's native-tool relief.

### 3.2 The four translators (only places `cfg!(windows)` may strip CR)

1. **Script ingestion** — lexer feed (#1/#3/#15 sites): one trailing CR
   before LF is terminator for *code* lines; heredoc *body* lines and
   delimiter compare use the split-form rule (#2, already correct).
2. **Native-output ingestion** — capture/readback (#6/#10) and `read`
   trim (#7): CRLF-pair pop, producer-tagged (§3.1). The lone-CR pop in
   #7 survives *only* until pipe readers report "delimiter preceded by
   CR" (in-code NOTE already names this); then the pop becomes exact.
3. **Console IN** — one-char CR→LF (#8), raw-mode passthrough (#16).
4. **Console OUT** — LF→CRLF *only* when stdout is an attached cooked
   console (never pipes/files/redirects); decided once at startup by
   `GetConsoleMode`+handle-type probe, cached. [INFERENCE: current
   behavior here needs W4 probe — forkless may already do this via
   inherited handles.]

Everything else — DAP/HTTP protocol CRLF (#13), `echo -e '\r'` data,
`printf` bytes, file contents — is verbatim forever. Protocol CRLF is
not a line ending; it is framing, and framing stays.

### 3.3 Policy knob

`FORKLESS_LINE_ENDINGS={canonical|gnu}` (default `canonical`):
- `canonical` (Windows default): translators above active; script
  ingestion tolerates CRLF code-lines; native-output compensation on.
- `gnu`: translators off except console-IN; byte-faithful GNU unix
  semantics (CRLF scripts fail like GNU coreutils parsing of `\r` data;
  captures keep `\r`). This is the conformance-probe mode and the
  embedder escape hatch — read once at startup, like
  `FORKLESS_NO_GOVERNOR`. Children inherit via env *as data*; governor
  leases remain the authority (a stripped env cannot widen spawn
  authority, §2.1 lesson applied).

### 3.4 What does NOT change

- Heredoc body verbatim (GNU `make_cmd.c:512/622` FASTCOPY) — settled.
- `.gitattributes` file rules — already canonical; this plan is their
  runtime twin.
- DAP/protocol framing CRLF — by spec.
- Windows-native *tool* behavior (ls.exe sorting etc.) — WinuxCmd
  territory per AGENTS.md; forkless joins but does not judge.

## 4. Probe ledger (W4 seeds — run before W6 touches code)

One bounded probe per oddity class, script-file form, bytes artifacts,
≤8 children total across the batch. Seeds (each = one script file run
under current `target/debug/forkless.exe`, output `od -c`-dumped):

1. O8/#6: `o=$(printf 'a\r\n'); printf '%s' "$o" | od -An -tx1` (expect `61` today — native-compensated; GNU `61 0d`).
2. O8/#7: `printf 'x\r\n' | { read v; printf '%s' "$v" | od -An -tx1; }` (NIT-2: today `78`, GNU `78 0d`).
3. O1/O18: deep-path create+read (>260 chars) via relative descent.
4. O3: native echo-argv child with args `a\`, `a"b`, `%PATH%`, `a&b`.
5. O7: `export Foo=bar; echo $FOO ${foo:-unset}`.
6. O10: script file with UTF-8 BOM → executed from forkless at all?
7. O11: `echo hi > NUL; echo rc=$?`.
8. O13: `touch Foo; mv Foo foo; ls foo`.
9. O17: native child exiting 300 / crashing → `$?` shape.
10. #17-split: `x=$(printf 'a\rb\n'); case $x in *␍*) echo cr-data;; *) echo cr-eaten;; esac` — is CR blank or data in pattern context today?

## 5. Slice order (W6, after W4 evidence)

1. **S1 — helper unification (no policy change):** one
   `strip_code_line_terminator` + `trim_data_capture_terminator`
   owning today's exact rules; all `cfg!(windows)` CR sites call them.
   Gate: existing lexer/capture/read tests + sill CRLF family unchanged.
2. **S2 — producer tags:** governor lease carries producer class;
   capture/read compensation keys on it (forkless-child output stops
   losing CRs). Gate: NIT-2 probe flips to GNU bytes for forkless
   producers, stays compensated for native producers; #120 test pins
   updated *with the producer distinction stated*.
3. **S3 — read-trim exactness:** pipe/console readers report
   delimiter-preceded-by-CR; permissive lone-CR pop (#7 NOTE) becomes
   exact. Gate: `printf 'x\r\n' | read x` under forkless producer = GNU.
4. **S4 — policy env `FORKLESS_LINE_ENDINGS`** + console-OUT translator
   probe/decision (O9). Gate: `gnu` mode passes unix-semantics probes.
5. **S5 — oddity backlog by probe redness** (O7 env case, O10 BOM,
   O13 case-rename, O18 long-path) — each its own GNU-cited slice,
   never batched.

## 5b. Probe results (W4, 2026-12-13, deployed binary `02fa7444…`)

Whole artifacts: `~/AppData/Local/Temp/kilo/forkplan-20261213/probe-w4-*.txt`
(post-probe forkless count 6 = baseline; zero sweeps, ≤8 children).

| Probe | Result | Reading |
|---|---|---|
| p1 capture `o=$(printf 'a\r\n')` → od | `61` only | #6 contract live: native-CRLF compensation eats the CR (GNU keeps `61 0d`). Producer-tagging (S2) is the fix path, not removal |
| p2 read `printf 'x\r\n' \| read v` → od | `76` only | cr-816 NIT-2 reproduced: CR eaten (GNU `78 0d`). S3 (delimiter-fact from readers) retires the permissive pop |
| p3 deep path (~600 chars descent) | OK rc0 | O18 long-path: no `MAX_PATH` failure on descent-style access today |
| p4 env case `Foo` vs `FOO` | `FOO=` empty | **Open divergence candidate (O7): env store is case-sensitive; Windows-native children see both casings. Needs a ruling, not a guess** |
| p5 `echo hi > NUL` | rc0 | O11 device passthrough intact |
| p6 case-only `mv Foo foo` | rc0, renamed | O13 fine today |
| p7 CR in `case` pattern | `cr-in-pattern-data`, bytes `61 0d 62` | Audit #17 split verified benign in pattern context: CR is data there. Blank-set conflation risk is scanner-side only |
| p8 BOM script (`EF BB BF echo bom-ok`) | **rc127** `$'\357\273\277echo': command not found` | **Confirmed ingestion gap (O10): BOM becomes the command name. S1 should strip one leading UTF-8 BOM at script-read boundary — script files only, never data streams** |

## 6. Non-goals

- Making cmd.exe/PowerShell look GNU. Boundary translators end at
  forkless's own fds; native children receive argv/paths, not dialect.
- Changing DAP/HTTP framing.
- Relitigating settled contracts (#106/#120) without new GNU evidence:
  S2 changes *which producers* get compensation, with the contract
  tests updated to say so — the GNU `__MSYS__` branch (`subst.c:6788`)
  remains the citation for native-producer relief.

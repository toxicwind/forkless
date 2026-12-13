# CRLF literal classification — protofox (PROTO) lane, 2026-12-13

Voice: framing-is-not-line-endings. The DAP header terminator is
protocol framing, not text. Normalizing it breaks every DAP
client while believing it "fixes" line endings.

Method: mechanical census of every literal `\r\n` (backslash-r
backslash-n) occurrence in `src/**/*.rs` (`gen-crlf-census.py` →
`crlf-census-raw.txt`): **142 occurrences across 15 files**,
snapshot at census run time. The tree is under concurrent
sibling-lane editing (line numbers in `script_driver.rs`,
`lexer/tests.rs`, `executor/path.rs` shifted during this lane);
re-run the census before quoting a line number in anger.

Categories:

- **framing** — wire protocol bytes. MUST stay byte-exact CRLF.
- **framing-doc / framing-body** — documentation of the wire
  format, and hand-built wire bodies in tests (reader-side).
- **console-control** — Windows console raw/cooked discipline.
  CRLF is required by the console itself (raw mode disables NL
  translation; cooked input arrives CRLF and the CR is stripped
  tty-only, emulating ICRNL). Never generalize these to pipes.
- **text-escaped** — string data, comments, and test fixtures
  whose bytes are payload. These feed helpefox's list; this
  lane does not fix them.

Counts: framing 14 + framing-doc 5 + framing-body 8 +
console-control 14 + text-escaped 101 = **142** ✓.

## Framing (protocol — never normalize)

| Site | Occ | Role |
|---|---|---|
| `src/debugger/dap.rs:235` | 2 (one literal `\r\n\r\n`) | **Production writer**: `Transport::send` emits `Content-Length: {body.len()}\r\n\r\n{body}`. The guard rail. AST-VERIFIED (`format!` node dap.rs:235, `write_all` node dap.rs:238; `ast-audit-dap.txt`). |
| `src/debugger/dap_tests.rs:125` | 2 | Test client writer (mirrors the wire format to the real server). |
| `src/debugger/dap_tests.rs:156` | 2 | Test client header-end search `b"\r\n\r\n"`. |
| `src/debugger/cli_tests.rs:370` | 2 | Test request framing builder. |
| `src/debugger/cli_tests.rs:393` | 2 | Test response splitter on `"\r\n\r\n"`. |
| `src/debugger/dap.rs:2332` | 2 | protofox `framing_tests`: header-terminator search asserting byte-exact framing. |
| `src/debugger/dap.rs:2465` | 2 | protofox `framing_tests`: hand-built CRLF wire frames for reader tests. |

## Framing-doc and framing-body (tests/docs of the wire format)

| Site | Occ | Role |
|---|---|---|
| `src/debugger/dap.rs:2298` | 2 | framing_tests module doc: states the never-normalize rule. |
| `src/debugger/dap.rs:2302` | 1 | framing_tests module doc (body-content description). |
| `src/debugger/dap.rs:2324` | 2 | `assert_frame_byte_exact` doc comment. |
| `src/debugger/dap.rs:2446` | 5 | Hand-built CRLF pretty-printed request body (reader must pass bytes through unnormalized). |
| `src/debugger/dap.rs:2458` | 3 | Hand-built body containing blank CRLF line (length-driven framing pin). |

## Console-control (Windows console discipline — tty paths only)

All in `src/script_driver.rs`. The completion-display string
built at 8612/8623/8644 is consumed by the writers at
7216/7383/7660; that is why the join is CRLF.

| Site | Occ | Role |
|---|---|---|
| `src/script_driver.rs:7216` | 2 | Raw-mode console: completion list written with CRLF (raw mode turned NL translation off). |
| `src/script_driver.rs:7236` | 1 | Raw-mode console: accept-line CRLF (comment 7234-7235 owns the why). |
| `src/script_driver.rs:7381` | 1 | Comment (tty guard path cursor-at-column-0 reasoning). |
| `src/script_driver.rs:7383` | 1 | TTY guard completion frame leading CRLF. |
| `src/script_driver.rs:7385` | 1 | TTY guard completion frame trailing CRLF. |
| `src/script_driver.rs:7526` | 1 | Cooked console input: `raw.ends_with("\r\n")` — tty-only CR strip (ICRNL emulation); piped input keeps a literal CR. Conditional on `stdin_is_tty`; NOT a general normalization. |
| `src/script_driver.rs:7527` | 1 | Comment owning the 7526 behavior. |
| `src/script_driver.rs:7660` | 2 | Cooked-stdin path: completion list to stderr with CRLF. |
| `src/script_driver.rs:7750` | 1 | Doc: `completion_display` pre-formatted with CRLF joins. |
| `src/script_driver.rs:8612` | 1 | Completion display builder join (width 0). |
| `src/script_driver.rs:8623` | 1 | Completion display builder join (single column). |
| `src/script_driver.rs:8644` | 1 | Completion display builder join (multi-column lines). |

## Text-escaped (payload data — helpefox feed, do not fix here)

| Site | Occ | Role |
|---|---|---|
| `src/api/consumer_tests.rs:6178`, `:6179` | 1+1 | Test harness `replace("\r\n", "\n")` on captured child stdout/stderr. Test-only; product bytes untouched. |
| `src/debugger/dap.rs:2426`, `:2427` | 3+1 | protofox round-trip payload strings containing CRLF/lone-CR characters. On the wire these ride as JSON escapes (`json.rs:207` `'\r' → "\\r"`), never raw CR. |
| `src/executor/command_subst_helpers.rs:563`, `:566`, `:568` | 1+1+1 | Comments documenting `$()` trailing-CRLF rules. |
| `src/executor/line_ending.rs:153`, `:157` | 1+1 | Backslash-CRLF continuation probe tests (windows canonical vs gnu policy). |
| `src/executor/path.rs:7231` | 2 | CRLF shebang fixture pinning `read_shebang_line` CR fold. |
| `src/executor/path.rs:7237` | 2 | CRLF env-shebang fixture (same). |
| `src/executor/path.rs:7257` | 1 | `@echo off\r\n` .cmd wrapper fixture. |
| `src/executor/path.rs:7281` | 1 | `Write-Output tool\r\n` .ps1 wrapper fixture. |
| `src/executor/pipeline_exec.rs:47` | 1 | Comment (WSL baseline for `printf 'a\r\n' \| read x`). |
| `src/executor/read_helpers.rs:1864`, `:2016` | 1+1 | Comments (console/read measurement notes). |
| `src/executor/read_helpers.rs:2528`–`:2671` | 28 | `ConsoleLineDiscipline` test fixtures: cooked CRLF input → LF lines (production discipline owner; fixtures pin it). |
| `src/executor/splits_gate.rs:53` | 1 | IFS-split corpus seed `"\r\n"`. |
| `src/executor/substitution_metadata.rs:1872` | 1 | Comment (native-tool CRLF in `$()` readback). |
| `src/executor/substitution_metadata.rs:1881`–`:1898` | 8 | `$()` readback fixtures with CRLF payloads. |
| `src/lexer/classification.rs:477` | 1 | `is_word_delimiter` set `" \t\r\n\|&;<>()"` — semantic lexer data (GNU break set). Changing membership changes lexing; lexer lane owns. |
| `src/lexer/continuation.rs:1646`, `:1750` | 1+1 | Continuation-probe break sets (same literal family). Captain-exclusive file; classified only, never edited here. |
| `src/lexer/tests.rs:376`, `:586`, `:595`, `:600`, `:609`, `:618`, `:627`, `:652`, `:662`, `:665`, `:670`, `:672` | 34 | CRLF tokenize/heredoc fixtures (delimiters consumed, body CR preserved: `body == Some("body\r\n")`). |
| `src/script_driver.rs:10936`, `:10959`, `:11159`, `:11257` | 3+1+1+1 | Tests: CRLF script reuse, `execute_text` blank-CRLF-line, completion-display pins (`"apple\r\napricot"`). |

## Supplementary: lone-CR sites adjacent to framing (not `\r\n` literals)

These are not `\r\n` literals and are outside the 142 count,
listed because framing correctness depends on them:

| Site | Role |
|---|---|
| `src/debugger/dap.rs:174` | Reader: `trim_end_matches(['\r', '\n'])` on header lines (tolerates CRLF and LF headers; writer always emits CRLF). |
| `src/debugger/json.rs:207` | Stringifier: `'\r' → "\\r"` — JSON body never carries a raw CR byte. |
| `src/debugger/json.rs:346` | Parser: `b'r' → push('\r')` — escape decode. |
| `src/debugger/json.rs:229` | Parser `skip_ws` includes `b'\r'` (JSON whitespace). |

## HTTP-ish surface verdict

`grep Content-Length|Content-Type|HTTP/` over `src/`: only the
DAP `Content-Length` sites above. There is **no other HTTP
framing surface** in `src/` to guard. The single production
framing writer is `dap.rs:235`.

## What this table forbids

- LF-normalizing `dap.rs:235` (or its test mirrors) — breaks
  the protocol; pinned by `framing_tests` (see SUMMARY.md).
- "Fixing" console-control CRLF to LF — raw-mode consoles need
  both bytes; cooked-input strip at `script_driver.rs:7526`
  is tty-conditional by design.
- Touching text-escaped sites from the protocol lane — they
  are payload/compiler fixtures for helpefox/lexer lanes.

# sill conformance suite — vendored provenance

Vendored 2026-12-12 from `lemonadesaltbagel/sill` @ shallow clone HEAD
(`tests/conformance/{cases.py,run.py}`, `tests/echoargs/`), per forkless
Slice 2: port sill's 108-case agent-boundary conformance suite as the CI
contract. Sill publishes no LICENSE file at time of vendoring; files are
copied verbatim (only this note added) with full attribution to sill and its
author. If licensing terms are published upstream, this directory follows
them from that point.

Reference scores (sill README): sill 108/108 both legs (`bash.exe -c` and
MCP), Git Bash 78/108; Chinese-locale no-Git container: sill 106/106
applicable, Git Bash 72.

Run (Windows):

```
tests\conformance\sill\echoargs\build-echoargs.cmd tests\conformance\sill\echoargs.exe
python tests\conformance\sill\run.py --shell forkless=target\debug\forkless.exe ^
  --echoargs tests\conformance\sill\echoargs.exe ^
  --out tests\conformance\sill\results.json --report tests\conformance\sill\report.md
```

The MCP leg (`--mcp`) requires a `--mcp` face on the target binary; forkless
has none yet (Slice 3 host work) — recorded as deferred, never silently absent.

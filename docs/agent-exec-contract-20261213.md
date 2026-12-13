# Agent Exec Contract (AEC) — mutated plan, 2026-12-13

## Mutation: what died and why

The 2008 framing ("fix the curl builtin so URL-in-middle parses") is RETIRED.
It assumed the fault lived in a consumer's argument parser. Execution-grounded
probes (SysAudit discipline, arXiv:2612.12648) falsified every layer of that
assumption on pens:

- forkless string shell delivers argv position-faithfully (argv-echo matrix,
  built binary, all positions).
- pens `/bin/sh` argv echo mid-position: faithful.
- `curl` via python subprocess list-form, URL mid-position: HTTP 200, rc 0.
- `/usr/local/bin/curl` is an honest 5-line passthrough to
  `curl-impersonate --impersonate chrome116 "$@"`.

Actual root cause: the probe harness. `ssh pens /bin/sh -c 'curl ... UUID -o ...'`
— OpenSSH space-joins post-host argv, so the remote `/bin/sh -c` received the
bare word `curl` (rest became `$0/$1...`), producing "(2) no URL specified".
URL-last "worked" only because a `;` in that probe let the tail run directly
under the remote login shell. rsh (base64 argv carrier) never had this fault.

Lesson, stated by the Dec 2026 corpus:

- **Mahendrakar, "An Equivalent Schema Is Not an Equivalent Task" (2026-11-28,
  Zenodo 24613039)**: measured interface effects decompose into form fidelity /
  task demand / information / scorer + residual. A shell *string* is an
  interface whose form silently redefines the task (token position becomes
  semantics). Invariance patching at each consumer is the wrong layer;
  interface adaptation (structured carrier) is legitimate for deployment and
  must be disclosed. SWE-agent evidence: agent-facing interface 18.0% vs
  plain shell 11.0% on the same model.
- **Wang, "Context-Scoped Function Invocation" (Nov 2026, Zenodo 24132130)**:
  values delivered to a call are literal and never re-resolve session state;
  authority lives at the call site, not inside the artifact; the regression
  suite is expressed as calls. The shell string violates all three: it
  re-derives argv from prose at exec time (the re-derivation tax, failure
  class F1 interface drift).
- **SysAudit (arXiv:2612.12648, 2026-12-09)**: every claim is
  condition + expected observable; a divergence is reported only when a probe
  reproduces the predicted difference. 18 confirmed compat bugs vs 12 for
  direct LLM audit. Our corpus below follows this shape.
- **Multi Surface Attack (arXiv:2612.04309, 2026-12-02)**: the same payload
  via a weaker surface doubles success. The composable shell string is the
  weakest delivery surface an agent swarm owns. A structured carrier shrinks
  the surface to data.

## The contract

1. **Structured carrier (agents).** `forkless-exec` (multicall argv0 face,
   same dispatch family as git/gitw) reads a JSON request
   `{"argv":[...],"env":{...},"cwd":"...","capture":bool}` from a file
   argument or stdin (`-`), spawns exactly that argv — no lexer, no word
   splitting, no position semantics — and prints a one-line JSON result
   `{"ok":bool,"exit":N,"argc":N,"argv_sha256":"...","chain":"...",...}`.
   GNU owner for the string path it bypasses: `execute_cmd.c:6119` shell_execve
   hands argv verbatim; AEC makes "verbatim" unrepresentable-to-violate by
   never parsing.
2. **Provenance attestation (everyone).** Each AEC exec appends a hash-chained
   `exec-attest` event to the governor ledger (`FORKLESS_GOV_LEDGER`):
   sha256 over length-prefixed argv fields, chained from
   `FORKLESS_ATTEST_CHAIN` seed. With `FORKLESS_ATTEST` set, the shell's own
   external spawns (`fd::spawn_whitelisted`, the single funnel on unix and
   windows) attest identically (`"via":"shell"`). Presence of a command in a
   transcript is no longer evidence of execution; the chain is.
3. **String shell = audited human surface.** POSIX string execution stays for
   humans and scripts (sill conformance corpus governs it), but agent swarm
   lanes (squawk/rig/fluxling/harness) route argv through AEC. Disclosure per
   Mahendrakar: AEC grades are deployment claims, not capability claims; the
   corpus measures both surfaces so the delta stays visible.
4. **SysAudit corpus.** `tests/agent_exec.rs` encodes condition→observable
   claims (hash stability, position sensitivity, exact argv round-trip
   through a copied `forkless-exec` binary, ledger event shape). A claim
   fails only with a reproducing probe attached.

## Non-goals

- No curl-specific code anywhere. curl is a corpus subject, not a patient.
- No governor.rs surgery in this slice (concurrent lane owns stem/lane_epoch;
  AEC appends to the same ledger file in the same line format).
- No manual VACUUM/patching of pitchfork logs (in-binary retention owns it).

## Rollout

1. Module + multicall face + fd attest hooks + tests (this slice).
2. Release build, rename-aside install locally and on pens.
3. Harness bins (`forkless-exec`) for squawk/rig callers; document the two
   surfaces in AGENTS.md same turn it ships.

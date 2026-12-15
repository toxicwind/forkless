# Forkless monolith slice map (2026-12-15, ses_d846fd1b3ffe)

Operator law: files >300 lines are slice candidates; >1000 lines are
monoliths to dissolve into modules/classes with staged compile gates.
This map is the census for the two biggest forkless offenders. Slice
order = lowest coupling first; each slice: velamen `.bak-20261215-<slug>`,
`cargo check` green before/after, exact-path commit.

## src/governor.rs — 3557 lines

| band (lines) | contents | slice target |
|---|---|---|
| 69-265 | SpawnKind, image helpers, ProducerClass, producer tracking | `governor/producer.rs` |
| 266-498 | DenyReason, AdmitVerdict, Lease (+prune/rep snapshot) | `governor/lease.rs` |
| 499-669 | Lineage, fnv1a/event_hash, lineage stack/guard, parse_token | `governor/lineage.rs` |
| 670-734 | HedgeWinner/HedgeCommitError/HedgeRecord/HedgeLease | `governor/hedge.rs` (types) |
| 735-1072 | Governor struct, pacemaker, scan/quarantine, admit core | stays `governor.rs` (core, shrinks as bands leave) |
| 1073-1443 | lane claims/renewals/fences, hedge_admit/commit | `governor/lanes.rs` |
| 1444-~2600 | floodlane charge_weight (~1488), probation, rep-carry [probe headings at slice time] | `governor/floodlane.rs` |
| ~2600-3557 | tests (flood_lane_build_images_charge_subtree_weight ~2634) | `governor/tests.rs` (`#[cfg(test)] mod`) |

Notes: `with_governor` (864) is the locking seam — slices must not multiply
global-state entry points. `charge_weight` impl + test exist (unverified
verdict at census; floodlane executor died turn-scoped 2026-12-15).

## src/main.rs — 3350 lines

| band (lines) | contents | slice target |
|---|---|---|
| 21-148 | env scrub, shell-mode detection, orphan console release | `main/boot.rs` |
| 149-302 | main(), one-shot detection, alloc stats, governor verb dispatch | stays `main.rs` |
| 303-607 | run_main (orchestration) | stays, shrinks as callees leave |
| 608-745 | identity reporting, shell-mode apply, argv encode | `main/identity.rs` |
| 746-1452 | run_args (~700-line fn — worst offender) | split by verb: `main/run_args/{shell,script,interactive}.rs` |
| 1453-1766 | CLI shell flags, long-option parser | `main/options.rs` |
| 1767-1883 | pretty-printer/dump-strings modes | `main/dump.rs` |
| 1884-2567 | init runners (command string/file/stdin/interactive) | `main/init.rs` |
| 2568-end | driver errors + tail [probe at slice time] | `main/driver.rs` |

## LSP-cleanup note

Stale-offset diagnostics observed in `fluxling_hook.rs:559` and
`main.rs:150 release_orphan_console` (2026-12-15): cargo check/build
arbitrates, not the diagnostic banner. Slice work must re-verify with
`cargo check` per slice, never trust stale LSP offsets mid-edit.

## Census tool

Pens-side: `control-plane/product/squawk/scripts/over300-census.py`
(56 files >300L, 6 >1000L at 2026-12-15 census — squawk scope).
Run weekly; slice top offender; repeat.

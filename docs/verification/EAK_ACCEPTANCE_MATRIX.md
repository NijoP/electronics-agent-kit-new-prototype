# EAK acceptance matrix (D9, M11.4)

The evidence each feature has, split by kind, plus the six acceptance journeys of the execution
brief §14. Each column is a separate claim. A green cell in one column says nothing about another.

- **Base:** `main` at [e0822c0](https://github.com/NijoP/electronics-agent-kit-new-prototype/commit/e0822c0)
  (merge of #157), main [ci 45924997381](https://github.com/NijoP/electronics-agent-kit-new-prototype/actions/runs/45924997381)
  success on all 5 jobs. Goal states are from `ROADMAP_EXECUTION.md` as reconciled on 2026-11-27T06:31Z (docs reconciliation branch `fm/ux-docs`, not yet on `main`).
  Per-feature test names are in `FEATURE_MATRIX.md` and `STATUS.md`.
- **Written by** ux-docs from those records and the repository on 2026-11-28. Nothing was built, run
  or re-tested for this file.

## Evidence kinds

| Column | Counts as evidence | Does not count |
|---|---|---|
| **Unit** | Rust unit or integration tests, and vitest (including jsdom) in the repository | a test that exists but no record shows it ran |
| **CI** | the change is on `main`, and a `ci` run on a commit containing it was read as success | PR CI only (shown as "PR only"); a local run |
| **Desktop** | a step of `.github/workflows/ui-evidence.yml` (debug Tauri app, Xvfb, real X input) passed on `main` | jsdom; screenshots outside that workflow. This is a Linux CI runner, not a user's machine |
| **Engineering** | an independent engineering cross-check of the numbers (hand calculation or reference) recorded on the goal | code review alone; the tool's own report |
| **Manufacturing** | a fabricator accepted the outputs (DFM, CAM readback by the fabricator) | EAK's own Gerber/drill parse-back, which is CI evidence |
| **Hardware** | a board was fabricated, assembled and measured | anything else. **BLOCKED** until the captain authorizes M9.6/M9.7 |

Cell values: **yes** (with the record), **partial** (what is missing is named), **no** (no evidence
exists), **UNKNOWN** (evidence may exist but was not read), **n/a** (the kind does not apply),
**BLOCKED**. Nothing in this file is `COMPLETE (*)` unless the roadmap stars it.

## Features

| Feature | Goal (state) | Unit | CI | Desktop | Engineering | Manufacturing | Hardware |
|---|---|---|---|---|---|---|---|
| EAK-IR, typed commands, undo/redo, journal, crash recovery, project lock | M10.3 (IN PROGRESS) | yes (`eak-runtime` tests, undo property test) | yes | partial (`f3-edit-integrity.json`, `e3-engine-provenance.json`); no kill-and-restart step | n/a | n/a | n/a |
| Structured requirements (schema v9) | M4.1 (`COMPLETE (*)`) | yes | yes (ci 45873336787) | n/a for M4.1 | n/a | n/a | n/a |
| Requirements intake, conflicts, domain classifier (schema v11) | M4.2, M4.3 (CI VERIFIED) | yes (`requirements.rs`, `domain.rs`, migrate v11) | yes (ci 45924997381) | yes (`m4-requirements.json`, ui-evidence 45924997271) | partial: DESK defects fixed; no rules per class (M4.4) | n/a | n/a |
| Domain overlays and rule registry | M4.4 (IN PROGRESS, #164) | PR only | no (PR CI red at dea5d53) | no | no | n/a | n/a |
| Schematic editor (place, wire, buses, sheets, multi-select) | M6.x (IN PROGRESS) | yes | yes | yes (`b1`-`b6` scenarios, `d2-editors.json`) | n/a | n/a | n/a |
| ERC coverage, unknown is never a pass | M6.5, M8.1 (IN PROGRESS) | yes | yes | partial (`b5-findings.json`, `f10-rules-reasons.json`) | no: rule tables not checked against standard text | n/a | n/a |
| PCB editor, layers, objects, 3D view | M7.x, M8.6 (IN PROGRESS) | yes | yes | yes (`c1`, `c4`, `c6-3d.json`, `p1-pcb-flow.json`) | n/a | n/a | n/a |
| Constrained acceptance board, per-net width and clearance | M7.4, M7.5 (`COMPLETE (*)`) | yes | yes (ci 45880446742) | n/a for these goals | yes: IPC-2221 cross-check recorded (M7.4); M7.5 tables not checked against the standard | no | BLOCKED |
| Diff pairs, blind/buried vias, via current and insulation | M7.1-M7.3 (CI VERIFIED) | yes | yes | no | no: engineering cross-check not recorded | no | BLOCKED |
| Multilayer autorouting, rip-up/reroute, planes | M7.6 (IN PROGRESS: #150, #151, #153, #154, #162 open) | yes for landed parts | partial (#135, #136, #155, #158 on `main`) | partial (`c3-routing.json`, `e5-planes.json`) | no | no | BLOCKED |
| Pair-aware differential routing | M7.7 (IN PROGRESS, #163) | PR only | no | no | no | no | BLOCKED |
| RF keep-out, antenna, reference planes | M7.8 (IN PROGRESS) | yes for the RF keep-out test (#137) | yes for keep-out (ci 45849973705); no return-path or reference-plane continuity check yet | no | no; full EM analysis is not offered | no | BLOCKED |
| DC voltage drop (DRC-028), via current (DRC-027) | M8.3 (IN PROGRESS) | yes (hand-calculated cases in `pathres.rs`) | yes (ci 45921705426) | no | partial: reviewer checked; no independent cross-check | no | BLOCKED |
| Thermal, junction temperature | M8.4 (IN PROGRESS) | yes for ERC-025 junction temperature (#141) | yes (#141 on `main`); copper heating not done | no | no: engineering cross-check not recorded | no | BLOCKED |
| Unified Checks workspace, Problems panel | M8.8 (IN PROGRESS) | yes | yes | partial (`b5-findings.json`, `g2-problems.json`) | n/a | n/a | n/a |
| Agent proposals, independent re-check | M3.10, M6.4, M8.9 (IN PROGRESS) | yes | yes | partial (`g4-proposal.json`, `w3-weft-review.json`) | no | n/a | n/a |
| Gerber, drill, BOM, CPL, revision-bound package (DRAFT) | M9.2, M9.3 (IN PROGRESS) | yes (parse-back, #123) | yes | partial (`d3-output.json`, `e7-release.json`) | n/a | **no**: no fabricator check; outputs are DRAFT | BLOCKED |
| Release gate and approval | M9.4 (IN PROGRESS) | partial | partial | partial (`e7-release.json`) | n/a | no | BLOCKED |
| Simulation (ngspice) | M9.1 (NOT STARTED) | partial (netlist export) | UNKNOWN whether CI has ngspice | no | no | n/a | n/a |
| Component library, footprint verification, candidates | M5.1, M5.4-M5.7 (IN PROGRESS) | yes for landed parts (FP-001..010 #113, MPN discovery #114, library DB #122); candidate search and comparison PR only (#165) | yes for landed parts; #165 PR CI only | partial (`d1-library.json`) | no | n/a | n/a |
| LCSC/JLCPCB sourcing, stock and price freshness | M5.2, M5.3, M5.9 (NOT STARTED) | no | no | no | n/a | no | n/a |
| Agents workspace, roster, durable sessions | M2.1, M2.2 (CI VERIFIED) | yes | yes (#152, #159) | yes (`m2-agents.json`, `w2-activity.json`) | n/a | n/a | n/a |
| Claude Code and Codex adapters | M2.3, M2.4 (IN PROGRESS) | yes, against fake binaries only | yes (fixture) | partial (`w2-ai-tools.json`: "not found" rows only) | n/a | n/a | n/a |
| Login and API-key profiles, keyring | M2.5, M2.6 (NOT STARTED) | no | no | no | n/a | n/a | n/a |
| Agent messaging, supervision, task ledger | M3.3-M3.5 (IN PROGRESS) | yes for WEFT (`tests/weft.rs`, two real `eak-mcp` clients) and the activity view | yes (#117, #129, #126) | partial (`w2-activity.json`); no restart reconciliation | n/a | n/a | n/a |
| Terminal workspace (PTY sessions, status) | no goal of its own; the Agents binding M2.7 is NOT STARTED | yes (`eak-terminal`) | yes (Linux, Windows, macOS jobs) | no dedicated scenario | n/a | n/a | n/a |
| Every visible control works, keyboard access | M10.2 (IN PROGRESS) | yes (UI inventory gate) | yes | partial (`a1-menus.json`, `f8-keys.json`, `f9-honesty.json`) | n/a | n/a | n/a |
| Platforms: Windows, macOS arm64/x64, Linux | M10.4 (IN PROGRESS) | n/a | yes (`cross-platform` job: build, clippy, tests) | Linux/Xvfb only | n/a | n/a | n/a |
| Install, update, release, checksums | M10.5, M10.6 (IN PROGRESS) | partial | partial (`release.yml`, v0.2.0-rc.1, unsigned) | no | n/a | n/a | n/a |
| Prototype fabrication and bench test | M9.6-M9.8 (BLOCKED) | n/a | n/a | n/a | n/a | BLOCKED | **BLOCKED: awaiting captain authorization** |

## Open work not yet on `main` (snapshot 2026-11-28T18:55Z)

These PRs give no evidence in the tables above until they merge and a main `ci` run that contains
them is read. Their PR CI results were not read for this file, except where a row in
`ROADMAP_EXECUTION.md` records them.

| Rows affected | Open PRs |
|---|---|
| Domain overlays, rule registry, DESK knowledge, design profile | [#164](https://github.com/NijoP/electronics-agent-kit-new-prototype/pull/164) M4.4, [#166](https://github.com/NijoP/electronics-agent-kit-new-prototype/pull/166) M4.5, [#179](https://github.com/NijoP/electronics-agent-kit-new-prototype/pull/179) M4.6 (stacked on #164) |
| Schematic pin-level verification, ERC gate | [#176](https://github.com/NijoP/electronics-agent-kit-new-prototype/pull/176) M6.3, [#177](https://github.com/NijoP/electronics-agent-kit-new-prototype/pull/177) M6.5 |
| Electrical rule coverage, spacing tables | [#180](https://github.com/NijoP/electronics-agent-kit-new-prototype/pull/180) M8.1 (stacked on #164), [#181](https://github.com/NijoP/electronics-agent-kit-new-prototype/pull/181) M8.2 |
| Thermal, mechanical, DFM profile | [#182](https://github.com/NijoP/electronics-agent-kit-new-prototype/pull/182) M8.4, [#183](https://github.com/NijoP/electronics-agent-kit-new-prototype/pull/183) M8.6, [#184](https://github.com/NijoP/electronics-agent-kit-new-prototype/pull/184) M8.7 |
| Unified Checks workspace, independent proposal verification | [#185](https://github.com/NijoP/electronics-agent-kit-new-prototype/pull/185), [#186](https://github.com/NijoP/electronics-agent-kit-new-prototype/pull/186) M8.8, [#187](https://github.com/NijoP/electronics-agent-kit-new-prototype/pull/187) M8.9 |
| Multilayer routing, planes | [#150](https://github.com/NijoP/electronics-agent-kit-new-prototype/pull/150), [#151](https://github.com/NijoP/electronics-agent-kit-new-prototype/pull/151), [#153](https://github.com/NijoP/electronics-agent-kit-new-prototype/pull/153), [#154](https://github.com/NijoP/electronics-agent-kit-new-prototype/pull/154), [#162](https://github.com/NijoP/electronics-agent-kit-new-prototype/pull/162) M7.6 (one stack) |
| Pair-aware routing, impedance | [#163](https://github.com/NijoP/electronics-agent-kit-new-prototype/pull/163) M7.7, [#171](https://github.com/NijoP/electronics-agent-kit-new-prototype/pull/171) M7.9 |
| RF keep-out, antenna, return path | [#170](https://github.com/NijoP/electronics-agent-kit-new-prototype/pull/170), [#172](https://github.com/NijoP/electronics-agent-kit-new-prototype/pull/172) M7.8 |
| Placement and stitching checks | [#173](https://github.com/NijoP/electronics-agent-kit-new-prototype/pull/173) placement DRC, [#174](https://github.com/NijoP/electronics-agent-kit-new-prototype/pull/174) M7.10 |
| Acceptance suite, route benchmark (Journey D) | [#175](https://github.com/NijoP/electronics-agent-kit-new-prototype/pull/175) M7.11, M7.12 |
| Library candidates | [#165](https://github.com/NijoP/electronics-agent-kit-new-prototype/pull/165) M5.1, M5.6, M5.7 |
| Install, update, release | [#167](https://github.com/NijoP/electronics-agent-kit-new-prototype/pull/167) M10.5 |

**ADR number collisions between two lanes.** The router stack (#170 to #177, on top of the M7.6
stack) and the engineering-rules PRs (#164, #166, #179 to #181) claim the same ADR numbers (as the PR titles give them):
0061 (#171 and #164), 0062 (#172 and #166), 0063 (#173 and #179), 0064 (#174 and #180) and 0065
(#177 and #181). One lane must renumber as they land. Schema versions v12 to v15 run in sequence
inside the router stack (#171 to #174). Whether the other lane also changes the schema is UNKNOWN
(not read).

## Acceptance journeys (brief §14)

No journey has run end to end. A journey passes only when every step runs in one recorded session,
with its evidence linked here.

| Journey | State | Evidence today | Blockers |
|---|---|---|---|
| **A** Embedded sensor board: intake, domain, candidates, pin maps, schematic, ERC, place/route, power checks, DRC, draft package | NOT STARTED | Pieces only: intake and classifier (M4.2/M4.3, CI VERIFIED, `m4-requirements.json`); editor and output scenarios (`p1-pcb-flow.json`, `d3-output.json`) | No reference design (M9.5). Pin-map verification (M5.5) and LCSC sourcing (M5.2) are incomplete. No block planning (M6.1-M6.3). |
| **B** Power board: topology constraints, trace/via sizing, spacing, thermal, voltage drop, approvals | NOT STARTED | DRC-027 via current, DRC-028 voltage drop (M8.3 parts, CI); insulation DRC-002 (#141) | Thermal (M8.4) incomplete; tables not checked against the standards; old board PR [#10](https://github.com/NijoP/electronics-agent-kit-new-prototype/pull/10) held (hardware restriction) |
| **C** RF board: overlays, RF-aware placement and routes, impedance rules, honest unsupported EM | NOT STARTED | Domain overlays classified (M4.3); reference-plane limits schema v10 (#155) | M7.8 and M4.4 (#164, PR CI red) incomplete; no RF reference board |
| **D** Dense multilayer diff-pair board: stack-up, constrained pads, pairs, skew, vias, keep-outs, per-net clearance, the #142 failure class | IN PROGRESS | The #142 board passes on `main` (M7.4/M7.5 `*`, ci 45880446742): empty ratsnest, no shorts, zero DRC errors | Push-and-shove and pair-aware routing across layers (M7.6 stack, M7.7 #163) not merged; diverse suite (M7.11) not started |
| **E** Multi-agent engineering task: scout/ship delegation, evidence, one proposal, approval, engine apply, re-check | NOT STARTED | Proposal and propose mode (ADR-0051, `g4-proposal.json`); WEFT review (`w3-weft-review.json`); Agents workspace (M2.1/M2.2) | Task contracts and scout/ship (M0.3, M3.1, M3.2) not started; no real CLI run (M2.3/M2.4) |
| **F** Recovery and audit: kill/restart an agent or the app; ledger, status, proposal, revision and approvals reconcile | NOT STARTED | Journal reconciliation and the persisted UNKNOWN_OUTCOME block (`eak-runtime` tests); durable sessions (#152) | Restart reconciliation of tasks (M3.5) incomplete; no kill-and-restart test in CI (M11.2) |

## Keeping this file honest

- Update a cell only with a link to its record (PR, main `ci` run, ui-evidence run or a review).
  Otherwise leave it as it is, or write UNKNOWN.
- A real-window pass on the Linux CI runner is not a Windows or macOS desktop pass.
- When a roadmap goal changes state, change its row here in the same milestone update.

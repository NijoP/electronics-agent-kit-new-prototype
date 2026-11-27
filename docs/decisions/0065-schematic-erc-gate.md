# ADR-0065: A required schematic_erc gate in the gate report
- **Date:** 2026-11-27
- **Status:** Accepted (roadmap M6.5, "extend ERC coverage and gate traceability").
- **Context:** `gates::evaluate` (ADR-0021) traced only the part-stress ERC rules
  (ERC-011, ERC-022..024) into a gate (`part_ratings`). The connectivity, driver,
  annotation, label, bus, pin-conflict and decoupling rules (ERC-001..010, 012..021) fed no
  gate. Their errors already blocked a package through the supplied ERC report
  (`release_gates_with_footprints`), but the gate report, the lifecycle's
  `required_gates_pass` and the harness `run_gates` said nothing about them. The M6 gate needs
  every required ERC gate to be evaluated.

## Decision
- **New gate.** `schematic_erc` is **required**. It covers every rule in the ERC report that
  is not a part-stress rule (`stress::rules()` and ERC-011), so a new ERC rule is traced
  without editing the list.
  - It FAILs on any error finding of those rules, with the finding ids as evidence.
  - It is UNKNOWN when any of those rules is UNKNOWN.
  - It is UNKNOWN when the project has no schematic symbols ("ERC evaluated nothing"), never
    PASS.
  - The rule configuration applies as for every gate: a disabled rule makes it NOT_RUN, and
    the gate uses the default severity.
- **Lifecycle.** The SchematicEngineering stage gets the exit criterion
  `gate.schematic_erc`.
- **Not changed:**
  - `GateReport`'s shape, so no IR or schema change;
  - the ERC rules themselves.

## Consequences
- A project with no schematic symbols now has one more required gate that is not PASS. PCB-only
  boards could never reach the release-candidate label anyway, because the package also needs
  an ERC report.
- The gate count of a report grows by one. Desktop code that lists gates reads them from the
  report.
- Tests: `eak-validation/tests/erc_gate.rs` (PASS on the reference schematic, FAIL on ERC-007,
  UNKNOWN without a schematic) and `gates.rs` `empty_project_never_passes`.

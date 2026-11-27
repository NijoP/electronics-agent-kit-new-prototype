# ADR-0061: Schema v12: the single-ended impedance tolerance of a net class
- **Date:** 2026-11-27
- **Status:** Accepted (approved by the first mate for task eak-m76-planes, inbox 011, roadmap
  M7.9: an additive, optional, serde-default net-class field).
- **Context:** Since schema v8 (ADR-0055), a net class can declare a single-ended target
  impedance (`target_z0_ohm`). Differential pairs carry both a target and a tolerance
  (`zdiff_tolerance_pct`), and DRC-026 judges them against it. A single-ended target had no
  tolerance, so no rule could say PASS or FAIL. Reporting against a built-in tolerance would
  invent a design value. `NetClass` is a shared IR type, so the change is recorded here.

## Decision
- **New field.** `eak_core::NetClass` gets `z0_tolerance_pct: Option<f64>`. It is
  `#[serde(default)]` and left out of the file when `None`. Absent means undeclared.
- **Validation.** `eak_core::integrity` refuses a declared tolerance that is not positive.
- **DRC-034 (single-ended impedance, `eak-validation/src/z0.rs`).** Each track on a net whose
  class declares `target_z0_ohm` is estimated with `eak_engineering::impedance::z0` (IPC-2141A
  closed form, on the track's own layer of the stack-up).
  - Inside `target ± tolerance`: PASS. Outside: ERROR, giving the measured and required values.
  - No tolerance declared, or a layer the model cannot estimate (for example, no reference
    plane): UNKNOWN, naming the missing input. Never PASS.
  - No track on a net with a target: NOT_APPLICABLE.
- **Commands and tools.** `UpsertNetClass` carries the whole class, so no new command is needed.
  The agent tool schema for a net class lists `z0_tolerance_pct` as a nullable number.
- **Migration v11 → v12.** Only the version number changes, because absent means undeclared,
  which is exactly the v11 meaning. v11 builds refuse a v12 file; otherwise they would silently
  drop the declared tolerance.

## Options considered
- **A fixed built-in tolerance (for example ±10 %).** Rejected: it would report PASS against a
  number nobody declared.
- **Reusing `zdiff_tolerance_pct` of a pair.** Rejected: single-ended nets usually have no pair.
- **A per-layer tolerance.** Not needed yet. The class value applies on every layer.

## Consequences
- A board with a declared single-ended target and no tolerance now shows DRC-034 UNKNOWN. That
  is a release blocker until the tolerance is declared, as intended.
- Tests: `migrate.rs` `v12_impedance_tolerance_migrates_and_round_trips`, and
  `eak-validation/tests/z0.rs` (PASS, FAIL, UNKNOWN without a tolerance, UNKNOWN on two layers,
  NOT_APPLICABLE without a target).

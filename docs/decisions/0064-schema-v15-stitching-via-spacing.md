# ADR-0064: Schema v15: the largest stitching-via spacing
- **Date:** 2026-11-27
- **Status:** Accepted (standing rule, inbox 011: additive optional serde-default IR fields with
  an ADR and tests need no separate decision; roadmap M7.10).
- **Context:** M7.10 asks for plane and stitching checks. `StitchZones` places stitching vias,
  but no rule checked whether the overlapping pours of a net are stitched densely enough. How
  dense is a design choice that depends on frequency and current, so EAK must not assume a
  value.

## Decision
- **New field.** `Constraints.stitch_max_spacing: Option<Nm>`. It is `#[serde(default)]` and
  left out of the file when `None`.
- **Validation.** Integrity refuses a value that is not positive.
- **Command.** `SetEngineeringInputs` gains `stitch_max_spacing: Option<Option<Nm>>`. Omitted
  keeps the value, `null` clears it and a number sets it, the same as ADR-0059. The agent tool
  schema lists it as nullable nm.
- **DRC-037 (stitching-via spacing).** Where a net's zone fills overlap on two layers, every
  point of the overlap is checked against the declared spacing. Points are sampled every 1 mm
  on the 0.1 mm fill raster.
  - A point farther from every via of that net spanning both layers is a WARNING, giving the
    measured and required distance.
  - Overlaps with no spacing declared: UNKNOWN, naming the input, never PASS.
  - No overlaps: NOT_APPLICABLE.
- **Fixture.** `declare_check_inputs` declares 5 mm as fixture design data.
- **Migration v14 → v15.** Only the version number changes.

## Consequences
- Limits:
  - the check measures distance to a via, not current sharing or inductance;
  - the 1 mm sample can miss a narrower unstitched sliver;
  - blind and buried vias count only when they span both layers.
- Tests: `migrate.rs` `v15_stitch_spacing_migrates_and_round_trips`, and
  `eak-validation/tests/stitching.rs` (UNKNOWN, PASS, WARNING, NOT_APPLICABLE).

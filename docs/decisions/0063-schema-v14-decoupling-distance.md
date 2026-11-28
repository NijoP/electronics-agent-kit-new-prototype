# ADR-0063: Schema v14: the largest decoupling-capacitor distance
- **Date:** 2026-11-27
- **Status:** Accepted (standing rule, inbox 011: additive optional serde-default IR fields with
  an ADR and tests need no separate decision; the inbox 014 fix asked that the decoupling limit
  not be an invented default).
- **Context:** DRC-036 checks that each decoupling capacitor sits near the IC supply pad it
  serves. The placement analysis uses an internal 2 mm value (`placement_intel::DECAP_MAX_MM`,
  ported from DESK). That value is not a standard and not a project decision, so a verification
  rule must not judge against it.

## Decision
- **New field.** `Constraints.decap_max_distance: Option<Nm>` holds the largest centre-to-pad
  distance. It is `#[serde(default)]` and left out of the file when `None`.
- **Validation.** Integrity refuses a value that is not positive.
- **Command.** `SetEngineeringInputs` gains `decap_max_distance: Option<Option<Nm>>`. Omitted
  keeps the value, `null` clears it and a number sets it, the same as the ADR-0059 limits. The
  agent tool schema lists it as nullable nm.
- **DRC-036.** With a declared distance, a capacitor farther from the nearest IC pad on its
  supply net is a WARNING, giving the measured and required values. With no distance declared
  and decoupling capacitors present, the rule is UNKNOWN and names the input, never PASS. With
  no decoupling capacitor, it is NOT_APPLICABLE.
- **Fixture.** `eak_runtime::fixtures::declare_check_inputs` declares 2 mm as fixture design
  data, the same way it declares the other check inputs.
- **Migration v13 → v14.** Only the version number changes, because absent means undeclared.

## Consequences
- A board with decoupling capacitors and no declared distance shows DRC-036 UNKNOWN. That is a
  release blocker until the distance is declared.
- The placement analysis keeps its internal 2 mm target for AutoPlace. That target is a
  placement aim, not a verification result.
- Tests: `migrate.rs` `v14_decap_distance_migrates_and_round_trips`, and
  `eak-validation/tests/placement.rs` (PASS within, WARNING beyond, UNKNOWN undeclared,
  NOT_APPLICABLE without capacitors).

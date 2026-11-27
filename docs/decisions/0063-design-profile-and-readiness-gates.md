# ADR-0063: Design profile from confirmed and derived values, and readiness enforced in the gates
- **Date:** 2026-11-27
- **Status:** Accepted (execution brief §7.2 B/D, §8.1, roadmap M4.6; task eak-eng-rules).
  Builds on ADR-0057 (requirement record and operation table), ADR-0060 (domain classes) and
  ADR-0061 (rule composition; this change is stacked on it).
- **Context:** ADR-0057 left readiness advisory: no engine refused an operation on it. The DESK
  study (§3.1-§3.4) shows DESK's compiled profile let a BLOCKING rule that was not evaluated
  through. M4.6 asks for a design profile compiled from confirmed and derived values only, with
  readiness enforced. The gate report is a shared contract, so the new gate is recorded here.
  There is no EAK-IR change: the profile is a validation artifact, recomputed per revision.

## Decision
- **`eak_validation::profile::compile(p)`** produces a `DesignProfile` bound to
  `project_id`, `revision` and `input_sha256` (`is_current_for`). It contains:
  - `values`: only entries that are CONFIRMED, or DERIVED at level firm, with value, source and
    `derived_from`;
  - `excluded`: every other recorded entry with its reason: NEEDS_CONFIRMATION, DERIVED from a
    value that is not firm, unresolved conflicts, or no value. NOT_APPLICABLE is a decision without
    a value and is neither;
  - the active archetypes and overlays, the composed rules (ADR-0061), and per-operation
    readiness with the missing paths;
  - `status`:
    - BLOCKED: any operation not ready, no archetype applying, a class not firm, or a weakened
      required rule;
    - REVIEW_REQUIRED: otherwise, while uncovered domain concerns exist;
    - READY: otherwise;
  - `profile_sha256` over values, classes, composed rules and registry version.
- **Readiness in the gates (`readiness_gates`).**
  - New required gate `requirements_ready`: PASS only when every operation of the record is ready.
    Otherwise UNKNOWN, naming the missing values (at most five per operation, then a count).
  - While a safety class applies (ac_mains_hv, high_voltage, galvanic_isolation) and SafetySpacing
    is not ready, `clearances` is never PASS.
  - While a power class applies (dcdc_power, battery_bms, motor_control, high_current) and
    PowerSizing is not ready, `electrical_constraints` is never PASS.
  - Because the release flow blocks on every required gate, a board whose requirements are not
    firm stays DRAFT.
- **Persistence.** The harness Validation tool `compile_design_profile` (CLI `eak profile`) stores
  the profile as `evidence/PROFILE-rNNNNNN.json` beside the check reports.

## Consequences and limitations
- Not implemented: cross-field consistency, comparison of profile values with the declared net
  constraints, and a recorded review of uncovered concerns. REVIEW_REQUIRED can therefore not
  become READY for a board with an active class.
- The operation table is EAK's own (ADR-0057), not a standard.
- The engine does not refuse commands on readiness; enforcement is in the gates, which the
  release flow and the agents read.

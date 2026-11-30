# ADR-0076: Bench measurements compared with predictions, stored nowhere
- **Date:** 2026-11-28
- **Status:** Accepted (roadmap M9.8 software increment; task eak-eng-rules). New report type
  `eak_validation::bench::BenchReport` and a harness read tool, so it needs this ADR. No EAK-IR
  change.
- **Context:** M9.8 asks EAK to compare its predictions with what a fabricated board measures.
  No board exists: M9.6/M9.7 are BLOCKED. Keeping measurements and rework lessons in the
  project needs an IR decision, which is pending (status key `eak-eng-rules-ir-m98`).
  Nothing may fabricate a measurement.

## Decision
- **`eak_validation::bench::compare(p, measurements)`** takes `DropMeasurement` records.
  - Each record is a person's DC drop measurement. Every field is required:
    - board serial, and the revision and EAK-IR hash the board was built from;
    - net and sink pad (`REFDES.PAD`);
    - current, measured volts and the measurement's own ± uncertainty;
    - instrument, operator and time.
  - The prediction is the DRC-028 copper-network resistance from the net's power-output
    pads to that pad, times the measured current.
  - Each record gets one result:
    - `AGREES`: within the measurement's uncertainty;
    - `DISAGREES`: outside it, a discrepancy to explain;
    - `UNKNOWN`: a model input is missing, no single source part, or no path to the pad;
    - `REFUSED`: a board of another revision or hash, or an invalid record.
- **Report status:**
  - `BLOCKED` when no record of this revision was supplied;
  - `MEASURED` otherwise.

  The report lists nets with a declared current and a predicted path that nothing measured.
  It carries the model's source and limitations.
- **Harness read tool `bench_compare`** `{measurements: [...]}` returns the report. An empty
  list is accepted and gives `BLOCKED`. Nothing is written to the project.

## Consequences and limitations
- EAK keeps no measurement and no lesson. The caller holds their records until the IR decision
  lands; then the same records become a project list with a human-only command.
- Only the DC drop is compared. Temperature, ripple, RF and timing have no prediction to
  compare yet.
- The records are the supplier's. EAK checks that they are well formed and bound to the
  revision, not that they are true.

## Addendum (2026-11-28)
ADR-0077 stores the measurements in the project (schema v12) and moves `DropMeasurement` to
`eak-core`; `compare` takes the recorded ones first, then the supplied ones.

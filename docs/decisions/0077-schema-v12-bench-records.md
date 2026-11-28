# ADR-0077: Schema v12: bench measurements and lessons a person recorded
- **Date:** 2026-11-28
- **Status:** Accepted (roadmap M9.8; task eak-eng-rules). The IR change was approved by
  firstmate on 2026-11-28 under the standing rule: additive, optional, serde-default, migration
  and round-trip test, human-actor-only, never seeded. Builds on ADR-0076. Schema and ADR numbers
  are renumbered at push time to the next free ones after what has landed.
- **Context:** ADR-0076 compares bench measurements with predictions but keeps none. M9.8 also
  asks EAK to record rework and failure lessons. Both are records of what a person did with a
  physical board. Agents must not create them, and nothing may seed them.

## Decision
- **IR (schema v12):** `Project.bench: BenchLog` (`eak-core/src/bench.rs`). It is omitted from
  the file when empty. It holds:
  - `measurements: Vec<RecordedMeasurement>`: the person's `DropMeasurement` as given, plus the
    revision and time EAK recorded it at;
  - `lessons: Vec<Lesson>`: id, kind (`rework` / `failure` / `observation`), text, optional board
    serial, finding ids, author, and the revision and time recorded.
- **Migration v11 → v12:** only the version number changes. An absent log means nothing is
  recorded, exactly the v11 meaning. A v12 file is refused by v11 builds, which would silently
  drop the records. Round-trip test: `migrate.rs` `v12_bench_log_migrates_and_round_trips`.
- **Commands** (class `ReversibleLocal`, undoable):
  - `RecordBenchMeasurement { measurement }` refuses:
    - an ill-formed record (no serial or operator, a current that is not positive, non-finite
      values or a negative uncertainty);
    - a board from a revision later than the project's.
  - `RecordLesson { kind, text, board_serial?, finding_ids, author }` needs its text and author.
  - Both are human-only (`command::human_only`). An agent's call is refused with `precondition`,
    whatever its approval.
- **Comparison:** `bench::compare` now compares the recorded measurements, then the supplied
  ones, and lists the lessons.
  - A measurement binds to the design, not the current revision number. The project is rebuilt
    at the board's revision, with its bench log as it stood then. It must hash to the board's
    `input_sha256`.
  - So recording measurements and lessons does not invalidate a board's comparison. Any design
    edit since does: the comparison is `REFUSED`, while the record stays.

## Consequences and limitations
- EAK still measures nothing. The records are a person's, checked for form and binding only.
- Desktop surface (M9.8 UI): the Bench panel in the Manufacturing side view reads the read-only
  IPC `bench_report` (`compare` with nothing supplied, plus the recorded measurements as entered)
  and records through `execute_command`, as the person named in the panel. "Built from this
  revision" copies the revision and EAK-IR hash the engine reports; the person asserts it. The
  commands are also reachable from the CLI, harness and MCP command tools
  (where an agent is refused).
- `docs/REQUIREMENTS_TRACEABILITY.md` INT-04 counts 101 command tools.

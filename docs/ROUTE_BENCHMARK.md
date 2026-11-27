# Route determinism and performance benchmark (M7.12)

**State:** harness IMPLEMENTED, NOT VERIFIED. No measured numbers are recorded here yet. They come
only from a CI run, never from estimates.

## What is measured
`crates/eak-validation/tests/route_benchmark.rs` takes the shared fixture board at 2, 4 and 6
copper layers (`eak_runtime::fixtures`), removes its tracks and vias, and auto-routes it twice
in one process.
- **Determinism (asserted).** Both results must serialise to identical JSON.
- **Cost (reported, not judged).** One `EAK-BENCH` JSON line per board gives:
  - connections, routed and failed;
  - total track length and via count;
  - grid pitch;
  - the wall time of each run, in ms.

No speed threshold is asserted, because none is declared.

## How to record results
Copy the `EAK-BENCH` lines from the `cargo test` log of a green CI run on `main` into the table
below, naming the run ID and the runner (OS, CPU class). Wall time depends on the runner, so
compare only within one runner type.

| CI run | Runner | Board | Connections | Routed | Failed | Track length (mm) | Vias | ms (1st) | ms (2nd) |
|---|---|---|---|---|---|---|---|---|---|
| (none yet) | | | | | | | | | |

## Limits
- Three fixture boards only. The acceptance boards (`acceptance_route.rs`,
  `acceptance_planes.rs`, the RF board in `advanced_route.rs`) are checked for quality, not
  timed.
- Determinism is checked within one process. Cross-platform equality is covered only by the
  platform CI jobs, each running the same assertion.

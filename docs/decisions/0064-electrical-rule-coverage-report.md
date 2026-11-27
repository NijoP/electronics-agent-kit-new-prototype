# ADR-0064: Electrical rule coverage report with explicit UNKNOWN and NOT_IMPLEMENTED rows
- **Date:** 2026-11-27
- **Status:** Accepted (roadmap M8.1, first increment; brief §8.2; task eak-eng-rules). Stacked on
  ADR-0061 (rule registry and composition).
- **Context:** The ERC and DRC reports each carry per-rule states and a free-text
  `not_implemented` list, but nothing showed the electrical coverage of a revision in one place.
  Unimplemented checks and uncovered domain concerns were easy to miss next to a page of PASS
  rows. M8.1 asks for explicit UNKNOWN and NOT_IMPLEMENTED reporting.

## Decision
- **`eak_validation::coverage::electrical(p)`** returns one row per electrical concern, bound to
  the revision and input hash:
  - every ERC rule, and the electrical DRC rules `ELECTRICAL_DRC` (DRC-002, 003, 004, 008, 010, 014,
    018, 024-028), as `EVALUATED` with the report's state and reason, the rule's source and its
    source state (ADR-0061). A rule the report does not state is UNKNOWN;
  - a `NOT_IMPLEMENTED` row for every item of the ERC and DRC `not_implemented` lists, and for
    every uncovered concern of an active domain class.
- `counts` per state, and `complete` is false while any NOT_IMPLEMENTED row exists.
- The statement says a PASS row means only that the implemented rule found nothing among the
  objects it evaluated.
- Surfaces: harness read tool `electrical_coverage`, CLI `eak coverage`.
- Existing rule states are unchanged. A rule with nothing in scope still reports PASS, as
  existing tests pin (for example ERC-025 with no declared dissipation). Distinguishing "nothing
  in scope" from "checked and clean" per rule changes a shared report contract, so it is left for
  a later increment that needs a decision.

## Consequences and limitations
- The electrical DRC set is EAK's own classification of its rules.
- NOT_IMPLEMENTED rows come from the reports' own lists and the overlay table; a check nobody
  listed is not shown.

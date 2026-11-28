# ADR-0063: Schema v14: structured BOM approvals, a person's decision per BOM line with the snapshot it covers
- **Date:** 2026-11-28
- **Status:** Accepted (roadmap M5.8, the structured BOM approvals; task eak-m5). Builds on
  ADR-0057 and ADR-0060 (person-only decisions) and ADR-0051 (proposals).
- **Numbering:** main is at schema v11 and ADR-0060. Schema v12 and v13 and ADR-0061 and ADR-0062
  are allocated to other open work (the firstmate allocation for this lane), so this change takes
  v14 and ADR-0063. This build does not know the content of v12 or v13, so it refuses those files
  rather than drop data it cannot read. The migration chain is joined to theirs when they land.
- **Context:** M5.8 asks for structured BOM approvals. The BOM is computed from the schematic and
  the project library (`eak-manufacturing::bom`), and nothing recorded who accepted which part for
  which line. A decision that is not tied to what it was about stays valid after the part changes,
  which is a fictional approval. `Project` and `Command` are shared contracts, so the change is
  recorded here.

## Decision
- **The record (v14).** `Project.bom_approvals: Vec<BomApproval>` holds at most one decision per
  BOM line, sorted by line. It is `#[serde(default)]` and omitted when empty, so a v11 file has
  none, which is exactly the v14 meaning: no line is approved.
  - A **BOM line** is one component definition at one symbol value, the grouping the manufacturing
    BOM uses (`eak_core::bom_approval::line_keys`).
  - A `BomApproval` has the line key, a `decision` (`approved` or `rejected`), the `approver` (the
    person), an optional `note`, the engine time `at_unix_ms`, the `revision` it committed as, and
    `line`: a snapshot of the line when the decision was made.
  - The snapshot has the sorted designators, manufacturer, MPN, supplier part numbers (offers, plus
    the legacy `distributor` field when no offer for that supplier exists), footprint name and
    datasheet reference.
  - Stock and price are not part of the snapshot. They change without the part changing, and their
    freshness is the sourcing report's concern (M5.9). An approval says nothing about availability.
- **State is derived, never stored.** `bom_approval::state` compares the snapshot with the line as
  it is now:
  - `unapproved`: no decision is recorded.
  - `approved` or `rejected`: a person decided on the line exactly as it is now.
  - `stale`: a person decided on the line as it was. `changed` names what differs (designators,
    manufacturer, mpn, supplier_parts, footprint, datasheet). A stale line is **not approved**.
  - `orphaned`: a decision is recorded for a line no longer in the schematic.
  - Only `approved` counts as approved (`ApprovalState::is_approved`).
- **Integrity:** the list is sorted with one decision per line, every decision names an approver
  and at least one designator, and an approval has the manufacturer and MPN it approves.
- **Commands** (both EngineeringImpacting, one undo step each, `bom_approvals` is a whole-value
  delta section):
  - `RecordBomApproval{component_id, value, decision, approver, note}` snapshots the current line
    and records the decision, replacing an earlier one for the line.
    - A blank approver is refused.
    - A line no schematic symbol uses is not found.
    - A component missing from the project library is refused.
    - Approving a line without a manufacturer and MPN is refused. Rejecting it stays possible.
    - Recording the same decision by the same person for an unchanged line is no change.
    - Approving a line without a supplier part number warns that the approval covers the part
      choice, not where to buy it.
  - `RevokeBomApproval{component_id, value}` removes the decision. With none recorded it is not
    found.
- **Person-only.** `engine::human_only` refuses both commands from an agent, also inside a batch.
  Proposals (ADR-0051) are applied under the agent's identity with the person's approval, so a
  decision cannot travel in a proposal either: the person records it in EAK. This is the rule
  `ResolveRequirementConflict` follows (ADR-0060).
- **Read surface.** The read tool `get_bom_approvals` (eak-intelligence, so the in-app AI, the
  harness and MCP all have it) and `eak bom approvals` return every line with its current
  snapshot, state and recorded decision. They also return `all_approved` (the schematic has lines
  and every one is approved now) and the `orphaned` count. The agent tools for both commands
  carry the person-only rule in their descriptions.

## Options considered
- **Store an approved flag on the component definition.** Rejected: one definition can sit on
  several lines (values), and a flag does not say what was approved, so a later part change would
  keep it.
- **Store the decision with a hash of the line.** Rejected: a hash says *that* the line changed,
  not *what* changed. The snapshot is small and lets the report name the difference.
- **Let an agent record approvals that a person confirms later.** Rejected: an approval is a
  person's decision about the part choice. The AI never self-certifies.

## Consequences
- A BOM line is approved only while it is exactly what a person approved. Editing the part,
  footprint, supplier part number or designators makes the decision stale, without any command
  having to clear it.
- A v14 file is refused by older builds, which would silently drop the decisions.
- Not done here:
  - Decisions do not gate the manufacturing export or the release gates yet.
  - (Addendum, `fm/eak-m5-8c`.) The desktop app shows every line's state through the read-only
    `bom_approvals` IPC (`BomApprovalPanel`, Manufacturing side view). A person approves, rejects or
    revokes there through `execute_command`, under the name the requirements panel also uses.
  - Proposals cannot carry a suggested decision.
  - Passive derivation records (M5.8, `eak-engineering::passive`) are not stored in the project.

## Source requirement
Execution brief M5.8 (passive derivation records and structured BOM approvals) and the M5 gate (a
real BOM assembled from sourced candidate records with procurement statuses and no fictional
availability claims). AGENTS.md: the AI never self-certifies, and every mutation goes through
`Engine::execute`.

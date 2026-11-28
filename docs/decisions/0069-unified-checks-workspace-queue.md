# ADR-0069: Unified checks workspace queue with object links and stateless remediation tracking
- **Date:** 2026-11-27
- **Status:** Accepted (roadmap M8.8, backend increment; task eak-eng-rules). The desktop Checks
  workspace UI is out of this task's scope and is not changed.
- **Context:** Findings were spread across four reports. Rules that could not run (UNKNOWN,
  awaiting approval, disabled) appeared only as rule states, away from the findings, so a clean
  finding list could hide missing inputs. There was no way to tell which items a change resolved.

## Decision
- **`eak_validation::workspace::build(p)`** returns one queue for the revision:
  - every ERC, DRC, MECH and DFM finding (built-in profile), with its id, rule, rule state,
    severity, message, objects, location, suggested fix and next **action**: `FIX_DESIGN` for
    errors and warnings, `NOTE` for info;
  - one item `<rule_id>-state` for each rule that is UNKNOWN (`PROVIDE_INPUT`), needs approval
    (`HUMAN_REVIEW`) or is disabled (`REVIEW_DISABLED_RULE`), with the report's reason;
  - items sorted by urgency: errors, unevaluated rules, warnings, notes;
  - `by_object`, an index from object id to item ids for cross-probing, and counts per action;
  - every report's not-implemented list.
- **`compare(previous_ids, now)`** splits ids into resolved, persisting and new. Finding ids are
  stable (`report::finding_id`), so the caller keeps the earlier ids and nothing is stored.
- Surface: harness read tool `checks_workspace` with optional `previous_ids`.

## Consequences and limitations
- There are no waivers or acknowledgements. Persisting a remediation decision needs an IR
  record and its own decision.
- Gates are not in the queue; `run_gates` remains their surface.
- DFM uses the built-in profile only (ADR-0068).

## Addendum: desktop surface (M8.8 UI)
- Read-only IPC `checks_workspace(previous_ids?)` returns the workspace and, when ids are given,
  the remediation. No write path; nothing is stored.
- `ChecksWorkspace.tsx`, registered as the EDA view `checks` (`workspaces/checks.workspace.tsx`).
  While it is registered the navigation rail's Checks item opens it in place; without it the item
  keeps showing the Findings tab. A non-3D view tab gets the common menus, not the 3D set.
- The baseline is the first load (or the revision the person sets) and lives in the view only;
  every later revision is read against it.
- "Show" opens an item the way the Findings panel opens a finding (`WorkspaceContext.showFinding`,
  a frontend-only registry field).

# ADR-0070: Independent verification verdict and gate delta on proposal reviews
- **Date:** 2026-11-27
- **Status:** Accepted (roadmap M8.9 increment; task eak-eng-rules). Extends ADR-0051.
- **Context:** A proposal review recomputes the ERC and DRC result on a copy. It did not:
  - recompute the gates, so MECH, DFM, power, stack-up and readiness effects went unseen;
  - give a single verdict, so a reviewer had to read every delta to tell whether the proposal
    made the design worse.

## Decision
- `Review` gains two fields, both recomputed on every call and never stored:
  - **`gates`**: each gate whose state differs between the project and the copy, evaluated with
    the built-in fabrication profile. Each entry carries required/advisory, before, after and
    the copy's reasons.
  - **`verification`**: EAK's verdict.
    - `NOT_VERIFIED` when the review has a problem (stale, failing, empty, bad selection) or
      nothing was checked.
    - `REGRESSES` on any new error finding, any rule newly UNKNOWN, or any gate that gets worse
      (PASS → UNKNOWN/NOT_RUN → FAIL), each named in `reasons`.
    - `NO_REGRESSION_FOUND` otherwise. Its `basis` says this covers implemented checks only and
      does not prove the proposal correct.
- The agent's rationale stays labelled `assumed`. The verdict never reads it.
- The desktop review dialog (`ProposalReviewDialog.tsx`, M8.9 UI) shows the verdict first, with
  its reasons, the gates the selection changes and the basis. NO_REGRESSION_FOUND reads "no
  regression found by EAK's implemented checks (not a proof the proposal is correct)", never a
  pass; a NOT_VERIFIED verdict whose reason is the review problem points to it. No IPC change.

## Consequences and limitations
- A review now evaluates the gates twice (project and copy), so it is slower.
- Applying is unchanged: a person still applies, whatever the verdict. Refusing to apply a
  `REGRESSES` proposal would be a policy change that needs its own decision.
- Engineering numbers in a proposal's text are not parsed. Only the design delta is checked.

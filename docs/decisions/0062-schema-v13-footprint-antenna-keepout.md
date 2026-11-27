# ADR-0062: Schema v13: a footprint-carried antenna keep-out
- **Date:** 2026-11-27
- **Status:** Accepted (approved by the first mate for task eak-m76-planes, inbox 011/012,
  roadmap M7.8; the library lead was notified of the file list).
- **Context:** Modules with an integrated antenna need copper and parts kept off every layer
  under the antenna. Before v13, EAK-IR could only express that as a keep-out region the
  engineer draws by hand (DRC-021). DRC-033 (M7.8 increment 1) could only check that such a
  region touches the part. `FootprintDef` is a shared library/IR type, so the change is recorded
  here.

## Decision
- **New field.** `eak_core::FootprintDef` gets `antenna_keepout: Option<Rect>`. It is
  footprint-local and unrotated, in the top-side view. It is `#[serde(default)]` and left out of
  the file when `None`, which means the footprint carries none.
- **Source of the data.** The keep-out comes only from the part's datasheet, recorded with the
  document and section. It is never derived from memory or invented.
  - Built-in ESP32-C3-MINI-1: the repo records only the antenna depth (the top 5.4 mm, datasheet
    v2.2), not the module outline the depth is measured from. Its footprint therefore keeps
    `antenna_keepout: None`, and DRC-033 stays on the declared-region path for it. This is a
    listed limitation.
- **Validation.** `ComponentDef::validate`, run by integrity, refuses a keep-out without area.
- **DRC-033.**
  - With a footprint keep-out: any other object's copper (tracks, vias, zone outlines, other
    parts' pads) on any layer that reaches into the placed keep-out is an ERROR. Placing mirrors
    X on the bottom side, then rotates and translates.
  - Without one, for a part whose library name mentions an antenna: a declared all-layer
    keep-out region touching the part gives PASS (DRC-021 enforces the region). No region gives
    UNKNOWN, naming the part, never PASS.
- **Migration v12 → v13.** Only the version number changes, because absent means none, which is
  exactly the v12 meaning. v12 builds refuse a v13 file; otherwise they would silently drop the
  keep-out.
- **Desktop.** `apps/desktop/src/types.ts` gains the optional field. The Tauri KiCad helper
  builds footprints with `None`.

## Options considered
- **Only declared regions (M7.8 increment 1).** Kept as the fallback. On its own it relies on
  the engineer to redraw the antenna area for every board.
- **A polygon instead of a rectangle.** Not needed for the module antennas in scope.

## Consequences
- Tests: `migrate.rs` `v13_antenna_keepout_migrates_and_round_trips`, and
  `eak-validation/tests/rf.rs` (footprint keep-out PASS, then FAIL with a track under the
  antenna on Bottom; no keep-out and no region is UNKNOWN; a Top-only region is UNKNOWN; an
  all-layer region is PASS; no antenna part is NOT_APPLICABLE).
- Limitation: no built-in footprint carries the field yet. The ESP32-C3-MINI-1 outline drawing
  (datasheet section) has to be recorded first.

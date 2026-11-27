//! RF (M7.8 increment 1): DRC-033, a placed part with an antenna has a declared keep-out region.
//!
//! Footprint-carried antenna keep-outs (from the part footprint) are NOT IMPLEMENTED: EAK does
//! not know where a module's antenna is, so a module antenna area is only enforced when the
//! engineer declares a keep-out region over it, which DRC-021 then checks. DRC-033 only says
//! whether such a region was declared: a part whose library name mentions an antenna and that no
//! keep-out region (forbidding tracks and copper pours on every layer) touches leaves DRC-033
//! UNKNOWN naming the part, never PASS. Return paths of RF feeds are the reference-plane rules
//! DRC-029..031 on declared high-speed nets.

use crate::planes::Gaps;
use crate::report::{rule, RuleInfo};
use eak_core::geom::{point_in_polygon, Rect};
use eak_core::{Point, Project, RegionObject};

pub(crate) fn rules() -> Vec<RuleInfo> {
    vec![rule(
        "DRC-033",
        "Antenna keep-out declared",
        "every placed part whose library name mentions an antenna is touched by a keep-out region that forbids tracks and copper pours on every layer (the region itself is enforced by DRC-021); footprint-carried antenna keep-outs are NOT IMPLEMENTED, so an undeclared antenna area is UNKNOWN",
        "EAK (M7.8)",
    )]
}

pub(crate) fn check(p: &Project) -> Gaps {
    let mut gaps = Gaps::default();
    let mut parts = 0;
    for fp in p.pcb.footprints.values() {
        let Some(def) = p.library.get(&fp.component_id) else {
            continue;
        };
        if !def.name.to_lowercase().contains("antenna") {
            continue;
        }
        parts += 1;
        let (w, h) = fp.rotation.apply_size(
            def.footprint.courtyard_half_w * 2,
            def.footprint.courtyard_half_h * 2,
        );
        let court = Rect::centered(fp.position, w, h);
        let declared = p.pcb.regions.values().any(|r| {
            r.layers.is_empty()
                && r.forbids(RegionObject::Tracks)
                && r.forbids(RegionObject::Zones)
                && touches(&court, &r.outline)
        });
        if !declared {
            gaps.unknown.push((
                "DRC-033",
                format!(
                    "{} ({}): antenna area not checked: footprint-carried antenna keep-outs are NOT IMPLEMENTED; declare a keep-out region over its antenna (AddRegion forbidding tracks and zones on every layer)",
                    fp.refdes, def.name
                ),
            ));
        }
    }
    if parts == 0 {
        gaps.not_applicable
            .push(("DRC-033", "no placed part with an antenna".into()));
    }
    gaps
}

/// The courtyard and a region outline overlap (a corner or the centre of one inside the other).
fn touches(court: &Rect, outline: &[Point]) -> bool {
    if outline.len() < 3 {
        return false;
    }
    let (a, b) = (court.min, court.max);
    let corners = [
        a,
        Point::new(b.x, a.y),
        b,
        Point::new(a.x, b.y),
        court.center(),
    ];
    outline.iter().any(|&q| court.contains(q))
        || corners.iter().any(|&c| point_in_polygon(c, outline))
}

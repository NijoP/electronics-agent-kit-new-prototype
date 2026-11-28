//! RF (M7.8): DRC-033 antenna keep-out.
//!
//! A footprint that carries an `antenna_keepout` (schema v13, ADR-0062, from the part's
//! datasheet) is checked directly: any other copper (tracks, vias, zones, other parts' pads) on
//! any layer reaching into the keep-out is an ERROR. An antenna part whose footprint carries none
//! (recognised by its library name) falls back to a declared keep-out region, which DRC-021
//! enforces: DRC-033 then only says whether such a region (forbidding tracks and copper pours on
//! every layer) touches the part, and is UNKNOWN naming the part when none does, never PASS.
//! Return paths of RF feeds are the reference-plane rules DRC-029..031 on declared high-speed nets.

use crate::drc::core_to_ring;
use crate::planes::Gaps;
use crate::report::{finding, rule, Finding, RuleInfo, Severity::*};
use eak_core::geom::{point_in_polygon, Rect};
use eak_core::{FootprintInstance, Point, Project, RegionObject, Side};
use eak_engineering::copper::CopperItem;
use std::collections::BTreeSet;

pub(crate) fn rules() -> Vec<RuleInfo> {
    vec![rule(
        "DRC-033",
        "Antenna keep-out",
        "no copper of another object on any layer inside a footprint's antenna_keepout (from the part datasheet); an antenna part whose footprint carries none must be touched by a keep-out region forbidding tracks and copper pours on every layer (enforced by DRC-021), else UNKNOWN",
        "Part datasheet via the footprint (ADR-0062); EAK (M7.8)",
    )]
}

pub(crate) fn check(p: &Project, items: &[CopperItem], f: &mut Vec<Finding>) -> Gaps {
    let mut gaps = Gaps::default();
    let mut parts = 0;
    for fp in p.pcb.footprints.values() {
        let Some(def) = p.library.get(&fp.component_id) else {
            continue;
        };
        if let Some(k) = def.footprint.antenna_keepout {
            parts += 1;
            let ring = world(fp, k);
            let mut seen = BTreeSet::new();
            for it in items.iter().filter(|it| it.object_id != fp.id) {
                let (d, at) = core_to_ring(&it.shape.core, &ring);
                if d - it.shape.radius > 0.0 || !seen.insert(it.label()) {
                    continue;
                }
                let msg = format!(
                    "{} on {} is inside the antenna keep-out of {} ({})",
                    it.label(),
                    it.layer.name(),
                    fp.refdes,
                    def.name
                );
                f.push(
                    finding(
                        "DRC-033",
                        Error,
                        msg,
                        vec![it.object_id.clone(), fp.id.clone()],
                        Some(at),
                    )
                    .key(&format!("{}|{}", it.label(), fp.id))
                    .fix(format!(
                        "Move {} off the antenna area of {} on every layer.",
                        it.label(),
                        fp.refdes
                    )),
                );
            }
            continue;
        }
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
                    "{} ({}): antenna area not checked: its footprint carries no antenna_keepout (footprint-carried keep-out data NOT recorded for this part); declare a keep-out region over its antenna (AddRegion forbidding tracks and zones on every layer)",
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

/// The footprint-local keep-out on the board (bottom side mirrors X, then rotate and place).
fn world(fp: &FootprintInstance, k: Rect) -> Vec<Point> {
    let local = [
        k.min,
        Point::new(k.max.x, k.min.y),
        k.max,
        Point::new(k.min.x, k.max.y),
    ];
    local
        .map(|mut q| {
            if fp.side == Side::Bottom {
                q.x = -q.x;
            }
            fp.position.plus(fp.rotation.apply(q))
        })
        .to_vec()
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

//! Placement quality: DRC-035, every placed part's courtyard lies on the board (inside the
//! outline and off every cut-out). A WARNING, not an error: edge connectors overhang on purpose.
//! Courtyard overlap is DRC-007; decoupling distance is the placement analysis
//! (`eak_engineering::placement_intel`, PLACE-DECAP-DISTANCE).

use crate::planes::Gaps;
use crate::report::{finding, rule, Bound, Finding, RuleInfo, Severity::*};
use eak_core::geom::to_mm;
use eak_core::geom::{point_in_polygon, Rect};
use eak_core::{Point, Project};
use eak_engineering::board::BoardGeometry;
use eak_engineering::placement_intel::{self, Role};

pub(crate) fn rules() -> Vec<RuleInfo> {
    vec![rule(
        "DRC-035",
        "Part on the board",
        "each placed part's courtyard is inside the board outline and off every cut-out (WARNING: an edge connector may overhang on purpose); checked at the courtyard corners and the outline and cut-out vertices",
        "EAK",
    ),
    rule(
        "DRC-036",
        "Decoupling capacitor near its IC",
        "a capacitor from an IC supply net to ground (placement-analysis role) sits within the declared decap_max_distance of the nearest IC pad on that net, centre to pad (WARNING); UNKNOWN while no distance is declared",
        "Project constraints (ADR-0063)",
    )]
}

pub(crate) fn check(p: &Project, geo: &BoardGeometry, f: &mut Vec<Finding>) -> Gaps {
    let mut gaps = Gaps::default();
    if p.pcb.footprints.is_empty() {
        gaps.not_applicable
            .push(("DRC-035", "no placed part".into()));
        return gaps;
    }
    if geo.outline.len() < 3 {
        gaps.unknown
            .push(("DRC-035", "no board outline (DRC-009)".into()));
        return gaps;
    }
    for fp in p.pcb.footprints.values() {
        let Some(def) = p.library.get(&fp.component_id) else {
            continue;
        };
        let (w, h) = fp.rotation.apply_size(
            def.footprint.courtyard_half_w * 2,
            def.footprint.courtyard_half_h * 2,
        );
        let court = Rect::centered(fp.position, w, h);
        let (a, b) = (court.min, court.max);
        let corners = [a, Point::new(b.x, a.y), b, Point::new(a.x, b.y)];
        // Strictly inside, so a vertex on the courtyard edge is not a crossing.
        let inner = court.inflate(-1);
        let off_outline = corners.iter().any(|&c| !point_in_polygon(c, &geo.outline))
            || geo.outline.iter().any(|&v| inner.contains(v));
        let on_cutout = geo.cutouts.iter().any(|cut| {
            corners.iter().any(|&c| point_in_polygon(c, cut))
                || cut.iter().any(|&v| inner.contains(v))
        });
        let what = match (off_outline, on_cutout) {
            (true, _) => "reaches outside the board outline",
            (false, true) => "reaches into a board cut-out",
            _ => continue,
        };
        let msg = format!("part {} ({}) courtyard {what}", fp.refdes, def.name);
        f.push(
            finding("DRC-035", Warning, msg, vec![fp.id.clone()], Some(fp.position))
                .key(&fp.id)
                .fix(format!(
                    "Move {} so its courtyard is on the board, or keep it if it is an edge part meant to overhang.",
                    fp.refdes
                )),
        );
    }
    gaps
}

/// DRC-036: each decoupling capacitor (role from `placement_intel::plan`) within the declared
/// `decap_max_distance` of the nearest placed IC pad on its supply net; UNKNOWN while undeclared.
pub(crate) fn decoupling(p: &Project, f: &mut Vec<Finding>) -> Gaps {
    let mut gaps = Gaps::default();
    let plan = placement_intel::plan(p);
    let mut caps = 0;
    let limit = p.constraints.decap_max_distance;
    for (id, cands) in &plan.anchors {
        if plan.role(id) != Role::DecouplingCapacitor {
            continue;
        }
        let Some(cap) = p.pcb.footprints.get(id) else {
            continue;
        };
        caps += 1;
        let nearest = cands
            .iter()
            .filter_map(|c| {
                let ic = p.pcb.footprints.get(&c.footprint_id)?;
                let at =
                    placement_intel::pad_at(p, &c.footprint_id, ic.position, ic.rotation, &c.pad)?;
                Some((cap.position.dist(at), ic.refdes.clone(), c.pad.clone()))
            })
            .min_by(|x, y| x.0.total_cmp(&y.0));
        let Some((d, ic, pad)) = nearest else {
            continue;
        };
        let Some(max) = limit else {
            continue;
        };
        let (d_mm, max_mm) = (d / 1e6, to_mm(max));
        if d > max as f64 + 1.0 {
            let msg = format!(
                "decoupling capacitor {} is {d_mm:.2} mm from {ic}.{pad}, its nearest IC supply pad",
                cap.refdes
            );
            f.push(
                finding(
                    "DRC-036",
                    Warning,
                    msg,
                    vec![cap.id.clone()],
                    Some(cap.position),
                )
                .key(&cap.id)
                .measured(d_mm, "mm")
                .required(Bound::Max, max_mm, "mm")
                .fix(format!(
                    "Move {} within {max_mm:.2} mm of {ic}.{pad}.",
                    cap.refdes
                )),
            );
        }
    }
    if caps == 0 {
        gaps.not_applicable.push((
            "DRC-036",
            "no decoupling capacitor found by the placement analysis".into(),
        ));
    }
    gaps
}

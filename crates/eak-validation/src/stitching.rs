//! M7.10: DRC-037 stitching-via spacing. Where a net's zone fills overlap on two copper layers,
//! every point of the overlap (sampled every 1 mm on the 0.1 mm fill raster) must lie within the
//! declared `stitch_max_spacing` (schema v15, ADR-0064) of a via of that net spanning both
//! layers. Beyond it is a WARNING: stitching density is a design limit, not a short. With
//! overlaps and no declared spacing the rule is UNKNOWN naming the input, never PASS.

use crate::planes::Gaps;
use crate::report::{finding, rule, Bound, Finding, RuleInfo, Severity::*};
use eak_core::geom::to_mm;
use eak_core::{Point, Project};
use eak_engineering::board::BoardGeometry;

/// Sampling step over the overlap.
const SAMPLE: i64 = 1_000_000;

pub(crate) fn rules() -> Vec<RuleInfo> {
    vec![rule(
        "DRC-037",
        "Stitching-via spacing",
        "where a net's zone fills overlap on two layers, every point of the overlap (sampled every 1 mm) is within the declared stitch_max_spacing of a via of that net spanning both layers (WARNING); UNKNOWN while no spacing is declared",
        "Project constraints (ADR-0064)",
    )]
}

pub(crate) fn check(p: &Project, geo: &BoardGeometry, f: &mut Vec<Finding>) -> Gaps {
    let mut gaps = Gaps::default();
    let st = &p.pcb.board.stackup;
    let limit = p.constraints.stitch_max_spacing;
    let mut overlaps = 0;
    for (i, a) in geo.fills.iter().enumerate() {
        for b in geo.fills.iter().skip(i + 1) {
            if a.net != b.net || a.net.is_empty() || a.layer == b.layer {
                continue;
            }
            let (Some(la), Some(lb)) = (st.index_of(a.layer), st.index_of(b.layer)) else {
                continue;
            };
            let (lo, hi) = (la.min(lb), la.max(lb));
            let vias: Vec<Point> = p
                .pcb
                .vias
                .values()
                .filter(|v| v.net == a.net)
                .filter(|v| {
                    let (Some(x), Some(y)) = (st.index_of(v.from), st.index_of(v.to)) else {
                        return false;
                    };
                    x.min(y) <= lo && x.max(y) >= hi
                })
                .map(|v| v.position)
                .collect();
            let step = (SAMPLE / a.pitch.max(1)).max(1) as usize;
            // The overlap point farthest from every stitching via.
            let mut worst: Option<(f64, Point)> = None;
            for r in (0..a.rows).step_by(step) {
                for c in (0..a.cols).step_by(step) {
                    if a.cells[r * a.cols + c] == 0 {
                        continue;
                    }
                    let pt = a.cell_center(c, r);
                    if b.cell_at(pt) == 0 {
                        continue;
                    }
                    let d = vias
                        .iter()
                        .map(|v| v.dist(pt))
                        .fold(f64::INFINITY, f64::min);
                    if worst.is_none_or(|w| d > w.0) {
                        worst = Some((d, pt));
                    }
                }
            }
            let Some((d, at)) = worst else {
                continue;
            };
            overlaps += 1;
            let Some(max) = limit else {
                continue;
            };
            if d > max as f64 {
                let (za, zb, max_mm) = (&a.zone_id, &b.zone_id, to_mm(max));
                let far = match d.is_finite() {
                    true => format!("{:.2} mm from the nearest", d / 1e6),
                    false => "with no".to_string(),
                };
                let msg = format!(
                    "{} pours {za} ({}) and {zb} ({}) overlap {far} {} via joining them",
                    a.net,
                    a.layer.name(),
                    b.layer.name(),
                    a.net
                );
                let mut fd = finding("DRC-037", Warning, msg, vec![za.clone(), zb.clone()], Some(at))
                    .key(&format!("{za}|{zb}"))
                    .fix(format!(
                        "Add {} stitching vias (StitchZones) so no part of the overlap is farther than {max_mm:.2} mm from one.",
                        a.net
                    ));
                if d.is_finite() {
                    fd = fd
                        .measured(d / 1e6, "mm")
                        .required(Bound::Max, max_mm, "mm");
                }
                f.push(fd);
            }
        }
    }
    if overlaps == 0 {
        gaps.not_applicable.push((
            "DRC-037",
            "no same-net zone fills overlap on two layers".into(),
        ));
    } else if limit.is_none() {
        gaps.unknown.push((
            "DRC-037",
            format!("{overlaps} same-net pour overlap(s) not checked: no stitch_max_spacing declared (SetEngineeringInputs)"),
        ));
    }
    gaps
}

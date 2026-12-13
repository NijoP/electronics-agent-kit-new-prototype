//! Constructive placement: places unlocked footprints inside the board outline,
//! highest-connectivity first, each at the free candidate position that minimises
//! total distance to already-placed connected pads. Courtyards never overlap and stay
//! inside the board edge clearance; components that do not fit are reported.
//! Role-aware (see `placement_intel`): mounting holes go to the corners, connectors to the
//! board edge, decoupling/crystal/ESD parts next to the pad they serve.

use crate::placement_intel::{self as intel, Role};
use crate::silk;
use eak_core::geom::{mm, point_in_polygon, point_segment_distance, segments_intersect};
use eak_core::{Id, Nm, Point, Project, Rect, RegionObject, Rotation, Side};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Placement {
    pub moves: Vec<(Id, Point, Rotation)>,
    pub unplaced: Vec<(Id, String)>,
}

fn courtyard(p: &Project, id: &str, at: Point, rot: Rotation) -> Option<Rect> {
    let fp = p.pcb.footprints.get(id)?;
    let def = p.library.get(&fp.component_id)?;
    let (w, h) = rot.apply_size(
        def.footprint.courtyard_half_w * 2,
        def.footprint.courtyard_half_h * 2,
    );
    Some(Rect::centered(at, w, h))
}

/// Where the generated silkscreen legend of a footprint at `at` can reach, accounting for
/// footprint rotation and bottom-side mirroring (`silk::raw_legend`).
fn legend_envelope(p: &Project, id: &str, at: Point, rot: Rotation, r: &Rect) -> Rect {
    let fp = p.pcb.footprints.get(id);
    let refdes = fp.map_or("", |f| f.refdes.as_str());
    let bottom = fp.is_some_and(|f| f.side == Side::Bottom);
    let half_text = silk::text_width(refdes, silk::TEXT_HEIGHT) / 2 + silk::LINE_WIDTH;
    let text_ext = silk::TEXT_GAP + silk::TEXT_HEIGHT + silk::LINE_WIDTH;
    let dot_ext = silk::PIN1_DOT * 2;
    let (dx_min, dx_max, dy_min, dy_max) = match rot {
        Rotation::R0 => {
            if bottom {
                (dot_ext.max(half_text), dot_ext.max(half_text), 0, text_ext)
            } else {
                (dot_ext.max(half_text), half_text, 0, text_ext)
            }
        }
        Rotation::R180 => (half_text.max(dot_ext), dot_ext.max(half_text), text_ext, 0),
        Rotation::R90 => (text_ext, 0, dot_ext.max(half_text), dot_ext.max(half_text)),
        Rotation::R270 => (0, text_ext, dot_ext.max(half_text), dot_ext.max(half_text)),
    };
    let _ = bottom;
    Rect {
        min: Point::new(
            r.min.x.min(at.x - dx_min) - dx_min.min(dot_ext),
            r.min.y.min(at.y - dy_min) - dy_min,
        ),
        max: Point::new(
            r.max.x.max(at.x + dx_max) + dx_max.min(dot_ext),
            r.max.y.max(at.y + dy_max) + dy_max,
        ),
    }
}

fn rect_clear_of_polygon(r: &Rect, poly: &[Point], clearance: Nm) -> bool {
    if poly.len() < 3 {
        return true;
    }
    let inf = r.inflate(clearance);
    let corners = [
        inf.min,
        Point::new(inf.max.x, inf.min.y),
        inf.max,
        Point::new(inf.min.x, inf.max.y),
    ];
    if corners.iter().any(|c| point_in_polygon(*c, poly)) {
        return false;
    }
    if poly.iter().any(|pt| inf.contains(*pt)) {
        return false;
    }
    for i in 0..4 {
        let a = corners[i];
        let b = corners[(i + 1) % 4];
        for j in 0..poly.len() {
            let c = poly[j];
            let d = poly[(j + 1) % poly.len()];
            if segments_intersect(a, b, c, d) {
                return false;
            }
        }
    }
    true
}

fn rect_inside(r: &Rect, outline: &[Point], edge: Nm) -> bool {
    let corners = [
        r.min,
        Point::new(r.max.x, r.min.y),
        r.max,
        Point::new(r.min.x, r.max.y),
    ];
    corners.iter().all(|c| {
        point_in_polygon(*c, outline)
            && (0..outline.len()).all(|i| {
                point_segment_distance(*c, outline[i], outline[(i + 1) % outline.len()])
                    >= edge as f64
            })
    })
}

pub fn place(p: &Project, grid: Nm, spacing: Nm) -> Placement {
    let mut out = Placement::default();
    let outline = p.pcb.board.outline_path();
    let Some(bb) = Rect::from_points(&outline) else {
        for id in p.pcb.footprints.keys() {
            out.unplaced
                .push((id.clone(), "board outline missing".into()));
        }
        return out;
    };
    // Net adjacency between footprints.
    let mut fp_nets: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for fp in p.pcb.footprints.values() {
        for net in fp.pad_nets.values() {
            fp_nets
                .entry(fp.id.as_str())
                .or_default()
                .insert(net.as_str());
        }
    }
    let degree = |id: &str| fp_nets.get(id).map_or(0, |s| s.len());
    let plan = intel::plan(p);
    let mut placed: Vec<(Id, Rect, Point, Rotation)> = p
        .pcb
        .footprints
        .values()
        .filter(|f| f.locked)
        .filter_map(|f| {
            courtyard(p, &f.id, f.position, f.rotation)
                .map(|r| (f.id.clone(), r, f.position, f.rotation))
        })
        .collect();
    let mut order: Vec<&str> = p
        .pcb
        .footprints
        .values()
        .filter(|f| !f.locked)
        .map(|f| f.id.as_str())
        .collect();
    order.sort_by_key(|id| {
        (
            plan.role(id).phase(),
            std::cmp::Reverse(degree(id)),
            p.pcb.footprints[*id].refdes.clone(),
        )
    });

    let center = bb.center();
    let corners = intel::corner_targets(&bb, mm(intel::MOUNT_HOLE_INSET_MM));
    for id in order {
        let mut best: Option<(f64, Point, Rotation)> = None;
        let mut y = bb.min.y + grid;
        while y < bb.max.y {
            let mut x = bb.min.x + grid;
            while x < bb.max.x {
                let at = Point::new(x, y);
                for rot in [Rotation::R0, Rotation::R90, Rotation::R180, Rotation::R270] {
                    let Some(r) = courtyard(p, id, at, rot) else {
                        continue;
                    };
                    if !rect_inside(&r, &outline, p.constraints.board_edge_clearance)
                        || !rect_inside(
                            &legend_envelope(p, id, at, rot, &r),
                            &outline,
                            p.constraints.board_edge_clearance,
                        )
                    {
                        continue;
                    }
                    let side = p.pcb.footprints.get(id).map_or(Side::Top, |f| f.side);
                    if p.pcb.cutouts.values().any(|c| {
                        !rect_clear_of_polygon(&r, &c.outline, p.constraints.board_edge_clearance)
                    }) {
                        continue;
                    }
                    if p.pcb
                        .regions
                        .values()
                        .filter(|reg| {
                            reg.forbids(RegionObject::Components) && reg.applies_to(side.copper())
                        })
                        .any(|reg| !rect_clear_of_polygon(&r, &reg.outline, 0))
                    {
                        continue;
                    }
                    if placed
                        .iter()
                        .any(|(_, o, _, _)| o.inflate(spacing).intersects(&r))
                    {
                        continue;
                    }
                    // Cost: distance to connected placed parts; otherwise distance to centre.
                    let my = fp_nets.get(id);
                    let mut cost = 0.0;
                    let mut linked = false;
                    for (oid, _, opos, _) in &placed {
                        let shared = match (my, fp_nets.get(oid.as_str())) {
                            (Some(a), Some(b)) => a.intersection(b).count(),
                            _ => 0,
                        };
                        if shared > 0 {
                            linked = true;
                            cost += shared as f64 * at.dist(*opos);
                        }
                    }
                    if !linked {
                        cost = at.dist(center) * 0.5;
                    }
                    match plan.role(id) {
                        Role::MountingHole => {
                            cost = corners
                                .iter()
                                .map(|c| at.dist(*c))
                                .fold(f64::INFINITY, f64::min);
                        }
                        Role::Connector => cost = 20.0 * intel::edge_distance(at, &outline),
                        _ => {}
                    }
                    // Electrical snap: stay next to the pad this part serves (decoupling,
                    // crystal load, ESD); weighted so it dominates general connectivity.
                    if let Some(cands) = plan.anchors.get(id) {
                        let d = cands
                            .iter()
                            .filter_map(|c| {
                                let (_, _, apos, arot) = placed
                                    .iter()
                                    .find(|(pid, _, _, _)| *pid == c.footprint_id)?;
                                intel::pad_at(p, &c.footprint_id, *apos, *arot, &c.pad)
                            })
                            .map(|pp| at.dist(pp))
                            .fold(f64::INFINITY, f64::min);
                        if d.is_finite() {
                            cost += 10.0 * d;
                        }
                    }
                    if rot != Rotation::R0 {
                        cost += 1.0; // prefer the library orientation on ties
                    }
                    if best.is_none_or(|b| cost < b.0) {
                        best = Some((cost, at, rot));
                    }
                }
                x += grid;
            }
            y += grid;
        }
        match best {
            Some((_, at, rot)) => {
                let r = courtyard(p, id, at, rot).expect("checked above");
                let keep = if plan.role(id) == Role::MountingHole {
                    Rect::centered(
                        at,
                        mm(intel::MOUNT_HOLE_KEEPOUT_MM * 2.0),
                        mm(intel::MOUNT_HOLE_KEEPOUT_MM * 2.0),
                    )
                    .union(&r)
                } else {
                    r
                };
                placed.push((id.to_string(), keep, at, rot));
                out.moves.push((id.to_string(), at, rot));
            }
            None => out
                .unplaced
                .push((id.to_string(), "no free position inside the board".into())),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use eak_core::{Cutout, FootprintInstance, OutlineArc, Region};

    #[test]
    fn placer_uses_outline_path_and_avoids_cutouts_and_keepouts() {
        let mut p = Project::new("placer-obstacles");
        let mm = Point::mm;
        p.pcb.board.outline = vec![mm(0.0, 0.0), mm(40.0, 0.0), mm(40.0, 30.0), mm(0.0, 30.0)];
        p.pcb.board.outline_arcs = vec![OutlineArc {
            edge: 1,
            sweep_deg: 20.0,
        }];
        p.pcb.cutouts.insert(
            "cut_1".into(),
            Cutout {
                id: "cut_1".into(),
                outline: vec![
                    mm(10.0, 10.0),
                    mm(30.0, 10.0),
                    mm(30.0, 20.0),
                    mm(10.0, 20.0),
                ],
            },
        );
        p.pcb.regions.insert(
            "reg_1".into(),
            Region {
                id: "reg_1".into(),
                name: "no-parts".into(),
                outline: vec![mm(2.0, 2.0), mm(9.0, 2.0), mm(9.0, 28.0), mm(2.0, 28.0)],
                layers: vec![],
                forbid: [RegionObject::Components].into(),
                min_track_width: None,
                max_track_width: None,
            },
        );
        let def = eak_core::builtin::get("CONN_1x02_P2.54").unwrap();
        p.library.insert(def.id.clone(), def);
        let fp_id = "fp_r1".to_string();
        p.pcb.footprints.insert(
            fp_id.clone(),
            FootprintInstance {
                id: fp_id.clone(),
                symbol_id: "sym_1".into(),
                component_id: "CONN_1x02_P2.54".into(),
                refdes: "R1".into(),
                position: mm(0.0, 0.0),
                rotation: Rotation::R0,
                side: Side::Top,
                locked: false,
                pad_nets: Default::default(),
            },
        );
        let res = place(&p, eak_core::geom::mm(2.0), eak_core::geom::mm(0.5));
        assert_eq!(
            res.moves.len(),
            1,
            "part should fit outside cutout & keepout"
        );
        let (_, at, _) = &res.moves[0];
        let r = courtyard(&p, &fp_id, *at, res.moves[0].2).unwrap();
        assert!(rect_clear_of_polygon(
            &r,
            &p.pcb.cutouts["cut_1"].outline,
            p.constraints.board_edge_clearance
        ));
        assert!(rect_clear_of_polygon(
            &r,
            &p.pcb.regions["reg_1"].outline,
            0
        ));
    }

    #[test]
    fn legend_envelope_tracks_rotation_and_bottom_side() {
        let mut p = Project::new("legend-rot");
        let def = eak_core::builtin::get("CONN_1x02_P2.54").unwrap();
        p.library.insert(def.id.clone(), def);
        let mm = Point::mm;
        p.pcb.board.outline = vec![mm(0.0, 0.0), mm(30.0, 0.0), mm(30.0, 30.0), mm(0.0, 30.0)];
        p.pcb.footprints.insert(
            "fp_1".into(),
            FootprintInstance {
                id: "fp_1".into(),
                symbol_id: "sym_1".into(),
                component_id: "CONN_1x02_P2.54".into(),
                refdes: "R100".into(),
                position: mm(15.0, 15.0),
                rotation: Rotation::R180,
                side: Side::Bottom,
                locked: false,
                pad_nets: Default::default(),
            },
        );
        let r = courtyard(&p, "fp_1", mm(15.0, 15.0), Rotation::R180).unwrap();
        let env180 = legend_envelope(&p, "fp_1", mm(15.0, 15.0), Rotation::R180, &r);
        let env90 = legend_envelope(&p, "fp_1", mm(15.0, 15.0), Rotation::R90, &r);
        assert!(env180.min.y < r.min.y);
        assert!(env90.min.x < r.min.x);
    }
}

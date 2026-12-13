//! Rust-produced 3D scene: board slab and component bodies derived from EAK-IR.
//! The frontend renders this; it is never electrical truth. Components with unknown
//! body height are listed explicitly rather than drawn with an invented height.

use crate::board::BoardGeometry;
use eak_core::{geom::to_mm, Id, Project, Rect, Side};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Body {
    /// Footprint id — the same canonical id the PCB editor selects (cross-probing).
    pub footprint_id: Id,
    pub symbol_id: Id,
    pub refdes: String,
    pub side: Side,
    /// Centre and size in millimetres; z is measured up from the board top surface
    /// (negative for bottom-side parts).
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub sx: f64,
    pub sy: f64,
    pub sz: f64,
    pub kind: String,
    pub color: String,
    /// Real 3D model reference from the library, if any; the box above is the fallback
    /// and still carries the footprint-derived envelope.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<eak_core::ModelRef>,
    /// True when the library footprint declared no `body_height` and a fallback height was used.
    #[serde(default)]
    pub height_unknown: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scene {
    pub outline_mm: Vec<(f64, f64)>,
    #[serde(default)]
    pub cutouts_mm: Vec<Vec<(f64, f64)>>,
    pub thickness_mm: f64,
    pub bodies: Vec<Body>,
    pub missing_models: Vec<String>,
}

pub fn body_rect(p: &Project, fp_id: &str) -> Option<(Rect, f64)> {
    let fp = p.pcb.footprints.get(fp_id)?;
    let def = p.library.get(&fp.component_id)?;
    let h = def.footprint.body_height? as f64;
    let (w, d) = fp.rotation.apply_size(
        def.footprint.courtyard_half_w * 2,
        def.footprint.courtyard_half_h * 2,
    );
    // Body footprint approximated as 85 % of the courtyard.
    Some((Rect::centered(fp.position, w * 85 / 100, d * 85 / 100), h))
}

/// The 3D scene of `g` (the board geometry DRC checks): its outline and thickness, plus a body
/// per footprint whose library part declares a height.
pub fn build(p: &Project, g: &BoardGeometry) -> Scene {
    let t = to_mm(g.thickness);
    let mut bodies = vec![];
    let mut missing = vec![];
    for fp in p.pcb.footprints.values() {
        let Some(def) = p.library.get(&fp.component_id) else {
            continue;
        };
        match body_rect(p, &fp.id) {
            Some((r, h)) => {
                let hz = to_mm(h as i64);
                let c = r.center();
                bodies.push(Body {
                    footprint_id: fp.id.clone(),
                    symbol_id: fp.symbol_id.clone(),
                    refdes: fp.refdes.clone(),
                    side: fp.side,
                    x: to_mm(c.x),
                    y: to_mm(c.y),
                    z: if fp.side == Side::Top {
                        hz / 2.0
                    } else {
                        -t - hz / 2.0
                    },
                    sx: to_mm(r.width()),
                    sy: to_mm(r.height()),
                    sz: hz,
                    kind: def.model3d.kind.clone(),
                    color: def.model3d.color.clone(),
                    model: def.model3d.model_ref.clone(),
                    height_unknown: false,
                });
            }
            None => {
                missing.push(fp.refdes.clone());
                let (w, d) = fp.rotation.apply_size(
                    def.footprint.courtyard_half_w * 2,
                    def.footprint.courtyard_half_h * 2,
                );
                let r = Rect::centered(fp.position, w * 85 / 100, d * 85 / 100);
                let c = r.center();
                let hz = 1.0;
                bodies.push(Body {
                    footprint_id: fp.id.clone(),
                    symbol_id: fp.symbol_id.clone(),
                    refdes: fp.refdes.clone(),
                    side: fp.side,
                    x: to_mm(c.x),
                    y: to_mm(c.y),
                    z: if fp.side == Side::Top {
                        hz / 2.0
                    } else {
                        -t - hz / 2.0
                    },
                    sx: to_mm(r.width()),
                    sy: to_mm(r.height()),
                    sz: hz,
                    kind: def.model3d.kind.clone(),
                    color: def.model3d.color.clone(),
                    model: def.model3d.model_ref.clone(),
                    height_unknown: true,
                });
            }
        }
    }
    let cutouts_mm = p
        .pcb
        .cutouts
        .values()
        .map(|cu| {
            cu.outline
                .iter()
                .map(|q| (to_mm(q.x), to_mm(q.y)))
                .collect()
        })
        .collect();
    Scene {
        outline_mm: g.outline.iter().map(|q| (to_mm(q.x), to_mm(q.y))).collect(),
        cutouts_mm,
        thickness_mm: t,
        bodies,
        missing_models: missing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::BoardGeometry;
    use eak_core::{Cutout, FootprintInstance, Point, Rotation};

    #[test]
    fn scene_includes_cutouts_and_flags_unknown_height_bodies() {
        let mut p = Project::new("scene3d-cutouts");
        p.pcb.cutouts.insert(
            "c1".into(),
            Cutout {
                id: "c1".into(),
                outline: vec![
                    Point::mm(2.0, 2.0),
                    Point::mm(5.0, 2.0),
                    Point::mm(5.0, 5.0),
                    Point::mm(2.0, 5.0),
                ],
            },
        );
        let mut def = p.library.get("resistor").unwrap().clone();
        def.id = "res_no_h".into();
        def.footprint.body_height = None;
        p.library.insert("res_no_h".into(), def);
        p.pcb.footprints.insert(
            "fp1".into(),
            FootprintInstance {
                id: "fp1".into(),
                symbol_id: "sym1".into(),
                component_id: "res_no_h".into(),
                refdes: "R1".into(),
                value: "10k".into(),
                position: Point::mm(10.0, 10.0),
                rotation: Rotation::R0,
                side: Side::Top,
                locked: false,
                pad_nets: Default::default(),
            },
        );
        let g = BoardGeometry::build(&p);
        let sc = build(&p, &g);
        assert_eq!(sc.cutouts_mm.len(), 1);
        assert_eq!(sc.missing_models, vec!["R1".to_string()]);
        assert_eq!(sc.bodies.len(), 1);
        assert!(sc.bodies[0].height_unknown);
    }
}

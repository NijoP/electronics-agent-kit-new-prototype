//! M7.8 increment 1: DRC-033 antenna keep-out declared. Footprint-carried antenna keep-outs are
//! NOT IMPLEMENTED, so a module antenna area nobody declared is UNKNOWN (never PASS); a declared
//! all-layer keep-out region over the module lets DRC-033 pass (DRC-021 enforces the region).
//! Written without running (no local builds): CI decides.

use eak_core::pcb_objects::{Region, RegionObject};
use eak_core::{CopperLayer, FootprintInstance, Point, Project, Rotation, Side};
use eak_validation::{drc, CheckState};

fn board() -> Project {
    let mut p = Project::new("rf");
    p.pcb.board.outline = vec![
        Point::mm(0.0, 0.0),
        Point::mm(40.0, 0.0),
        Point::mm(40.0, 40.0),
        Point::mm(0.0, 40.0),
    ];
    let def = eak_core::builtin::get("ESP32-C3-MINI-1").unwrap();
    p.library.insert(def.id.clone(), def.clone());
    p.pcb.footprints.insert(
        "U1".into(),
        FootprintInstance {
            id: "U1".into(),
            symbol_id: "sym_U1".into(),
            component_id: def.id,
            refdes: "U1".into(),
            position: Point::mm(20.0, 20.0),
            rotation: Rotation::R0,
            side: Side::Top,
            pad_nets: Default::default(),
            locked: false,
        },
    );
    p
}

fn keep_out(p: &mut Project, layers: Vec<CopperLayer>) {
    // The antenna end of the module (+Y), as its library provenance describes it.
    let outline = [(13.0, 23.0), (27.0, 23.0), (27.0, 29.0), (13.0, 29.0)];
    p.pcb.regions.insert(
        "ant".into(),
        Region {
            id: "ant".into(),
            name: "antenna".into(),
            outline: outline.map(|(x, y)| Point::mm(x, y)).to_vec(),
            layers,
            forbid: [
                RegionObject::Tracks,
                RegionObject::Vias,
                RegionObject::Zones,
            ]
            .into(),
            min_track_width: None,
            max_track_width: None,
        },
    );
}

fn reason(p: &Project) -> String {
    let r = drc::run(p);
    r.rule_results
        .iter()
        .find(|x| x.rule_id == "DRC-033")
        .unwrap()
        .reason
        .clone()
}

#[test]
fn an_undeclared_module_antenna_area_is_not_checked_never_pass() {
    let mut p = board();
    assert_eq!(drc::run(&p).state_of("DRC-033"), CheckState::Unknown);
    let why = reason(&p);
    assert!(
        why.contains("U1") && why.contains("NOT IMPLEMENTED"),
        "{why}"
    );

    // A keep-out on Top only leaves the inner and bottom layers unchecked: still UNKNOWN.
    keep_out(&mut p, vec![CopperLayer::Top]);
    assert_eq!(drc::run(&p).state_of("DRC-033"), CheckState::Unknown);

    // Declared on every layer: DRC-033 passes and the region itself is DRC-021's.
    keep_out(&mut p, vec![]);
    assert_eq!(drc::run(&p).state_of("DRC-033"), CheckState::Pass);
}

#[test]
fn a_board_without_an_antenna_part_does_not_apply() {
    let mut p = board();
    p.pcb.footprints.clear();
    assert_eq!(drc::run(&p).state_of("DRC-033"), CheckState::NotApplicable);
}

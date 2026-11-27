//! Placement quality: DRC-035 part on the board. PASS for a part well inside, WARNING for a
//! courtyard over the outline or into a cut-out, NOT_APPLICABLE without parts. Written without
//! running (no local builds): CI decides.

use eak_core::pcb_objects::Cutout;
use eak_core::{FootprintInstance, Point, Project, Rotation, Side};
use eak_validation::{drc, CheckState};

fn square(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Point> {
    vec![
        Point::mm(x0, y0),
        Point::mm(x1, y0),
        Point::mm(x1, y1),
        Point::mm(x0, y1),
    ]
}

fn board(at: (f64, f64)) -> Project {
    let mut p = Project::new("place");
    p.pcb.board.outline = square(0.0, 0.0, 40.0, 40.0);
    let def = eak_core::builtin::get("CONN_1x02_P2.54").unwrap();
    p.library.insert(def.id.clone(), def.clone());
    p.pcb.footprints.insert(
        "J1".into(),
        FootprintInstance {
            id: "J1".into(),
            symbol_id: "sym_J1".into(),
            component_id: def.id,
            refdes: "J1".into(),
            position: Point::mm(at.0, at.1),
            rotation: Rotation::R0,
            side: Side::Top,
            pad_nets: Default::default(),
            locked: false,
        },
    );
    p
}

#[test]
fn a_part_whose_courtyard_leaves_the_board_is_warned() {
    assert_eq!(
        drc::run(&board((20.0, 20.0))).state_of("DRC-035"),
        CheckState::Pass
    );

    // Centred on the left edge: half the courtyard is off the board.
    let r = drc::run(&board((0.0, 20.0)));
    assert_eq!(r.state_of("DRC-035"), CheckState::Warning);
    let f = r.findings.iter().find(|f| f.rule_id == "DRC-035").unwrap();
    assert!(
        f.message.contains("outside the board outline"),
        "{}",
        f.message
    );

    // A cut-out under the part.
    let mut p = board((20.0, 20.0));
    p.pcb.cutouts.insert(
        "cut".into(),
        Cutout {
            id: "cut".into(),
            outline: square(19.0, 19.0, 21.0, 21.0),
        },
    );
    let r = drc::run(&p);
    assert_eq!(r.state_of("DRC-035"), CheckState::Warning);
    let f = r.findings.iter().find(|f| f.rule_id == "DRC-035").unwrap();
    assert!(f.message.contains("cut-out"), "{}", f.message);

    let mut p = board((20.0, 20.0));
    p.pcb.footprints.clear();
    assert_eq!(drc::run(&p).state_of("DRC-035"), CheckState::NotApplicable);
}

/// U1 (an IC by its refdes) with +3V3 on pad 1 at (20, 21.27) mm and C1 from +3V3 to GND.
fn decoupled(cap_at: (f64, f64)) -> Project {
    let mut p = board((20.0, 20.0));
    let mut u1 = p.pcb.footprints.remove("J1").unwrap();
    u1.id = "U1".into();
    u1.refdes = "U1".into();
    u1.pad_nets = [("1".into(), "+3V3".into()), ("2".into(), "GND".into())].into();
    let mut c1 = u1.clone();
    c1.id = "C1".into();
    c1.refdes = "C1".into();
    c1.symbol_id = "sym_C1".into();
    c1.position = Point::mm(cap_at.0, cap_at.1);
    p.pcb.footprints.insert("U1".into(), u1);
    p.pcb.footprints.insert("C1".into(), c1);
    // The board's declared limit (ADR-0063).
    p.constraints.decap_max_distance = Some(2_000_000);
    p
}

#[test]
fn a_decoupling_capacitor_far_from_its_ic_supply_pad_is_warned() {
    // 1.73 mm from U1.1: within the declared 2 mm.
    assert_eq!(
        drc::run(&decoupled((20.0, 23.0))).state_of("DRC-036"),
        CheckState::Pass
    );
    // 10 mm away.
    let r = drc::run(&decoupled((30.0, 20.0)));
    assert_eq!(r.state_of("DRC-036"), CheckState::Warning);
    let f = r.findings.iter().find(|f| f.rule_id == "DRC-036").unwrap();
    assert_eq!(f.objects, vec!["C1".to_string()]);
    assert!(f.message.contains("U1.1"), "{}", f.message);
    // No declared distance: not checked, never PASS.
    let mut p = decoupled((20.0, 23.0));
    p.constraints.decap_max_distance = None;
    let r = drc::run(&p);
    assert_eq!(r.state_of("DRC-036"), CheckState::Unknown);
    let why = &r
        .rule_results
        .iter()
        .find(|x| x.rule_id == "DRC-036")
        .unwrap()
        .reason;
    assert!(why.contains("decap_max_distance"), "{why}");
    // No decoupling capacitor at all.
    assert_eq!(
        drc::run(&board((20.0, 20.0))).state_of("DRC-036"),
        CheckState::NotApplicable
    );
}

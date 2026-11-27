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

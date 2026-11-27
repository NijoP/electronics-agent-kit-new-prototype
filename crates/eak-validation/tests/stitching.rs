//! M7.10: DRC-037 stitching-via spacing between overlapping same-net pours (schema v15,
//! ADR-0064). Written without running (no local builds): CI decides.

use eak_core::{CopperLayer, Point, Project, Stackup, Via, Zone, FR4_ER};
use eak_validation::{drc, CheckState};

fn square(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Point> {
    vec![
        Point::mm(x0, y0),
        Point::mm(x1, y0),
        Point::mm(x1, y1),
        Point::mm(x0, y1),
    ]
}

/// GND pours on In1 and Bottom over the same 26 x 26 mm area, one GND through via at the centre.
fn board(bottom_net: &str) -> Project {
    let mut p = Project::new("stitch");
    p.pcb.board.outline = square(0.0, 0.0, 30.0, 30.0);
    p.pcb.board.stackup = Stackup::multilayer(4, 1_600_000, 1.0, 0.5, "FR-4", FR4_ER);
    for (id, layer, net) in [
        ("in1", CopperLayer::Inner(1), "GND"),
        ("bot", CopperLayer::Bottom, bottom_net),
    ] {
        p.pcb.zones.insert(
            id.into(),
            Zone {
                id: id.into(),
                layer,
                net: net.into(),
                outline: square(2.0, 2.0, 28.0, 28.0),
                clearance: 300_000,
            },
        );
    }
    for (id, net, at) in [("vg", "GND", 15.0), ("vo", bottom_net, 10.0)] {
        p.pcb.vias.insert(
            id.into(),
            Via {
                id: id.into(),
                position: Point::mm(at, at),
                drill: 300_000,
                diameter: 600_000,
                net: net.into(),
                from: CopperLayer::Top,
                to: CopperLayer::Bottom,
            },
        );
    }
    p
}

#[test]
fn overlapping_pours_need_a_stitching_via_within_the_declared_spacing() {
    // The farthest overlap point is a corner, about 18 mm from the one via.
    let mut p = board("GND");
    assert_eq!(drc::run(&p).state_of("DRC-037"), CheckState::Unknown);
    p.constraints.stitch_max_spacing = Some(30_000_000);
    assert_eq!(drc::run(&p).state_of("DRC-037"), CheckState::Pass);
    p.constraints.stitch_max_spacing = Some(5_000_000);
    let r = drc::run(&p);
    assert_eq!(r.state_of("DRC-037"), CheckState::Warning);
    let f = r.findings.iter().find(|f| f.rule_id == "DRC-037").unwrap();
    assert!(f.message.contains("GND pours"), "{}", f.message);

    // Different nets on the two layers: nothing to stitch.
    let p = board("+5V");
    assert_eq!(drc::run(&p).state_of("DRC-037"), CheckState::NotApplicable);
}

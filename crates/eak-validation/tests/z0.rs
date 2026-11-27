//! M7.9: DRC-034 single-ended impedance against the declared net-class tolerance (schema v12,
//! ADR-0061). PASS inside the band, FAIL outside it, UNKNOWN while the tolerance is undeclared or
//! the layer has no reference plane, NOT_APPLICABLE without a target. Written without running
//! (no local builds): CI decides.

use eak_core::{CopperLayer, NetClass, Point, Project, Stackup, Track, FR4_ER};
use eak_engineering::impedance;
use eak_validation::{drc, CheckState, Severity};

const W: i64 = 300_000;

fn board(stackup: Stackup, target: Option<f64>, tol: Option<f64>) -> Project {
    let mut p = Project::new("z0");
    p.pcb.board.outline = vec![
        Point::mm(0.0, 0.0),
        Point::mm(30.0, 0.0),
        Point::mm(30.0, 20.0),
        Point::mm(0.0, 20.0),
    ];
    p.pcb.board.stackup = stackup;
    p.constraints.net_classes.push(NetClass {
        name: "RF".into(),
        track_width: W,
        clearance: 200_000,
        via_drill: 300_000,
        via_diameter: 600_000,
        nets: vec!["FEED".into()],
        target_z0_ohm: target,
        z0_tolerance_pct: tol,
    });
    p.pcb.tracks.insert(
        "feed".into(),
        Track {
            id: "feed".into(),
            layer: CopperLayer::Top,
            width: W,
            a: Point::mm(5.0, 10.0),
            b: Point::mm(25.0, 10.0),
            net: "FEED".into(),
            arc_deg: None,
        },
    );
    p
}

fn four() -> Stackup {
    Stackup::multilayer(4, 1_600_000, 1.0, 0.5, "FR-4", FR4_ER)
}

fn reason(p: &Project) -> String {
    let r = drc::run(p);
    let x = r
        .rule_results
        .iter()
        .find(|x| x.rule_id == "DRC-034")
        .unwrap();
    x.reason.clone()
}

#[test]
fn single_ended_impedance_passes_inside_and_fails_outside_the_declared_band() {
    let g = impedance::geometry(&four(), CopperLayer::Top).expect("Top is a microstrip");
    let z = impedance::z0(g, W).ohm().expect("inside the model");

    let p = board(four(), Some(z), Some(10.0));
    assert_eq!(drc::run(&p).state_of("DRC-034"), CheckState::Pass);

    let p = board(four(), Some(z * 1.5), Some(10.0));
    let r = drc::run(&p);
    assert_eq!(r.state_of("DRC-034"), CheckState::Fail);
    let f = r
        .findings
        .iter()
        .find(|f| f.rule_id == "DRC-034" && f.severity == Severity::Error)
        .expect("an impedance finding");
    assert_eq!(f.objects, vec!["feed".to_string()]);
}

#[test]
fn single_ended_impedance_is_unknown_until_its_inputs_exist() {
    // Target without a tolerance: never PASS.
    let p = board(four(), Some(50.0), None);
    assert_eq!(drc::run(&p).state_of("DRC-034"), CheckState::Unknown);
    assert!(reason(&p).contains("z0_tolerance_pct"), "{}", reason(&p));

    // Two layers: no reference plane under Top, so no estimate.
    let p = board(
        Stackup::two_layer(1_600_000, 1.0, "FR-4", FR4_ER),
        Some(50.0),
        Some(10.0),
    );
    assert_eq!(drc::run(&p).state_of("DRC-034"), CheckState::Unknown);
    assert!(reason(&p).contains("reference plane"), "{}", reason(&p));

    // No target impedance declared: nothing to check.
    let p = board(four(), None, None);
    assert_eq!(drc::run(&p).state_of("DRC-034"), CheckState::NotApplicable);
}

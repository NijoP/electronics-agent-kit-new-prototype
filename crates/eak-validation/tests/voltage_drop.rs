//! DRC-028 DC voltage drop along the routed copper: PASS, FAIL and UNKNOWN naming the missing
//! input, and the `electrical_constraints` gate it feeds.

use eak_core::geom::mm;
use eak_core::{
    CopperLayer, FootprintInstance, PinType, Point, Project, Rotation, Side, Stackup, Track,
};
use eak_validation::{bench, drc, gates, CheckState, GateState, Report};

fn reason(r: &Report) -> String {
    let rr = r.rule_results.iter().find(|x| x.rule_id == "DRC-028");
    rr.unwrap().reason.clone()
}

/// J1 (pin 1 a power output when `source`) feeds J2 over 20 mm of 0.5 mm, 1 oz top copper:
/// 0.0210 Ω at 25 °C + 10 °C rise.
fn rail(source: bool) -> Project {
    let mut p = Project::new("vdrop");
    p.pcb.board.stackup = Stackup::two_layer(mm(1.6), 1.0, "FR-4", 4.5);
    let def = eak_core::builtin::get("CONN_1x02_P2.54").unwrap();
    let mut src = def.clone();
    src.id = "SRC".into();
    if source {
        src.symbol.pins[0].electrical_type = PinType::PowerOut;
    }
    p.library.insert(def.id.clone(), def.clone());
    p.library.insert(src.id.clone(), src);
    let mut ends = vec![];
    for (id, x, component) in [("J1", 0.0, "SRC"), ("J2", 20.0, def.id.as_str())] {
        let fp = FootprintInstance {
            id: id.into(),
            symbol_id: format!("s{id}"),
            component_id: component.into(),
            refdes: id.into(),
            position: Point::mm(x, 0.0),
            rotation: Rotation::R0,
            side: Side::Top,
            pad_nets: [("1".to_string(), "PWR".to_string())].into(),
            locked: false,
        };
        ends.push(p.pad_position(&fp, &def.footprint.pads[0]));
        p.pcb.footprints.insert(id.into(), fp);
    }
    let t = Track {
        id: "t".into(),
        layer: CopperLayer::Top,
        width: mm(0.5),
        a: ends[0],
        b: ends[1],
        net: "PWR".into(),
        arc_deg: None,
    };
    p.pcb.tracks.insert("t".into(), t);
    let c = &mut p.constraints;
    c.temp_rise_c = 10.0;
    c.ambient_temp_c = Some(25.0);
    c.net_currents_a.insert("PWR".into(), 1.0);
    p
}

fn gate(p: &Project) -> GateState {
    let r = gates::evaluate(p, None);
    let g = r.gates.iter().find(|g| g.id == "electrical_constraints");
    g.unwrap().state
}

#[test]
fn a_power_net_without_an_allowed_drop_is_unknown_never_pass() {
    // J1 drives PWR through a power-output pin, but no net_max_drop_v is declared.
    let r = drc::run(&rail(true));
    assert_eq!(r.state_of("DRC-028"), CheckState::Unknown);
    let why = reason(&r);
    assert!(
        why.contains("missing input: allowed drop (net_max_drop_v) for power net PWR"),
        "{why}"
    );
    assert_eq!(gate(&rail(true)), GateState::Unknown);
}

#[test]
fn drop_passes_and_fails_against_the_allowed_drop() {
    let mut p = rail(true);
    p.constraints.net_max_drop_v.insert("PWR".into(), 0.1);
    // 1 A × 0.021 Ω = 0.021 V.
    assert_eq!(drc::run(&p).state_of("DRC-028"), CheckState::Pass);
    p.constraints.net_currents_a.insert("PWR".into(), 10.0);
    let r = drc::run(&p);
    assert_eq!(r.state_of("DRC-028"), CheckState::Fail);
    let f = r.findings.iter().find(|f| f.rule_id == "DRC-028").unwrap();
    let v = f.measured.as_ref().unwrap().value;
    assert!((v - 0.2099).abs() < 1e-3, "{v}");
    assert!(f.message.contains("J1.1 to J2.1"), "{}", f.message);
    assert_eq!(gate(&p), GateState::Fail);
}

#[test]
fn missing_inputs_are_unknown_and_named() {
    let unknown = |p: &Project, needle: &str| {
        let r = drc::run(p);
        assert_eq!(r.state_of("DRC-028"), CheckState::Unknown);
        let why = reason(&r);
        assert!(why.contains(needle), "{why}");
    };
    let mut p = rail(true);
    p.constraints.net_max_drop_v.insert("PWR".into(), 0.1);
    let mut q = p.clone();
    q.constraints.net_currents_a.clear();
    unknown(&q, "PWR: missing input: net current");
    assert_eq!(gate(&q), GateState::Unknown);
    let mut q = p.clone();
    q.constraints.ambient_temp_c = None;
    unknown(&q, "missing input: ambient temperature");
    let mut q = p.clone();
    q.pcb.board.stackup.layers[0].copper_oz = 0.0;
    unknown(&q, "missing input: copper weight of layer");
    let mut q = p.clone();
    q.pcb.tracks.clear();
    unknown(&q, "net unrouted: J2.1");
}

#[test]
fn without_a_source_pad_only_a_pass_is_proven() {
    let mut p = rail(false);
    p.constraints.net_max_drop_v.insert("PWR".into(), 0.1);
    // The worst pad pair holds for any source: a pass.
    assert_eq!(drc::run(&p).state_of("DRC-028"), CheckState::Pass);
    p.constraints.net_currents_a.insert("PWR".into(), 10.0);
    let r = drc::run(&p);
    assert_eq!(r.state_of("DRC-028"), CheckState::Unknown);
    let why = reason(&r);
    assert!(why.contains("missing input: source pad"), "{why}");
    assert!(!r.findings.iter().any(|f| f.rule_id == "DRC-028"));
}

#[test]
fn schematic_power_nets_without_an_allowed_drop_are_unknown() {
    let mut e = eak_runtime::Engine::in_memory(Project::new("nets"));
    eak_runtime::fixtures::build_schematic(&mut e).unwrap();
    let r = drc::run(e.project());
    assert_eq!(r.state_of("DRC-028"), CheckState::Unknown);
    let why = reason(&r);
    assert!(
        why.contains("+3V3") && why.contains("missing input: allowed drop"),
        "{why}"
    );
    assert!(!why.contains("GND"), "{why}");
}

/// M9.8 (ADR-0076): a measurement of this revision at 1 A on `rail(true)`, to J2.1.
fn measured(p: &Project, volts: f64) -> bench::DropMeasurement {
    bench::DropMeasurement {
        board_serial: "SN-1".into(),
        revision: p.revision,
        input_sha256: eak_validation::report::project_hash(p),
        net: "PWR".into(),
        to: "J2.1".into(),
        current_a: 1.0,
        measured_v: volts,
        uncertainty_v: 0.002,
        instrument: "test record".into(),
        operator: "test".into(),
        measured_at: "test".into(),
    }
}

#[test]
fn bench_comparison_is_blocked_without_a_measurement() {
    let p = rail(true);
    let r = bench::compare(&p, &[]);
    assert_eq!(r.status, "BLOCKED");
    assert!(r.comparisons.is_empty());
    assert_eq!(r.unmeasured, vec!["PWR".to_string()]);
    assert!(r
        .limitations
        .iter()
        .any(|l| l.contains("EAK measures nothing")));
}

#[test]
fn bench_measurements_agree_disagree_or_are_refused() {
    use bench::Agreement::*;
    let p = rail(true);
    let mut wrong_pad = measured(&p, 0.021);
    wrong_pad.to = "J9.1".into();
    let mut old_board = measured(&p, 0.021);
    old_board.revision = p.revision + 1;
    let mut no_current = measured(&p, 0.021);
    no_current.current_a = 0.0;
    let ms = [
        measured(&p, 0.0215),
        measured(&p, 0.030),
        wrong_pad,
        old_board,
        no_current,
    ];
    let r = bench::compare(&p, &ms);
    assert_eq!(r.status, "MEASURED");
    assert!(r.unmeasured.is_empty(), "{:?}", r.unmeasured);
    let got: Vec<_> = r.comparisons.iter().map(|c| c.agreement).collect();
    assert_eq!(got, [Agrees, Disagrees, Unknown, Refused, Refused]);
    // 1 A x 0.0210 ohm, as DRC-028 computes it.
    let predicted = r.comparisons[0].predicted_v.unwrap();
    assert!((predicted - 0.0210).abs() < 1e-3, "{predicted}");
    assert!(r.comparisons[2].reason.contains("predicted sinks: J2.1"));
    assert!(r.comparisons[3]
        .reason
        .contains("measure a board of this revision"));
    assert!(r.comparisons[4].predicted_v.is_none());

    // Without a single power-output part the source of the measurement is not known.
    let q = rail(false);
    let r = bench::compare(&q, &[measured(&q, 0.021)]);
    assert_eq!(r.comparisons[0].agreement, Unknown);
    assert!(r.comparisons[0]
        .reason
        .contains("no single power-output part"));
}

/// M9.8 (ADR-0077): only a person records bench data through the engine; a recorded measurement
/// of the sample board still compares after its own recording, and is refused once the design
/// changes. The measured value here is test data set equal to the prediction, not a board's.
#[test]
fn bench_records_are_a_persons_and_bind_to_the_design() {
    use eak_runtime::command::Command as C;
    use eak_runtime::{fixtures, Actor, Approval, CommandRequest, Engine, OperationClass};
    let exec = |e: &mut Engine, actor: Actor, command: C| {
        let approval = Some(Approval {
            approved_by: "user".into(),
            max_class: OperationClass::Destructive,
            note: String::new(),
        });
        e.execute(CommandRequest {
            expected_revision: e.project().revision,
            actor,
            command,
            approval,
        })
    };
    let mut e = Engine::in_memory(Project::new("bench"));
    fixtures::build_schematic(&mut e).unwrap();
    fixtures::build_pcb(&mut e).unwrap();
    fixtures::declare_check_inputs(&mut e).unwrap();
    let built = e.project().clone();
    let path = eak_engineering::pathres::net_path(&built, "+3V3").expect("+3V3 copper path");
    let worst = path.worst().expect("a sink pad").clone();
    let mut m = measured(&built, 0.3 * worst.resistance_ohm);
    m.net = "+3V3".into();
    m.to = worst.to.clone();
    m.current_a = 0.3;
    m.uncertainty_v = 1e-6;
    let record = C::RecordBenchMeasurement {
        measurement: Box::new(m.clone()),
    };
    let lesson = C::RecordLesson {
        kind: eak_core::LessonKind::Observation,
        text: "regulator tab warm at 0.3 A".into(),
        board_serial: Some("SN-1".into()),
        finding_ids: vec![],
        author: "test".into(),
    };

    for cmd in [record.clone(), lesson.clone()] {
        let r = exec(&mut e, Actor::agent("bot"), cmd);
        assert!(!r.accepted, "an agent recorded bench data");
        assert!(
            format!("{:?}", r.error).contains("only a person"),
            "{:?}",
            r.error
        );
    }
    assert!(e.project().bench.is_empty());
    let mut future = m.clone();
    future.revision = built.revision + 1;
    let r = exec(
        &mut e,
        Actor::human(),
        C::RecordBenchMeasurement {
            measurement: Box::new(future),
        },
    );
    assert!(!r.accepted, "a board from a later revision was recorded");

    assert!(exec(&mut e, Actor::human(), record).accepted);
    let r = exec(&mut e, Actor::human(), lesson);
    assert!(
        r.accepted && r.created[0].starts_with("lsn"),
        "{:?}",
        r.error
    );
    let rep = bench::compare(e.project(), &[]);
    assert_eq!(rep.status, "MEASURED");
    assert_eq!(rep.lessons.len(), 1);
    let c = &rep.comparisons[0];
    assert!(c.recorded);
    assert_eq!(c.agreement, bench::Agreement::Agrees, "{}", c.reason);

    // A design edit after the board was built: the record stays, the comparison is refused.
    let r = exec(
        &mut e,
        Actor::human(),
        C::SetNetCurrent {
            net: "+3V3".into(),
            amps: Some(0.31),
        },
    );
    assert!(r.accepted, "{:?}", r.error);
    let rep = bench::compare(e.project(), &[]);
    assert_eq!(e.project().bench.measurements.len(), 1);
    assert_eq!(rep.comparisons[0].agreement, bench::Agreement::Refused);
    assert!(rep.comparisons[0].reason.contains("design has changed"));
    assert_eq!(rep.status, "BLOCKED");
}

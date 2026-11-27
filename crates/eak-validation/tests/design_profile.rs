//! ADR-0063 (M4.6): the design profile carries CONFIRMED and firm DERIVED values only, and its
//! readiness is enforced in the gates. Driven through `Engine::execute`.
//! Written without running (no local builds): CI decides.

use eak_core::requirements::{Operation, SourceKind};
use eak_core::{Project, ReqSource, ReqStatus, ReqUnit, ReqValue};
use eak_runtime::{Actor, Command as C, CommandRequest, Engine};
use eak_validation::profile::{self, ProfileStatus, GATE_ID};
use eak_validation::{gates, GateState};

fn set(e: &mut Engine, path: &str, status: ReqStatus, value: ReqValue) {
    let expected_revision = e.project().revision;
    let r = e.execute(CommandRequest {
        expected_revision,
        actor: Actor::human(),
        command: C::SetRequirementField {
            path: path.into(),
            status,
            value: Some(value),
            source: Some(ReqSource {
                kind: SourceKind::Client,
                reference: "kick-off call 2026-11-20".into(),
            }),
            derived_from: vec![],
            owner: Some("Client PM".into()),
            risk_if_wrong: (status == ReqStatus::NeedsConfirmation)
                .then(|| "the input stage is re-designed".to_string()),
            note: None,
            supersede: false,
        },
        approval: None,
    });
    assert!(r.accepted, "{path}: {:?}", r.error);
}

fn vin(max: f64) -> ReqValue {
    ReqValue::Range {
        min: Some(4.5),
        nom: Some(5.0),
        max: Some(max),
        unit: ReqUnit::Volt,
    }
}

fn flag(v: bool) -> ReqValue {
    ReqValue::Flag { value: v }
}

fn gate(p: &Project, id: &str) -> gates::Gate {
    gates::evaluate(p, None)
        .gates
        .into_iter()
        .find(|g| g.id == id)
        .unwrap()
}

#[test]
fn only_confirmed_values_are_carried_and_the_rest_is_excluded_with_a_reason() {
    let mut e = Engine::in_memory(Project::new("p"));
    set(
        &mut e,
        "supply.input_voltage",
        ReqStatus::Confirmed,
        vin(5.5),
    );
    set(
        &mut e,
        "domain.embedded_mcu",
        ReqStatus::NeedsConfirmation,
        flag(true),
    );
    let prof = profile::compile(e.project());
    let carried: Vec<&str> = prof.values.iter().map(|v| v.path.as_str()).collect();
    assert_eq!(carried, ["supply.input_voltage"]);
    let ex = prof
        .excluded
        .iter()
        .find(|x| x.path == "domain.embedded_mcu")
        .expect("the provisional class is excluded");
    assert!(ex.reason.contains("NEEDS_CONFIRMATION"), "{ex:?}");
    assert_eq!(prof.status, ProfileStatus::Blocked);
    assert!(prof.is_current_for(e.project()));

    // A different value from a second source is a conflict: the value leaves the profile.
    set(
        &mut e,
        "supply.input_voltage",
        ReqStatus::Confirmed,
        vin(6.0),
    );
    let prof = profile::compile(e.project());
    assert!(prof.values.iter().all(|v| v.path != "supply.input_voltage"));
    let ex = prof
        .excluded
        .iter()
        .find(|x| x.path == "supply.input_voltage")
        .unwrap();
    assert!(ex.reason.contains("conflicting"), "{ex:?}");
}

#[test]
fn readiness_is_a_required_gate_and_never_passes_with_missing_values() {
    let p = Project::new("blank");
    let g = gate(&p, GATE_ID);
    assert!(g.required);
    assert_eq!(g.state, GateState::Unknown);
    assert!(
        g.reasons.iter().any(|r| r.contains("is not ready")),
        "{:?}",
        g.reasons
    );
    let prof = profile::compile(&p);
    assert!(
        !prof
            .operation(Operation::ManufacturingRelease)
            .unwrap()
            .ready
    );
}

#[test]
fn a_safety_class_keeps_clearances_unknown_until_safety_spacing_is_ready() {
    let mut e = Engine::in_memory(Project::new("hv"));
    let before = gate(e.project(), "clearances");
    set(
        &mut e,
        "domain.ac_mains_hv",
        ReqStatus::Confirmed,
        flag(true),
    );
    let after = gate(e.project(), "clearances");
    assert_ne!(after.state, GateState::Pass);
    assert!(
        after
            .reasons
            .iter()
            .any(|r| r.contains("ac_mains_hv") && r.contains("SafetySpacing")),
        "{:?}",
        after.reasons
    );
    // Without a safety class the gate is what the copper checks say (no readiness reason).
    assert!(before.reasons.iter().all(|r| !r.contains("SafetySpacing")));
}

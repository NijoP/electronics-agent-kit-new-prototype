//! Schema v14 (ADR-0063) through the engine: RecordBomApproval and RevokeBomApproval are the only
//! write path into the BOM decisions. A decision snapshots its line, goes stale when the line
//! changes, is one undo step, is refused for an agent and for a line without the MPN it approves,
//! and survives a save and load. Written without running (no local builds): CI decides.

use eak_core::bom_approval::{self as bom, ApprovalState, BomDecision};
use eak_core::{from_json, to_json, Point, Project};
use eak_runtime::command::Command as C;
use eak_runtime::engine::*;
use eak_runtime::OperationClass;

const LDO: &str = "AMS1117-3.3_SOT-223";

fn run_as(e: &mut Engine, actor: Actor, cmd: C) -> CommandResponse {
    let rev = e.project().revision;
    let approval = (actor.kind == ActorKind::Agent).then(|| Approval {
        approved_by: "user".into(),
        max_class: OperationClass::Destructive,
        note: String::new(),
    });
    e.execute(CommandRequest {
        expected_revision: rev,
        actor,
        command: cmd,
        approval,
    })
}

fn ok(e: &mut Engine, cmd: C) -> CommandResponse {
    let name = cmd.name();
    let r = run_as(e, Actor::human(), cmd);
    assert!(r.accepted, "{name}: {:?}", r.error);
    r
}

fn refused_as(e: &mut Engine, actor: Actor, cmd: C) -> CommandResponse {
    let name = cmd.name();
    let before = e.project().clone();
    let r = run_as(e, actor, cmd);
    assert!(!r.accepted, "{name} was accepted");
    assert_eq!(
        e.project(),
        &before,
        "{name}: a refusal changed the project"
    );
    r
}

fn place(e: &mut Engine, comp: &str, x: f64) {
    ok(
        e,
        C::PlaceSymbol {
            sheet_id: None,
            component_id: comp.into(),
            position: Point::mm(x, 20.0),
            rotation: Default::default(),
            refdes: None,
            value: None,
        },
    );
}

fn value_of(e: &Engine, comp: &str) -> String {
    e.project()
        .schematic
        .symbols
        .values()
        .find(|s| s.component_id == comp)
        .map(|s| s.value.clone())
        .expect("placed")
}

fn decide(comp: &str, value: &str, decision: BomDecision, who: &str) -> C {
    C::RecordBomApproval {
        component_id: comp.into(),
        value: value.into(),
        decision,
        approver: who.into(),
        note: Some("checked against the requirement record".into()),
    }
}

#[test]
fn a_person_approves_a_line_and_the_decision_goes_stale_when_the_line_changes() {
    let mut e = Engine::in_memory(Project::new("v14"));
    place(&mut e, LDO, 10.0);
    let v = value_of(&e, LDO);
    assert_eq!(bom::state(e.project(), LDO, &v), ApprovalState::Unapproved);

    let rev = e.project().revision;
    ok(
        &mut e,
        decide(LDO, &v, BomDecision::Approved, " A. Engineer "),
    );
    let p = e.project();
    assert_eq!(bom::state(p, LDO, &v), ApprovalState::Approved);
    let a = bom::recorded(p, LDO, &v).unwrap();
    assert_eq!(a.approver, "A. Engineer", "the approver is trimmed");
    assert_eq!(
        a.revision,
        rev + 1,
        "stamped with the revision it commits as"
    );
    assert_eq!(a.line.mpn.as_deref(), Some("AMS1117-3.3"));
    assert_eq!(a.line.designators.len(), 1);
    assert!(a.at_unix_ms > 0);

    // The same decision again is no change.
    refused_as(
        &mut e,
        Actor::human(),
        decide(LDO, &v, BomDecision::Approved, "A. Engineer"),
    );

    // A second designator changes the line: the approval is stale, not approved.
    place(&mut e, LDO, 30.0);
    let s = bom::state(e.project(), LDO, &v);
    assert_eq!(
        s,
        ApprovalState::Stale {
            decision: BomDecision::Approved,
            changed: vec!["designators".into()],
        }
    );
    assert!(!s.is_approved());

    // A different MPN on the definition is a change too.
    ok(
        &mut e,
        C::SetComponentProperties {
            component_id: LDO.into(),
            manufacturer: Some("Advanced Monolithic Systems".into()),
            mpn: Some("AMS1117-3.3-ALT".into()),
            distributor: Some("C6186".into()),
            datasheet: None,
        },
    );
    let ApprovalState::Stale { changed, .. } = bom::state(e.project(), LDO, &v) else {
        panic!("still stale");
    };
    assert!(changed.contains(&"mpn".to_string()), "{changed:?}");

    // Deciding again covers the line as it is now; it is one undo step.
    ok(
        &mut e,
        decide(LDO, &v, BomDecision::Approved, "A. Engineer"),
    );
    assert_eq!(bom::state(e.project(), LDO, &v), ApprovalState::Approved);
    let rev = e.project().revision;
    assert!(e.undo(rev, &Actor::human()).accepted);
    assert!(matches!(
        bom::state(e.project(), LDO, &v),
        ApprovalState::Stale { .. }
    ));
    let rev = e.project().revision;
    assert!(e.redo(rev, &Actor::human()).accepted);
    assert_eq!(bom::state(e.project(), LDO, &v), ApprovalState::Approved);

    // Save and load keep the decision byte-stably.
    let text = to_json(e.project());
    let back = from_json(&text).expect("loads");
    assert_eq!(&back, e.project());
    assert_eq!(to_json(&back), text);

    // Revoking makes the line unapproved; revoking nothing is refused.
    ok(
        &mut e,
        C::RevokeBomApproval {
            component_id: LDO.into(),
            value: v.clone(),
        },
    );
    assert_eq!(bom::state(e.project(), LDO, &v), ApprovalState::Unapproved);
    refused_as(
        &mut e,
        Actor::human(),
        C::RevokeBomApproval {
            component_id: LDO.into(),
            value: v,
        },
    );
}

#[test]
fn an_agent_never_decides_and_bad_decisions_are_refused() {
    let mut e = Engine::in_memory(Project::new("v14-agent"));
    place(&mut e, LDO, 10.0);
    let v = value_of(&e, LDO);

    // An agent cannot approve, reject or revoke, even with an approval for the class.
    for d in [BomDecision::Approved, BomDecision::Rejected] {
        let r = refused_as(&mut e, Actor::agent("claude"), decide(LDO, &v, d, "agent"));
        assert!(
            format!("{:?}", r.error).contains("only a person"),
            "{:?}",
            r.error
        );
    }
    let batch = C::Batch {
        commands: vec![decide(LDO, &v, BomDecision::Approved, "agent")],
        label: None,
    };
    refused_as(&mut e, Actor::agent("claude"), batch);
    ok(
        &mut e,
        decide(LDO, &v, BomDecision::Rejected, "A. Engineer"),
    );
    assert_eq!(bom::state(e.project(), LDO, &v), ApprovalState::Rejected);
    refused_as(
        &mut e,
        Actor::agent("claude"),
        C::RevokeBomApproval {
            component_id: LDO.into(),
            value: v.clone(),
        },
    );

    // No approver, or a line no symbol uses, is refused.
    refused_as(
        &mut e,
        Actor::human(),
        decide(LDO, &v, BomDecision::Approved, "  "),
    );
    refused_as(
        &mut e,
        Actor::human(),
        decide(LDO, "no-such-value", BomDecision::Approved, "A. Engineer"),
    );

    // Without an MPN there is nothing to approve; rejecting stays possible.
    ok(
        &mut e,
        C::SetComponentProperties {
            component_id: LDO.into(),
            manufacturer: None,
            mpn: None,
            distributor: None,
            datasheet: None,
        },
    );
    let r = refused_as(
        &mut e,
        Actor::human(),
        decide(LDO, &v, BomDecision::Approved, "A. Engineer"),
    );
    assert!(format!("{:?}", r.error).contains("MPN"), "{:?}", r.error);
    ok(&mut e, decide(LDO, &v, BomDecision::Rejected, "B. Buyer"));
    assert_eq!(bom::state(e.project(), LDO, &v), ApprovalState::Rejected);
}

#[test]
fn a_decision_for_a_deleted_line_is_reported_as_orphaned() {
    let mut e = Engine::in_memory(Project::new("v14-orphan"));
    place(&mut e, LDO, 10.0);
    let v = value_of(&e, LDO);
    ok(
        &mut e,
        decide(LDO, &v, BomDecision::Approved, "A. Engineer"),
    );
    let symbol_id = e.project().schematic.symbols.keys().next().unwrap().clone();
    ok(&mut e, C::DeleteSymbol { symbol_id });
    assert_eq!(bom::state(e.project(), LDO, &v), ApprovalState::Orphaned);
    let report = bom::report(e.project());
    assert_eq!(report.len(), 1);
    assert_eq!(report[0].state, ApprovalState::Orphaned);
    assert!(report[0].line.is_none());
}

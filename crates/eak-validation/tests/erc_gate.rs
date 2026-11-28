//! M6.5: the required `schematic_erc` gate traces every non-stress ERC rule into the gate report.
//! PASS on the ERC-clean reference schematic, FAIL on an ERC error, UNKNOWN with no schematic.

use eak_core::Project;
use eak_runtime::{fixtures, Engine};
use eak_validation::gates::{self, Gate};
use eak_validation::GateState;

fn schematic_erc(p: &Project) -> Gate {
    let r = gates::evaluate(p, None);
    r.gates
        .into_iter()
        .find(|g| g.id == "schematic_erc")
        .unwrap()
}

fn reference() -> Project {
    let mut e = Engine::in_memory(Project::new("erc-gate"));
    fixtures::build_schematic(&mut e).unwrap();
    e.project().clone()
}

#[test]
fn schematic_erc_gate_passes_the_clean_reference_and_lists_its_rules() {
    let g = schematic_erc(&reference());
    assert_eq!(g.state, GateState::Pass, "{:?}", g.reasons);
    assert!(g.required);
    let rules = &g.evidence[0].rule_ids;
    for id in ["ERC-001", "ERC-003", "ERC-006", "ERC-014", "ERC-021"] {
        assert!(rules.iter().any(|r| r == id), "{id} not traced: {rules:?}");
    }
    // Part-stress rules belong to the part_ratings gate, not this one.
    for id in ["ERC-011", "ERC-022", "ERC-025"] {
        assert!(!rules.iter().any(|r| r == id), "{id} traced twice");
    }
}

#[test]
fn schematic_erc_gate_fails_on_an_erc_error() {
    let mut p = reference();
    let s = p.schematic.symbols.values_mut().next().unwrap();
    s.refdes = "R?".into();
    let g = schematic_erc(&p);
    assert_eq!(g.state, GateState::Fail);
    assert!(
        g.reasons.iter().any(|r| r.starts_with("ERC-007")),
        "{:?}",
        g.reasons
    );
    assert!(!gates::evaluate(&p, None).required_passed);
}

#[test]
fn schematic_erc_gate_is_unknown_without_a_schematic() {
    let g = schematic_erc(&Project::new("empty"));
    assert_eq!(g.state, GateState::Unknown);
    assert!(g.reasons.iter().any(|r| r.contains("no schematic symbols")));
}

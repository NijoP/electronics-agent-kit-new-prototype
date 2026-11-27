//! Electrical rule coverage with explicit UNKNOWN and NOT_IMPLEMENTED reporting (M8.1, ADR-0064).
//!
//! One row per electrical concern of the current revision:
//! * every ERC rule and every electrical DRC rule, with the state its report gave it (PASS,
//!   FAIL, WARNING, UNKNOWN, DISABLED, ...), the reason, its source and the state of that source
//!   (registry, ADR-0061);
//! * every check the ERC and DRC reports list as not implemented;
//! * every concern of an active domain class that no evaluator covers (ADR-0061).
//!
//! The report is never complete while a NOT_IMPLEMENTED row exists, and a PASS row says only that
//! the implemented rule found nothing among the objects it evaluated.

use crate::report::{project_hash, Report};
use crate::rules::{self, SourceState};
use crate::state::CheckState;
use crate::{drc, erc};
use eak_core::Project;
use serde::Serialize;

/// DRC rules that check an electrical property (the rest are geometry, fabrication or legend).
pub const ELECTRICAL_DRC: [&str; 12] = [
    "DRC-002", "DRC-003", "DRC-004", "DRC-008", "DRC-010", "DRC-014", "DRC-018", "DRC-024",
    "DRC-025", "DRC-026", "DRC-027", "DRC-028",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RowState {
    /// The implemented rule ran; see `check_state`.
    Evaluated,
    /// No evaluator in this build.
    NotImplemented,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CoverageRow {
    /// A rule id, or the report or domain class that names the missing check.
    pub id: String,
    pub description: String,
    pub row: RowState,
    /// The rule's state; `None` for a NOT_IMPLEMENTED row.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check_state: Option<CheckState>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub reason: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_state: Option<SourceState>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct Counts {
    pub pass: usize,
    pub fail: usize,
    pub warning: usize,
    pub unknown: usize,
    pub disabled: usize,
    pub other: usize,
    pub not_implemented: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ElectricalCoverage {
    pub project_id: String,
    pub revision: u64,
    pub input_sha256: String,
    pub rows: Vec<CoverageRow>,
    pub counts: Counts,
    /// Always false while any row is NOT_IMPLEMENTED.
    pub complete: bool,
    pub statement: &'static str,
}

fn rule_rows(r: &Report, only: Option<&[&str]>, rows: &mut Vec<CoverageRow>) {
    let reg = rules::registry();
    for info in &r.rules {
        if only.is_some_and(|ids| !ids.contains(&info.id.as_str())) {
            continue;
        }
        let rr = r.rule_results.iter().find(|x| x.rule_id == info.id);
        rows.push(CoverageRow {
            id: info.id.clone(),
            description: info.description.clone(),
            row: RowState::Evaluated,
            // A rule the report did not state is UNKNOWN, never PASS.
            check_state: Some(rr.map_or(CheckState::Unknown, |x| x.state)),
            reason: rr.map(|x| x.reason.clone()).unwrap_or_default(),
            source: info.source.clone(),
            source_state: reg.rule(&info.id).map(|x| x.source_state),
        });
    }
}

fn missing(id: &str, description: &str, rows: &mut Vec<CoverageRow>) {
    rows.push(CoverageRow {
        id: id.into(),
        description: description.into(),
        row: RowState::NotImplemented,
        check_state: None,
        reason: String::new(),
        source: String::new(),
        source_state: None,
    });
}

/// The electrical coverage of `p`'s current revision.
pub fn electrical(p: &Project) -> ElectricalCoverage {
    let erc = erc::run(p);
    let drc = drc::run(p);
    let mut rows = vec![];
    rule_rows(&erc, None, &mut rows);
    rule_rows(&drc, Some(&ELECTRICAL_DRC[..]), &mut rows);
    for n in &erc.not_implemented {
        missing("ERC", n, &mut rows);
    }
    for n in &drc.not_implemented {
        missing("DRC", n, &mut rows);
    }
    for u in rules::compose(p).not_covered {
        missing(&format!("domain.{}", u.class), &u.concern, &mut rows);
    }
    let mut counts = Counts::default();
    for r in &rows {
        match r.check_state {
            None => counts.not_implemented += 1,
            Some(CheckState::Pass) => counts.pass += 1,
            Some(CheckState::Fail) => counts.fail += 1,
            Some(CheckState::Warning) => counts.warning += 1,
            Some(CheckState::Unknown) => counts.unknown += 1,
            Some(CheckState::Disabled) => counts.disabled += 1,
            Some(_) => counts.other += 1,
        }
    }
    ElectricalCoverage {
        project_id: p.id.clone(),
        revision: p.revision,
        input_sha256: project_hash(p),
        complete: counts.not_implemented == 0,
        rows,
        counts,
        statement: "A PASS row means the implemented rule found nothing among the objects it evaluated; it does not prove the concern absent. NOT_IMPLEMENTED rows have no evaluator in this build.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coverage_lists_every_erc_rule_the_electrical_drc_rules_and_what_is_missing() {
        let p = Project::new("empty");
        let c = electrical(&p);
        let ids: Vec<&str> = c.rows.iter().map(|r| r.id.as_str()).collect();
        for id in ["ERC-001", "ERC-025", "DRC-002", "DRC-028"] {
            assert!(ids.contains(&id), "{id}");
        }
        assert!(
            !ids.contains(&"DRC-009"),
            "the outline is not an electrical rule"
        );
        assert!(c.counts.not_implemented > 0);
        assert!(!c.complete, "never complete while a check has no evaluator");
        let total = c.counts.pass
            + c.counts.fail
            + c.counts.warning
            + c.counts.unknown
            + c.counts.disabled
            + c.counts.other
            + c.counts.not_implemented;
        assert_eq!(total, c.rows.len());
        for r in &c.rows {
            match r.row {
                RowState::Evaluated => assert!(r.check_state.is_some(), "{}", r.id),
                RowState::NotImplemented => assert!(r.check_state.is_none(), "{}", r.id),
            }
        }
    }
}

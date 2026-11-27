//! The unified checks workspace (M8.8, ADR-0069): every finding of the ERC, DRC, MECH and DFM
//! reports of one revision in one list, linked to the design objects it names, with the next
//! action that resolves it; plus one item for every rule that could not be evaluated, so missing
//! inputs sit in the same queue as violations instead of hiding behind a clean finding list.
//!
//! Remediation is checked by [`compare`]: finding ids are stable (`report::finding_id`), so the
//! ids of an earlier run tell which items a change resolved, which persist and which are new.
//! Nothing here stores state or edits the design.

use crate::report::{project_hash, Report, Severity};
use crate::state::CheckState;
use crate::{dfm, drc, erc, mech};
use eak_core::{Id, Point, Project};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Action {
    /// A violation: change the design (the item's `fix` says how).
    FixDesign,
    /// The rule could not run: declare the missing input named in `message`.
    ProvideInput,
    /// A person must review and approve.
    HumanReview,
    /// Switched off in the project's rule configuration: re-enable it or accept the gap.
    ReviewDisabledRule,
    /// Advisory; no change required.
    Note,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    /// The finding id, or `<rule_id>-state` for a rule that was not evaluated.
    pub id: String,
    pub check: String,
    pub rule_id: String,
    pub state: CheckState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub severity: Option<Severity>,
    pub message: String,
    pub objects: Vec<Id>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<Point>,
    pub action: Action,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Workspace {
    pub project_id: String,
    pub revision: u64,
    pub input_sha256: String,
    /// Most urgent first: FIX_DESIGN errors, missing inputs, reviews, disabled rules, notes.
    pub items: Vec<Item>,
    /// Object id -> the ids of the items that name it (cross-probing).
    pub by_object: BTreeMap<Id, Vec<String>>,
    pub counts: BTreeMap<String, usize>,
    pub not_implemented: Vec<String>,
}

fn action(state: CheckState, severity: Option<Severity>) -> Action {
    match (severity, state) {
        (Some(Severity::Error), _) => Action::FixDesign,
        (Some(Severity::Warning), _) => Action::FixDesign,
        (Some(Severity::Info), _) => Action::Note,
        (None, CheckState::RequiresHumanApproval) => Action::HumanReview,
        (None, CheckState::Disabled) => Action::ReviewDisabledRule,
        (None, _) => Action::ProvideInput,
    }
}

fn urgency(i: &Item) -> (u8, Action) {
    let sev = match i.severity {
        Some(Severity::Error) => 0,
        None => 1,
        Some(Severity::Warning) => 2,
        Some(Severity::Info) => 3,
    };
    (sev, i.action)
}

/// The workspace of explicit reports (they must be of the current revision of `p`).
pub fn from_reports(p: &Project, reports: &[Report]) -> Workspace {
    let mut items = vec![];
    let mut not_implemented = vec![];
    for r in reports {
        for f in &r.findings {
            let state = r.state_of(&f.rule_id);
            items.push(Item {
                id: f.id.clone(),
                check: r.check.clone(),
                rule_id: f.rule_id.clone(),
                state,
                severity: Some(f.severity),
                message: f.message.clone(),
                objects: f.objects.clone(),
                location: f.location,
                action: action(state, Some(f.severity)),
                fix: f.suggested_fix.clone(),
            });
        }
        for rr in &r.rule_results {
            let unresolved = matches!(
                rr.state,
                CheckState::Unknown | CheckState::RequiresHumanApproval | CheckState::Disabled
            );
            if !unresolved {
                continue;
            }
            let reason = if rr.reason.is_empty() {
                "not evaluated".to_string()
            } else {
                rr.reason.clone()
            };
            items.push(Item {
                id: format!("{}-state", rr.rule_id),
                check: r.check.clone(),
                rule_id: rr.rule_id.clone(),
                state: rr.state,
                severity: None,
                message: format!("{} is {:?}: {reason}", rr.rule_id, rr.state),
                objects: vec![],
                location: None,
                action: action(rr.state, None),
                fix: None,
            });
        }
        not_implemented.extend(
            r.not_implemented
                .iter()
                .map(|n| format!("{}: {n}", r.check)),
        );
    }
    items.sort_by(|a, b| urgency(a).cmp(&urgency(b)).then_with(|| a.id.cmp(&b.id)));
    let mut by_object: BTreeMap<Id, Vec<String>> = BTreeMap::new();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for i in &items {
        for o in &i.objects {
            by_object.entry(o.clone()).or_default().push(i.id.clone());
        }
        let key = serde_json::to_value(i.action)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default();
        *counts.entry(key).or_default() += 1;
    }
    Workspace {
        project_id: p.id.clone(),
        revision: p.revision,
        input_sha256: project_hash(p),
        items,
        by_object,
        counts,
        not_implemented,
    }
}

/// The workspace of `p`'s current revision (ERC, DRC, MECH and DFM with the built-in profile).
pub fn build(p: &Project) -> Workspace {
    let reports = [
        erc::run(p),
        drc::run(p),
        mech::run(p),
        dfm::run(p, &dfm::fabricator_standard()),
    ];
    from_reports(p, &reports)
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct Remediation {
    /// In the earlier run, gone now.
    pub resolved: Vec<String>,
    /// In both runs.
    pub persisting: Vec<String>,
    /// Only in this run.
    pub new: Vec<String>,
}

/// Which earlier item ids `now` resolves, keeps and adds. Ids are stable across revisions.
pub fn compare(earlier: &[String], now: &Workspace) -> Remediation {
    let before: BTreeSet<&str> = earlier.iter().map(String::as_str).collect();
    let after: BTreeSet<&str> = now.items.iter().map(|i| i.id.as_str()).collect();
    let own = |s: &&str| s.to_string();
    Remediation {
        resolved: before.difference(&after).map(own).collect(),
        persisting: before.intersection(&after).map(own).collect(),
        new: after.difference(&before).map(own).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unevaluated_rules_sit_in_the_queue_and_compare_tracks_remediation() {
        let p = Project::new("ws");
        let w = build(&p);
        // An empty project leaves rules UNKNOWN (e.g. MECH-001 without a height limit).
        let mech1 = w.items.iter().find(|i| i.id == "MECH-001-state").unwrap();
        assert_eq!(mech1.action, Action::ProvideInput);
        assert_eq!(mech1.state, CheckState::Unknown);
        assert!(w.counts["PROVIDE_INPUT"] > 0);
        // Declaring the limit resolves that item; nothing is invented.
        let earlier: Vec<String> = w.items.iter().map(|i| i.id.clone()).collect();
        let mut q = p.clone();
        q.constraints.max_component_height = Some(10_000_000);
        let r = compare(&earlier, &build(&q));
        assert!(r.resolved.contains(&"MECH-001-state".to_string()), "{r:?}");
        assert_eq!(
            r.resolved.len() + r.persisting.len(),
            earlier.iter().collect::<BTreeSet<_>>().len()
        );
    }
}

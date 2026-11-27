//! The design profile: what the project's engineering may rely on, compiled for one revision from
//! CONFIRMED and firm DERIVED requirement values only (M4.6, ADR-0063).
//!
//! The profile is a validation artifact, not IR: it is recomputed from the requirement record
//! (ADR-0057, ADR-0060) and the rule composition (ADR-0061), bound to the revision and input
//! hash, and stored as evidence by the harness. A NEEDS_CONFIRMATION value, a value in conflict,
//! or a value DERIVED from one that is not firm is never part of it: it is listed as excluded,
//! with the reason. Nothing is defaulted.
//!
//! Readiness is enforced in the gates ([`readiness_gates`]): `requirements_ready` is required,
//! and a recorded safety or power class makes the clearance or electrical-constraint gate
//! UNKNOWN while the requirement values those checks rest on are not ready.

use crate::gates::{unknown_unless_failed, Evidence, Gate, GateState};
use crate::report::project_hash;
use crate::rules::{self, ComposedRule};
use eak_core::requirements::{self as rq, Level, Operation};
use eak_core::{Project, ReqSource, ReqStatus, ReqValue};
use serde::Serialize;
use sha2::{Digest, Sha256};

/// A value the profile carries: CONFIRMED, or DERIVED from firm values.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProfileValue {
    pub path: String,
    pub label: String,
    pub status: ReqStatus,
    pub value: ReqValue,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<ReqSource>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub derived_from: Vec<String>,
}

/// A recorded value the profile leaves out, and why.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Excluded {
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<ReqStatus>,
    pub level: Level,
    pub reason: String,
}

/// Whether an operation's requirement values are ready.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Readiness {
    pub operation: Operation,
    pub label: &'static str,
    pub ready: bool,
    /// Paths that keep it from being ready, with the level each has and needs.
    pub missing: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ProfileStatus {
    /// Every operation is ready, the classification is firm and no required rule is weakened.
    Ready,
    /// Ready, but active domain classes have concerns no evaluator covers: a person reviews them.
    ReviewRequired,
    /// A requirement value, the classification or the rule configuration blocks engineering.
    Blocked,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DesignProfile {
    pub project_id: String,
    pub revision: u64,
    /// SHA-256 of the canonical EAK-IR the profile was compiled from.
    pub input_sha256: String,
    /// SHA-256 of the profile's content (values, classes, rules): equal profiles, equal hash.
    pub profile_sha256: String,
    pub tool: String,
    pub registry_version: u32,
    pub status: ProfileStatus,
    pub archetypes: Vec<String>,
    pub overlays: Vec<String>,
    pub values: Vec<ProfileValue>,
    pub excluded: Vec<Excluded>,
    pub operations: Vec<Readiness>,
    pub rules: Vec<ComposedRule>,
    /// Why the profile is BLOCKED (empty otherwise).
    pub blocking: Vec<String>,
    /// What a person must review before the profile is READY.
    pub review: Vec<String>,
    pub not_implemented: Vec<&'static str>,
    pub limitations: Vec<&'static str>,
}

impl DesignProfile {
    /// A profile only speaks for the revision and canonical input it was compiled from.
    pub fn is_current_for(&self, p: &Project) -> bool {
        self.project_id == p.id
            && self.revision == p.revision
            && self.input_sha256 == project_hash(p)
    }
    pub fn operation(&self, op: Operation) -> Option<&Readiness> {
        self.operations.iter().find(|r| r.operation == op)
    }
}

fn exclusion(status: Option<ReqStatus>, level: Level, conflicts: usize) -> Option<String> {
    if conflicts > 0 {
        return Some(format!(
            "{conflicts} conflicting value(s) not resolved: a person resolves them"
        ));
    }
    match (status, level) {
        (Some(ReqStatus::Confirmed), _) => None,
        (Some(ReqStatus::Derived), Level::Firm) => None,
        (Some(ReqStatus::Derived), _) => Some("DERIVED from a value that is not firm".to_string()),
        (Some(ReqStatus::NeedsConfirmation), _) => {
            Some("NEEDS_CONFIRMATION: a person confirms it".to_string())
        }
        (Some(ReqStatus::NotApplicable), _) => Some("NOT_APPLICABLE: no value".to_string()),
        (Some(ReqStatus::Unknown) | None, _) => Some("UNKNOWN: no value".to_string()),
    }
}

/// Compile the design profile of `p`'s current revision.
pub fn compile(p: &Project) -> DesignProfile {
    let report = rq::evaluate(&p.requirement_set);
    let composition = rules::compose(p);
    let mut values = vec![];
    let mut excluded = vec![];
    for f in report.fields.iter().chain(&report.domain) {
        if !f.recorded || !f.items.is_empty() {
            continue; // nothing recorded, or an item list (its items' fields are listed)
        }
        match (exclusion(f.status, f.level, f.conflicts.len()), &f.value) {
            (None, Some(v)) => values.push(ProfileValue {
                path: f.path.clone(),
                label: f.label.clone(),
                status: f.status.unwrap_or(ReqStatus::Unknown),
                value: v.clone(),
                source: f.source.clone(),
                derived_from: f.derived_from.clone(),
            }),
            (reason, _) => {
                // NOT_APPLICABLE is a firm decision without a value: neither carried nor excluded.
                if f.status == Some(ReqStatus::NotApplicable) {
                    continue;
                }
                excluded.push(Excluded {
                    path: f.path.clone(),
                    status: f.status,
                    level: f.level,
                    reason: reason.unwrap_or_else(|| "no value".to_string()),
                })
            }
        }
    }
    let operations: Vec<Readiness> = report
        .operations
        .iter()
        .map(|o| Readiness {
            operation: o.operation,
            label: o.label,
            ready: o.ready,
            missing: o
                .blocked_by
                .iter()
                .map(|b| format!("{} ({:?}, needs {:?})", b.path, b.level, b.needs))
                .collect(),
        })
        .collect();
    let firm = |kind: &str| -> Vec<String> {
        composition
            .active
            .iter()
            .filter(|a| a.kind == kind)
            .map(|a| a.id.clone())
            .collect()
    };
    let archetypes = firm("archetype");
    let overlays = firm("overlay");
    let mut blocking = vec![];
    blocking.extend(composition.conflicts().filter_map(|r| r.conflict.clone()));
    if archetypes.is_empty() {
        blocking.push(
            "no archetype is recorded as applying: the board's domain is not classified".into(),
        );
    }
    for id in &composition.not_firm {
        blocking.push(format!("domain.{id} is not firm"));
    }
    for o in operations.iter().filter(|o| !o.ready) {
        blocking.push(format!(
            "{} is not ready: {} value(s) missing or not firm",
            o.label,
            o.missing.len()
        ));
    }
    let review: Vec<String> = composition
        .not_covered
        .iter()
        .map(|u| format!("{}: {}", u.class, u.concern))
        .collect();
    let status = if !blocking.is_empty() {
        ProfileStatus::Blocked
    } else if !review.is_empty() {
        ProfileStatus::ReviewRequired
    } else {
        ProfileStatus::Ready
    };
    let mut h = Sha256::new();
    let content = serde_json::json!({
        "values": values,
        "archetypes": archetypes,
        "overlays": overlays,
        "rules": composition.rules,
        "registry_version": composition.registry_version,
    });
    h.update(content.to_string().as_bytes());
    DesignProfile {
        project_id: p.id.clone(),
        revision: p.revision,
        input_sha256: project_hash(p),
        profile_sha256: format!("{:x}", h.finalize()),
        tool: format!("eak-validation {} profile", env!("CARGO_PKG_VERSION")),
        registry_version: composition.registry_version,
        status,
        archetypes,
        overlays,
        values,
        excluded,
        operations,
        rules: composition.rules,
        blocking,
        review,
        not_implemented: vec![
            "cross-field consistency (rail currents against the budget, rail voltages against the input range)",
            "comparison of profile values with the project's declared net constraints",
            "a recorded review of uncovered domain concerns",
        ],
        limitations: vec![
            "the profile carries requirement values only; the rules' limits are the project's declared constraints",
            "readiness is the operation table of ADR-0057, EAK's own, not a standard",
        ],
    }
}

/// Domain classes whose safety spacing rests on the requirement values (ADR-0060).
const SAFETY_CLASSES: [&str; 3] = ["ac_mains_hv", "high_voltage", "galvanic_isolation"];
/// Domain classes whose copper and power sizing rests on the requirement values.
const POWER_CLASSES: [&str; 4] = ["dcdc_power", "battery_bms", "motor_control", "high_current"];

/// Id of the required readiness gate.
pub const GATE_ID: &str = "requirements_ready";

/// Readiness enforcement in the gates:
/// * appends the required `requirements_ready` gate: `PASS` only when every operation of the
///   requirement record is ready (all values firm, no conflict), `UNKNOWN` otherwise with what is
///   missing;
/// * while a safety class is recorded as applying and safety spacing is not ready, `clearances`
///   is never `PASS`; while a power class applies and power sizing is not ready,
///   `electrical_constraints` is never `PASS`.
pub(crate) fn readiness_gates(p: &Project, gates: &mut Vec<Gate>) {
    let profile = compile(p);
    let mut g = Gate {
        id: GATE_ID.into(),
        title: "Requirement values the engineering rests on are confirmed or derived from confirmed values".into(),
        state: GateState::Pass,
        required: true,
        reasons: vec![],
        evidence: vec![Evidence {
            source: "PROFILE".into(),
            rule_ids: vec![],
            finding_ids: vec![],
            detail: format!(
                "design profile {} ({:?}), {} value(s) carried, {} excluded",
                &profile.profile_sha256[..12],
                profile.status,
                profile.values.len(),
                profile.excluded.len()
            ),
        }],
    };
    for o in profile.operations.iter().filter(|o| !o.ready) {
        let shown: Vec<&str> = o.missing.iter().take(5).map(String::as_str).collect();
        let more = o.missing.len().saturating_sub(shown.len());
        let tail = if more > 0 {
            format!(" and {more} more")
        } else {
            String::new()
        };
        unknown_unless_failed(
            &mut g,
            format!("{} is not ready: {}{tail}", o.label, shown.join(", ")),
        );
    }
    gates.push(g);
    let active = |set: &[&str]| -> Vec<&str> {
        profile
            .archetypes
            .iter()
            .chain(&profile.overlays)
            .map(String::as_str)
            .filter(|id| set.contains(id))
            .collect()
    };
    let enforce = |gates: &mut Vec<Gate>, gate: &str, op: Operation, classes: Vec<&str>| {
        if classes.is_empty() || profile.operation(op).is_none_or(|o| o.ready) {
            return;
        }
        if let Some(g) = gates.iter_mut().find(|g| g.id == gate) {
            unknown_unless_failed(
                g,
                format!(
                    "{} apply but {:?} is not ready: the limits this gate checks rest on requirement values that are not firm",
                    classes.join(", "),
                    op
                ),
            );
        }
    };
    enforce(
        &mut *gates,
        "clearances",
        Operation::SafetySpacing,
        active(&SAFETY_CLASSES),
    );
    enforce(
        &mut *gates,
        "electrical_constraints",
        Operation::PowerSizing,
        active(&POWER_CLASSES),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_record_compiles_a_blocked_profile_with_no_values() {
        let p = Project::new("empty");
        let prof = compile(&p);
        assert_eq!(prof.status, ProfileStatus::Blocked);
        assert!(prof.values.is_empty());
        assert!(prof.blocking.iter().any(|b| b.contains("not classified")));
        assert!(prof.is_current_for(&p));
        // Deterministic: the same revision compiles the same profile.
        assert_eq!(compile(&p), prof);
    }

    #[test]
    fn exclusion_reasons_never_admit_unconfirmed_values() {
        use ReqStatus::*;
        assert_eq!(exclusion(Some(Confirmed), Level::Firm, 0), None);
        assert_eq!(exclusion(Some(Derived), Level::Firm, 0), None);
        assert!(exclusion(Some(Derived), Level::Provisional, 0).is_some());
        assert!(exclusion(Some(NeedsConfirmation), Level::Provisional, 0).is_some());
        assert!(exclusion(Some(Confirmed), Level::Missing, 1).is_some());
        assert!(exclusion(Some(Unknown), Level::Missing, 0).is_some());
        assert!(exclusion(None, Level::Missing, 0).is_some());
    }
}

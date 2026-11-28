//! Structured BOM approvals (schema v14, ADR-0063; roadmap M5.8).
//!
//! A person decides on one BOM line (a component definition at one value, the grouping the
//! manufacturing BOM uses): approved or rejected. The record keeps a snapshot of what the line was
//! when the decision was made: designators, manufacturer, MPN, supplier part numbers, footprint and
//! datasheet reference. A decision covers only that snapshot: once the line changes, the decision
//! is **stale** and the line is not approved until a person decides again. Stock and price are not
//! part of the snapshot: they change without the part changing, and their freshness is the sourcing
//! report's concern (M5.9). An approval is a person's decision about the part choice; it is not
//! verification and says nothing about availability.

use crate::ir::Project;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A person's decision on one BOM line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BomDecision {
    Approved,
    Rejected,
}

/// What a BOM line was when a person decided on it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BomLineSnapshot {
    /// Reference designators of the line, sorted.
    pub designators: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manufacturer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mpn: Option<String>,
    /// Supplier key -> the supplier's part number, from the definition's offers (and the legacy
    /// `distributor` field when no offer for that supplier exists).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub supplier_parts: BTreeMap<String, String>,
    /// Footprint name of the component definition.
    pub footprint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub datasheet: Option<String>,
}

/// One recorded decision. The list on the project is sorted by (`component_id`, `value`) and
/// holds at most one decision per line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BomApproval {
    pub component_id: String,
    pub value: String,
    pub decision: BomDecision,
    /// The person who decided.
    pub approver: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Engine time of the decision (milliseconds since the Unix epoch).
    pub at_unix_ms: u64,
    /// Project revision the decision was committed as.
    pub revision: u64,
    pub line: BomLineSnapshot,
}

/// The decision state of one BOM line, derived from the record and the current design.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ApprovalState {
    /// No person has decided on this line.
    Unapproved,
    /// A person approved the line as it is now.
    Approved,
    /// A person rejected the line as it is now.
    Rejected,
    /// A person decided on the line as it was; `changed` names what differs now. Not approved.
    Stale {
        decision: BomDecision,
        changed: Vec<String>,
    },
    /// A decision is recorded for a line that is no longer in the schematic.
    Orphaned,
}

impl ApprovalState {
    /// Only a current approval counts as approved.
    pub fn is_approved(&self) -> bool {
        matches!(self, ApprovalState::Approved)
    }
}

/// One BOM line with its decision state, for the approval report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineApproval {
    pub component_id: String,
    pub value: String,
    /// The line as it is now (`None` for an orphaned decision).
    pub line: Option<BomLineSnapshot>,
    pub state: ApprovalState,
    /// The recorded decision, current or not.
    pub record: Option<BomApproval>,
}

fn present(v: &Option<String>) -> Option<String> {
    v.as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
}

/// The BOM line keys of the schematic (component definition, value), sorted.
pub fn line_keys(p: &Project) -> Vec<(String, String)> {
    let mut keys: Vec<(String, String)> = p
        .schematic
        .symbols
        .values()
        .map(|s| (s.component_id.clone(), s.value.clone()))
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

/// The line `component_id` at `value` as it is now, or `None` when no schematic symbol uses it.
/// A definition missing from the project library gives a snapshot with only the designators.
pub fn snapshot(p: &Project, component_id: &str, value: &str) -> Option<BomLineSnapshot> {
    let mut designators: Vec<String> = p
        .schematic
        .symbols
        .values()
        .filter(|s| s.component_id == component_id && s.value == value)
        .map(|s| s.refdes.clone())
        .collect();
    if designators.is_empty() {
        return None;
    }
    designators.sort();
    let Some(def) = p.library.get(component_id) else {
        return Some(BomLineSnapshot {
            designators,
            manufacturer: None,
            mpn: None,
            supplier_parts: BTreeMap::new(),
            footprint: String::new(),
            datasheet: None,
        });
    };
    let mut supplier_parts = BTreeMap::new();
    for o in &def.supplier_offers {
        let part = o.supplier_part.trim();
        if !part.is_empty() {
            supplier_parts.insert(o.supplier.clone(), part.to_string());
        }
    }
    if let Some(d) = present(&def.distributor) {
        supplier_parts.entry("distributor".to_string()).or_insert(d);
    }
    Some(BomLineSnapshot {
        designators,
        manufacturer: present(&def.manufacturer),
        mpn: present(&def.mpn),
        supplier_parts,
        footprint: def.footprint.name.clone(),
        datasheet: present(&def.datasheet),
    })
}

/// What differs between the snapshot a decision covered and the line now.
pub fn changes(then: &BomLineSnapshot, now: &BomLineSnapshot) -> Vec<String> {
    let checks = [
        ("designators", then.designators == now.designators),
        ("manufacturer", then.manufacturer == now.manufacturer),
        ("mpn", then.mpn == now.mpn),
        ("supplier_parts", then.supplier_parts == now.supplier_parts),
        ("footprint", then.footprint == now.footprint),
        ("datasheet", then.datasheet == now.datasheet),
    ];
    checks
        .into_iter()
        .filter(|(_, same)| !same)
        .map(|(name, _)| name.to_string())
        .collect()
}

/// The recorded decision for one line, current or not.
pub fn recorded<'a>(p: &'a Project, component_id: &str, value: &str) -> Option<&'a BomApproval> {
    p.bom_approvals
        .iter()
        .find(|a| a.component_id == component_id && a.value == value)
}

/// The decision state of one line.
pub fn state(p: &Project, component_id: &str, value: &str) -> ApprovalState {
    let now = snapshot(p, component_id, value);
    match (recorded(p, component_id, value), now) {
        (None, _) => ApprovalState::Unapproved,
        (Some(_), None) => ApprovalState::Orphaned,
        (Some(a), Some(now)) => {
            let changed = changes(&a.line, &now);
            if !changed.is_empty() {
                ApprovalState::Stale {
                    decision: a.decision,
                    changed,
                }
            } else if a.decision == BomDecision::Approved {
                ApprovalState::Approved
            } else {
                ApprovalState::Rejected
            }
        }
    }
}

/// Every BOM line with its state, then every orphaned decision, in key order.
pub fn report(p: &Project) -> Vec<LineApproval> {
    let keys = line_keys(p);
    let mut out: Vec<LineApproval> = keys
        .iter()
        .map(|(c, v)| LineApproval {
            component_id: c.clone(),
            value: v.clone(),
            line: snapshot(p, c, v),
            state: state(p, c, v),
            record: recorded(p, c, v).cloned(),
        })
        .collect();
    for a in &p.bom_approvals {
        if !keys
            .iter()
            .any(|(c, v)| *c == a.component_id && *v == a.value)
        {
            out.push(LineApproval {
                component_id: a.component_id.clone(),
                value: a.value.clone(),
                line: None,
                state: ApprovalState::Orphaned,
                record: Some(a.clone()),
            });
        }
    }
    out
}

/// Insert or replace the decision for its line, keeping the list sorted.
pub fn record(list: &mut Vec<BomApproval>, a: BomApproval) {
    let key = |x: &BomApproval| (x.component_id.clone(), x.value.clone());
    match list.binary_search_by_key(&key(&a), key) {
        Ok(i) => list[i] = a,
        Err(i) => list.insert(i, a),
    }
}

/// Remove the decision for one line; `false` when none is recorded.
pub fn revoke(list: &mut Vec<BomApproval>, component_id: &str, value: &str) -> bool {
    let before = list.len();
    list.retain(|a| !(a.component_id == component_id && a.value == value));
    list.len() != before
}

/// Integrity rules of the record: sorted with one decision per line, a named approver, at least
/// one designator, and an approval only of a line with a manufacturer and an MPN.
pub fn problems(list: &[BomApproval]) -> Vec<String> {
    let mut e = Vec::new();
    for w in list.windows(2) {
        if (&w[0].component_id, &w[0].value) >= (&w[1].component_id, &w[1].value) {
            e.push(format!(
                "BOM approvals must be sorted with one decision per line ({} {:?})",
                w[1].component_id, w[1].value
            ));
        }
    }
    for a in list {
        let line = format!("BOM approval {} {:?}", a.component_id, a.value);
        if a.component_id.trim().is_empty() {
            e.push(format!("{line}: no component definition"));
        }
        if a.approver.trim().is_empty() {
            e.push(format!("{line}: no approver"));
        }
        if a.line.designators.is_empty() {
            e.push(format!("{line}: no designators"));
        }
        if a.decision == BomDecision::Approved
            && (a.line.mpn.is_none() || a.line.manufacturer.is_none())
        {
            e.push(format!(
                "{line}: an approval needs the manufacturer and MPN it approves"
            ));
        }
    }
    e
}

/// True only when the schematic has BOM lines and every current line is approved now. An orphaned
/// decision (for a line no longer in the schematic) neither counts nor blocks.
pub fn all_approved(lines: &[LineApproval]) -> bool {
    let mut current = lines.iter().filter(|l| l.line.is_some()).peekable();
    current.peek().is_some() && current.all(|l| l.state.is_approved())
}

/// Decisions recorded for lines no longer in the schematic.
pub fn orphaned(lines: &[LineApproval]) -> usize {
    lines.iter().filter(|l| l.line.is_none()).count()
}

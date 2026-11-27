//! Pinout verification against the datasheet (PP-006, PP-007; M5.5).
//!
//! Compares one component definition with the pin table of its datasheet, pad by pad: the
//! datasheet's package pin number is the footprint pad number, and the symbol pins mapped onto
//! that pad (through `pin_map`) must carry the datasheet's pin name.
//!
//! * PP-006 (pin names and functions): every datasheet pin has a pad, every pad a datasheet pin,
//!   and the symbol pins on each pad carry the datasheet name (case and punctuation ignored;
//!   `A/B` alternate names match either). An NC pin may have no symbol pin.
//! * PP-007 (package): the footprint has as many numbered pads as the table lists pins, and its
//!   name names the stated package. A name that does not is `REQUIRES_HUMAN_APPROVAL` (a name is
//!   not proof either way); no stated package is `UNKNOWN`.
//!
//! An empty pin table is `UNKNOWN`, never `PASS`. The pin table usually comes from extracted
//! text (`eak_library::datasheet::extract_pinout`); its page and line are kept per pin.

use crate::footprint::mechanical;
use crate::pin_pad::exposed_pads;
use crate::state::{CheckState, RuleResult};
use eak_core::ComponentDef;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const RULES: [&str; 2] = ["PP-006", "PP-007"];

/// One row of a datasheet pin table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatasheetPin {
    /// Package pin number as the datasheet writes it (`EP`/`PAD` for an exposed pad).
    pub number: String,
    pub name: String,
    /// Type / I/O column, when the table has one.
    #[serde(default)]
    pub function: Option<String>,
    #[serde(default)]
    pub page: Option<u32>,
    #[serde(default)]
    pub line: Option<u32>,
}

/// A datasheet pin table for one package.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatasheetPinout {
    /// SHA-256 of the document text the table was read from.
    pub document_sha256: String,
    #[serde(default)]
    pub package: Option<String>,
    pub pins: Vec<DatasheetPin>,
}

/// The check of one pad.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PadCheck {
    pub pad: String,
    pub datasheet_name: Option<String>,
    /// `number:name` of the symbol pins mapped onto the pad.
    pub symbol_pins: Vec<String>,
    pub state: CheckState,
    #[serde(default)]
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PinoutReport {
    pub check: String,
    pub definition_id: String,
    pub footprint: String,
    pub document_sha256: String,
    pub package: Option<String>,
    pub pads: Vec<PadCheck>,
    pub rule_results: Vec<RuleResult>,
    pub overall: CheckState,
    pub not_implemented: Vec<String>,
    pub limitations: Vec<String>,
}

fn result(rule: &str, state: CheckState, reason: impl Into<String>) -> RuleResult {
    RuleResult {
        rule_id: rule.into(),
        state,
        reason: reason.into(),
        severity_override: None,
        default_state: None,
    }
}

/// Upper-case letters and digits only.
fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_uppercase)
        .collect()
}

/// The names a pin answers to: the whole name and each `/`-separated alternate.
fn names(s: &str) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = s.split('/').map(norm).filter(|n| !n.is_empty()).collect();
    let whole = norm(s);
    if !whole.is_empty() {
        out.insert(whole);
    }
    out
}

fn is_nc(name: &str) -> bool {
    matches!(
        norm(name).as_str(),
        "NC" | "DNC" | "NOCONNECT" | "NOTCONNECTED"
    )
}

fn is_exposed_alias(number: &str) -> bool {
    matches!(
        norm(number).as_str(),
        "EP" | "PAD" | "EPAD" | "TAB" | "THERMALPAD" | "EXPOSEDPAD" | "POWERPAD"
    )
}

fn pin_list(v: Option<&Vec<(&str, &str)>>) -> Vec<String> {
    v.map(|v| v.iter().map(|(n, m)| format!("{n}:{m}")).collect())
        .unwrap_or_default()
}

/// Run PP-006 and PP-007 for `def` against `pinout`.
pub fn verify(def: &ComponentDef, pinout: &DatasheetPinout) -> PinoutReport {
    let mut report = PinoutReport {
        check: "pinout".into(),
        definition_id: def.id.clone(),
        footprint: def.footprint.name.clone(),
        document_sha256: pinout.document_sha256.clone(),
        package: pinout.package.clone(),
        pads: Vec::new(),
        rule_results: Vec::new(),
        overall: CheckState::Unknown,
        not_implemented: vec![
            "pin electrical type against the datasheet type/I-O column".into(),
            "pad geometry against the datasheet land pattern (see FP-001..FP-010)".into(),
        ],
        limitations: vec![
            "the datasheet pin number is taken as the footprint pad number".into(),
            "names are compared without case and punctuation; aliases (GND vs VSS) are not known and count as different".into(),
            "a pin table read from extracted text can miss rows; its skipped rows are listed by the extraction".into(),
        ],
    };
    if pinout.pins.is_empty() {
        let why = "the datasheet pin table has no pins";
        report.rule_results = vec![
            result("PP-006", CheckState::Unknown, why),
            result("PP-007", CheckState::Unknown, why),
        ];
        return report;
    }

    let pads: BTreeSet<&str> = def
        .footprint
        .pads
        .iter()
        .map(|p| p.number.as_str())
        .filter(|n| !mechanical(n))
        .collect();
    let mut on_pad: BTreeMap<&str, Vec<(&str, &str)>> = BTreeMap::new();
    for pin in &def.symbol.pins {
        for pad in def.pin_map.get(&pin.number).into_iter().flatten() {
            on_pad
                .entry(pad.as_str())
                .or_default()
                .push((pin.number.as_str(), pin.name.as_str()));
        }
    }
    let exposed = exposed_pads(def);
    let mut problems: Vec<String> = Vec::new();
    let mut review: Vec<String> = Vec::new();
    // Datasheet pad number -> names listed for it.
    let mut table: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for p in &pinout.pins {
        let number = p.number.trim();
        let pad = if is_exposed_alias(number) && !pads.contains(number) {
            match exposed.as_slice() {
                [one] => one.clone(),
                _ => {
                    review.push(format!(
                        "the datasheet lists an exposed pad ({number}) and the footprint has {} exposed pads",
                        exposed.len()
                    ));
                    continue;
                }
            }
        } else {
            number.to_string()
        };
        table
            .entry(pad)
            .or_default()
            .push(p.name.trim().to_string());
    }

    for (pad, listed) in &table {
        let distinct: BTreeSet<String> = listed.iter().map(|n| norm(n.as_str())).collect();
        let name = listed.join(" / ");
        let syms = pin_list(on_pad.get(pad.as_str()));
        let (state, reason) = if distinct.len() > 1 {
            let r = format!("the datasheet lists pad {pad} with different names ({name})");
            review.push(r.clone());
            (CheckState::RequiresHumanApproval, r)
        } else if !pads.contains(pad.as_str()) {
            let r = format!("datasheet pin {pad} ({name}) has no footprint pad {pad}");
            problems.push(r.clone());
            (CheckState::Fail, r)
        } else if syms.is_empty() {
            if listed.iter().all(|n| is_nc(n)) {
                (CheckState::Pass, "NC pin with no symbol pin".to_string())
            } else {
                let r = format!("pad {pad} ({name}) has no symbol pin mapped onto it");
                problems.push(r.clone());
                (CheckState::Fail, r)
            }
        } else {
            let want = names(&listed[0]);
            let all_match = on_pad[pad.as_str()].iter().all(|(_, m)| {
                let have = names(m);
                !have.is_disjoint(&want)
                    || (have.is_empty() && want.is_empty())
                    || (is_nc(m) && is_nc(&listed[0]))
            });
            if all_match {
                (CheckState::Pass, String::new())
            } else {
                let r = format!(
                    "pad {pad}: symbol pin {} but the datasheet names it {name}",
                    syms.join(", ")
                );
                problems.push(r.clone());
                (CheckState::Fail, r)
            }
        };
        report.pads.push(PadCheck {
            pad: pad.clone(),
            datasheet_name: Some(name),
            symbol_pins: syms,
            state,
            reason,
        });
    }
    for pad in pads.iter().copied().filter(|p| !table.contains_key(*p)) {
        let r = format!("footprint pad {pad} is not in the datasheet pin table");
        problems.push(r.clone());
        report.pads.push(PadCheck {
            pad: pad.to_string(),
            datasheet_name: None,
            symbol_pins: pin_list(on_pad.get(pad)),
            state: CheckState::Fail,
            reason: r,
        });
    }
    let pp006 = if !problems.is_empty() {
        result("PP-006", CheckState::Fail, problems.join("; "))
    } else if !review.is_empty() {
        result(
            "PP-006",
            CheckState::RequiresHumanApproval,
            review.join("; "),
        )
    } else {
        result("PP-006", CheckState::Pass, "")
    };

    let count_problem = (table.len() != pads.len()).then(|| {
        format!(
            "the footprint has {} numbered pads and the datasheet table lists {} pins",
            pads.len(),
            table.len()
        )
    });
    let pp007 = match (count_problem, pinout.package.as_deref().map(str::trim)) {
        (Some(p), _) => result("PP-007", CheckState::Fail, p),
        (None, None) | (None, Some("")) => result(
            "PP-007",
            CheckState::Unknown,
            "pad count matches; no package was stated for the pin table, so the package is not checked",
        ),
        (None, Some(pkg)) => {
            if norm(&def.footprint.name).contains(&norm(pkg)) {
                result("PP-007", CheckState::Pass, "")
            } else {
                result(
                    "PP-007",
                    CheckState::RequiresHumanApproval,
                    format!(
                        "pad count matches, but footprint {:?} does not name package {pkg:?}; confirm the land pattern is for this package",
                        def.footprint.name
                    ),
                )
            }
        }
    };
    report.rule_results = vec![pp006, pp007];
    report.overall = report
        .rule_results
        .iter()
        .fold(CheckState::NotApplicable, |acc, r| acc.worst(r.state));
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A built-in part with at least three pins.
    fn part() -> ComponentDef {
        eak_core::builtin::components()
            .into_iter()
            .find(|c| c.symbol.pins.len() >= 3 && !c.pin_map.is_empty())
            .expect("a built-in part with three pins")
    }

    /// A pin table built from the definition itself (so it matches by construction).
    fn table_of(def: &ComponentDef) -> DatasheetPinout {
        let mut pins = Vec::new();
        for pin in &def.symbol.pins {
            for pad in def.pin_map.get(&pin.number).into_iter().flatten() {
                pins.push(DatasheetPin {
                    number: pad.clone(),
                    name: pin.name.to_lowercase(),
                    function: None,
                    page: Some(3),
                    line: None,
                });
            }
        }
        for pad in &def.footprint.pads {
            if !mechanical(&pad.number) && !pins.iter().any(|p| p.number == pad.number) {
                pins.push(DatasheetPin {
                    number: pad.number.clone(),
                    name: "NC".into(),
                    function: None,
                    page: Some(3),
                    line: None,
                });
            }
        }
        DatasheetPinout {
            document_sha256: "fixture".into(),
            package: None,
            pins,
        }
    }

    #[test]
    fn a_matching_table_passes_names_and_counts() {
        let def = part();
        let mut t = table_of(&def);
        let r = verify(&def, &t);
        assert_eq!(r.rule_results[0].state, CheckState::Pass, "{r:?}");
        assert_eq!(r.rule_results[1].state, CheckState::Unknown, "no package");
        t.package = Some(def.footprint.name.clone());
        let r = verify(&def, &t);
        assert_eq!(r.rule_results[1].state, CheckState::Pass, "{r:?}");
        assert_eq!(r.overall, CheckState::Pass);
        t.package = Some("QFN-99".into());
        assert_eq!(
            verify(&def, &t).rule_results[1].state,
            CheckState::RequiresHumanApproval
        );
    }

    #[test]
    fn a_wrong_name_a_missing_pin_or_an_extra_pin_fails() {
        let def = part();
        let mut t = table_of(&def);
        let first = t.pins[0].number.clone();
        for p in t.pins.iter_mut().filter(|p| p.number == first) {
            p.name = "SOMETHING_ELSE".into();
        }
        let r = verify(&def, &t);
        assert_eq!(r.rule_results[0].state, CheckState::Fail);
        assert!(r.rule_results[0].reason.contains(&format!("pad {first}")));
        let bad = r.pads.iter().find(|p| p.pad == first).unwrap();
        assert_eq!(bad.state, CheckState::Fail);

        let mut t = table_of(&def);
        t.pins.retain(|p| p.number != first);
        let r = verify(&def, &t);
        assert_eq!(r.rule_results[0].state, CheckState::Fail);
        assert!(r.rule_results[0].reason.contains("not in the datasheet"));
        assert_eq!(
            r.rule_results[1].state,
            CheckState::Fail,
            "pad count differs"
        );

        let mut t = table_of(&def);
        t.pins.push(DatasheetPin {
            number: "999".into(),
            name: "EXTRA".into(),
            function: None,
            page: None,
            line: None,
        });
        let r = verify(&def, &t);
        assert!(r.rule_results[0].reason.contains("no footprint pad 999"));
    }

    #[test]
    fn an_empty_table_is_unknown_never_pass() {
        let def = part();
        let t = DatasheetPinout {
            document_sha256: "x".into(),
            package: Some("SOT-23".into()),
            pins: vec![],
        };
        let r = verify(&def, &t);
        assert!(r
            .rule_results
            .iter()
            .all(|x| x.state == CheckState::Unknown));
        assert_ne!(r.overall, CheckState::Pass);
    }

    #[test]
    fn names_ignore_case_punctuation_and_match_alternates() {
        assert!(!names("PA0/ADC0").is_disjoint(&names("adc0")));
        assert!(!names("~RESET").is_disjoint(&names("RESET")));
        assert!(names("GND").is_disjoint(&names("VSS")));
        assert!(is_nc("N.C."));
        assert!(is_exposed_alias("Thermal Pad"));
    }
}

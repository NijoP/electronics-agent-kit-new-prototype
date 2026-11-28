//! Predictions compared with bench measurements (M9.8 software, ADR-0076).
//!
//! EAK predicts the DC drop along a net's copper (the DRC-028 copper-network model). A person
//! who measured a board supplies their measurements; each one is compared with the prediction
//! for this exact revision at the measured current. Nothing here stores a measurement or
//! fabricates one: with none supplied the report is `BLOCKED` (no board measured), and a
//! measurement of a board built from another revision is refused, never compared.

use crate::report::project_hash;
use eak_core::Project;
use eak_engineering::pathres;
use serde::{Deserialize, Serialize};

/// One DC drop a person measured on a board. Every field is theirs; none has a default.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DropMeasurement {
    pub board_serial: String,
    /// Revision and EAK-IR hash of the design the board was built from.
    pub revision: u64,
    pub input_sha256: String,
    pub net: String,
    /// Sink pad measured to, as `REFDES.PAD` (the label DRC-028 uses); the source is the net's
    /// power-output pads.
    pub to: String,
    pub current_a: f64,
    pub measured_v: f64,
    /// The measurement's own ± uncertainty (instrument and method), as recorded.
    pub uncertainty_v: f64,
    pub instrument: String,
    pub operator: String,
    pub measured_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Agreement {
    /// |measured - predicted| within the measurement's uncertainty.
    Agrees,
    /// Outside it: a discrepancy to record and explain, not a verdict on the design.
    Disagrees,
    /// No prediction for this measurement; `reason` names the missing input.
    Unknown,
    /// Not compared: the measurement is for another revision or is not a valid record.
    Refused,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Comparison {
    pub board_serial: String,
    pub net: String,
    pub to: String,
    pub measured_v: f64,
    pub uncertainty_v: f64,
    pub predicted_v: Option<f64>,
    pub difference_v: Option<f64>,
    pub agreement: Agreement,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BenchReport {
    pub project_id: String,
    pub revision: u64,
    pub input_sha256: String,
    /// `BLOCKED` when no measurement of a board of this revision was supplied, else `MEASURED`.
    pub status: String,
    pub comparisons: Vec<Comparison>,
    /// Nets with a declared current and a predicted path that no compared measurement covers.
    pub unmeasured: Vec<String>,
    pub source: String,
    pub limitations: Vec<String>,
}

/// Why a measurement cannot be compared at all, if it cannot.
fn refusal(m: &DropMeasurement, p: &Project, hash: &str) -> Option<String> {
    if m.revision != p.revision || m.input_sha256 != hash {
        return Some(format!(
            "board {} was built from revision {} ({}), not this revision {} ({hash}): measure a board of this revision",
            m.board_serial, m.revision, m.input_sha256, p.revision
        ));
    }
    if m.board_serial.trim().is_empty() || m.operator.trim().is_empty() {
        return Some("board_serial and operator are required".into());
    }
    if !(m.current_a.is_finite() && m.current_a > 0.0) {
        return Some(format!(
            "current_a {} is not a positive current",
            m.current_a
        ));
    }
    if !(m.measured_v.is_finite() && m.uncertainty_v.is_finite() && m.uncertainty_v >= 0.0) {
        return Some("measured_v and a non-negative uncertainty_v are required".into());
    }
    None
}

/// Compare one valid measurement of this revision with the predicted drop.
fn against_prediction(p: &Project, m: &DropMeasurement, c: &mut Comparison) {
    c.agreement = Agreement::Unknown;
    let path = match pathres::net_path(p, &m.net) {
        Ok(path) => path,
        Err((_, why)) => {
            c.reason = why;
            return;
        }
    };
    if path.source.is_none() {
        c.reason = format!(
            "{} has no single power-output part: the model does not know the measured source",
            m.net
        );
        return;
    }
    let Some(pp) = path.paths.iter().find(|pp| pp.to == m.to) else {
        let sinks: Vec<&str> = path.paths.iter().map(|pp| pp.to.as_str()).collect();
        c.reason = format!(
            "no predicted path to {}; predicted sinks: {}",
            m.to,
            sinks.join(", ")
        );
        return;
    };
    let predicted = m.current_a * pp.resistance_ohm;
    let diff = m.measured_v - predicted;
    c.predicted_v = Some(predicted);
    c.difference_v = Some(diff);
    c.agreement = if diff.abs() <= m.uncertainty_v {
        Agreement::Agrees
    } else {
        Agreement::Disagrees
    };
    c.reason = format!(
        "{} A x {:.6} ohm from {} to {}",
        m.current_a, pp.resistance_ohm, pp.from, pp.to
    );
}

/// Compare `measurements` with EAK's predicted DC drop for the current revision of `p`.
pub fn compare(p: &Project, measurements: &[DropMeasurement]) -> BenchReport {
    let hash = project_hash(p);
    let comparisons: Vec<Comparison> = measurements
        .iter()
        .map(|m| {
            let mut c = Comparison {
                board_serial: m.board_serial.clone(),
                net: m.net.clone(),
                to: m.to.clone(),
                measured_v: m.measured_v,
                uncertainty_v: m.uncertainty_v,
                predicted_v: None,
                difference_v: None,
                agreement: Agreement::Refused,
                reason: String::new(),
            };
            match refusal(m, p, &hash) {
                Some(why) => c.reason = why,
                None => against_prediction(p, m, &mut c),
            }
            c
        })
        .collect();
    let compared = |n: &str| {
        comparisons
            .iter()
            .any(|c| c.net == n && c.agreement != Agreement::Refused)
    };
    let unmeasured = p
        .constraints
        .net_currents_a
        .keys()
        .filter(|n| !compared(n))
        .filter(|n| pathres::net_path(p, n).is_ok_and(|np| !np.paths.is_empty()))
        .cloned()
        .collect();
    let measured = comparisons
        .iter()
        .any(|c| c.agreement != Agreement::Refused);
    BenchReport {
        project_id: p.id.clone(),
        revision: p.revision,
        input_sha256: hash,
        status: if measured { "MEASURED" } else { "BLOCKED" }.into(),
        comparisons,
        unmeasured,
        source: pathres::SOURCE_PATH.into(),
        limitations: [
            "EAK stores no measurement and has measured no board (M9.6/M9.7 BLOCKED); only supplied measurements are compared",
            "measurements are the supplier's record, not verified by EAK",
            "only the DC drop is predicted; temperature, ripple, RF and timing are not compared",
        ]
        .into_iter()
        .chain(pathres::LIMITATIONS.iter().copied())
        .map(String::from)
        .collect(),
    }
}

//! Predictions compared with bench measurements (M9.8 software, ADR-0076, ADR-0077).
//!
//! EAK predicts the DC drop along a net's copper (the DRC-028 copper-network model). The
//! measurements are a person's: those recorded in the project (`RecordBenchMeasurement`) plus any
//! supplied to the call. Each is compared with the prediction at the measured current. Nothing
//! here measures, stores or fabricates a value: with no measurement of a board of this design the
//! report is `BLOCKED`, and a board built from a design that has changed since is refused.

use crate::report::project_hash;
pub use eak_core::DropMeasurement;
use eak_core::{Lesson, Project};
use eak_engineering::pathres;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Agreement {
    /// |measured - predicted| within the measurement's uncertainty.
    Agrees,
    /// Outside it: a discrepancy to record and explain, not a verdict on the design.
    Disagrees,
    /// No prediction for this measurement; `reason` names the missing input.
    Unknown,
    /// Not compared: the board is not of this design, or the record is not well formed.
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
    /// True for a measurement recorded in the project, false for one supplied to the call.
    pub recorded: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BenchReport {
    pub project_id: String,
    pub revision: u64,
    pub input_sha256: String,
    /// `BLOCKED` when no measurement of a board of this design exists, else `MEASURED`.
    pub status: String,
    pub comparisons: Vec<Comparison>,
    /// Nets with a declared current and a predicted path that no compared measurement covers.
    pub unmeasured: Vec<String>,
    /// Rework, failure and observation lessons recorded in the project.
    pub lessons: Vec<Lesson>,
    pub source: String,
    pub limitations: Vec<String>,
}

/// Whether the board of `m` was built from the design `p` still is: `p` with its revision set
/// back to the board's and its bench log as it stood then hashes to the board's EAK-IR hash.
/// Recording measurements and lessons since does not change the design; any other edit does.
fn same_design(p: &Project, m: &DropMeasurement) -> bool {
    if m.revision > p.revision {
        return false;
    }
    let mut then = p.clone();
    then.revision = m.revision;
    then.bench = p.bench.at(m.revision);
    project_hash(&then) == m.input_sha256
}

/// Compare one well-formed measurement of this design with the predicted drop.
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

fn compare_one(p: &Project, m: &DropMeasurement, recorded: bool) -> Comparison {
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
        recorded,
    };
    if let Some(why) = m.problem() {
        c.reason = why;
    } else if !same_design(p, m) {
        c.reason = format!(
            "board {} was built from revision {} ({}); the design has changed since, so it is not compared with revision {}: measure a board of this revision",
            m.board_serial, m.revision, m.input_sha256, p.revision
        );
    } else {
        against_prediction(p, m, &mut c);
    }
    c
}

/// Compare the measurements recorded in `p`, then `supplied`, with EAK's predicted DC drop for
/// the current design.
pub fn compare(p: &Project, supplied: &[DropMeasurement]) -> BenchReport {
    let comparisons: Vec<Comparison> = p
        .bench
        .measurements
        .iter()
        .map(|r| compare_one(p, &r.measurement, true))
        .chain(supplied.iter().map(|m| compare_one(p, m, false)))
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
        input_sha256: project_hash(p),
        status: if measured { "MEASURED" } else { "BLOCKED" }.into(),
        comparisons,
        unmeasured,
        lessons: p.bench.lessons.clone(),
        source: pathres::SOURCE_PATH.into(),
        limitations: [
            "EAK measures nothing: only a person's recorded or supplied measurements are compared (no board fabricated: M9.6/M9.7 BLOCKED)",
            "measurements are the person's record, not verified by EAK",
            "only the DC drop is predicted; temperature, ripple, RF and timing are not compared",
        ]
        .into_iter()
        .chain(pathres::LIMITATIONS.iter().copied())
        .map(String::from)
        .collect(),
    }
}

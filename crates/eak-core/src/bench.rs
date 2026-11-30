//! Bench measurements and rework / failure lessons a person recorded against a board (schema v12,
//! ADR-0077). Records only: EAK never measures, seeds or derives an entry, and only a person's
//! command adds one (agents are refused). Empty by default and omitted from the file when empty.

use crate::ir::Id;
use serde::{Deserialize, Serialize};

/// One DC drop a person measured on a board. Every field is theirs; none has a default.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DropMeasurement {
    pub board_serial: String,
    /// Revision and EAK-IR hash of the design the board was built from (the package manifest's
    /// `revision` and `input_sha256`).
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

impl DropMeasurement {
    /// Why the record is not well formed, if it is not. Says nothing about whether it is true.
    pub fn problem(&self) -> Option<String> {
        if self.board_serial.trim().is_empty() || self.operator.trim().is_empty() {
            return Some("board_serial and operator are required".into());
        }
        if !(self.current_a.is_finite() && self.current_a > 0.0) {
            return Some(format!(
                "current_a {} is not a positive current",
                self.current_a
            ));
        }
        if !(self.measured_v.is_finite() && self.uncertainty_v.is_finite())
            || self.uncertainty_v < 0.0
        {
            return Some("measured_v and a non-negative uncertainty_v are required".into());
        }
        None
    }
}

/// A measurement as kept in the project, with the revision and time EAK recorded it at.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecordedMeasurement {
    pub measurement: DropMeasurement,
    pub recorded_revision: u64,
    pub recorded_at_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LessonKind {
    Rework,
    Failure,
    Observation,
}

/// What a person learned from a board: a rework, a failure or an observation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lesson {
    pub id: Id,
    pub kind: LessonKind,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board_serial: Option<String>,
    /// Check findings the lesson concerns (`Finding::id`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub finding_ids: Vec<String>,
    pub author: String,
    pub recorded_revision: u64,
    pub recorded_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct BenchLog {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub measurements: Vec<RecordedMeasurement>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lessons: Vec<Lesson>,
}

impl BenchLog {
    pub fn is_empty(&self) -> bool {
        self.measurements.is_empty() && self.lessons.is_empty()
    }

    /// The log as it stood at `revision`: only the entries recorded up to it.
    pub fn at(&self, revision: u64) -> BenchLog {
        BenchLog {
            measurements: self
                .measurements
                .iter()
                .filter(|m| m.recorded_revision <= revision)
                .cloned()
                .collect(),
            lessons: self
                .lessons
                .iter()
                .filter(|l| l.recorded_revision <= revision)
                .cloned()
                .collect(),
        }
    }
}

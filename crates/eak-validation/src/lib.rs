//! # eak-validation — the Verification Engine
//!
//! Independent of the agent: AI output is checked here, never self-certified.
//! Every report is bound to a project revision and input hash and lists the checks
//! that are not implemented (unknown is never reported as pass).

pub mod dfm;
pub mod drc;
pub mod erc;
pub mod footprint;
pub mod gates;
pub mod holes;
pub mod mech;
mod pairs;
pub mod pin_pad;
mod placement;
mod planes;
pub mod report;
mod rf;
pub mod sourcing;
pub mod state;
mod stitching;
pub mod stress;
mod z0;

pub use gates::{GateReport, GateState};
pub use report::{Bound, Finding, Limit, Outcome, Quantity, Report, Severity};
pub use state::{CheckState, Currency, RiskRecord, RuleResult};

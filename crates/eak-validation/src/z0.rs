//! M7.9: DRC-034, single-ended impedance of tracks on nets whose net class declares a target
//! (`target_z0_ohm`) against the class's declared tolerance (`z0_tolerance_pct`, schema v12,
//! ADR-0061). The estimate is `eak_engineering::impedance::z0` (IPC-2141A closed form) on the
//! track's own layer of the stack-up. An undeclared tolerance, or a layer the model cannot
//! estimate, leaves DRC-034 UNKNOWN naming the missing input, never PASS.

use crate::planes::Gaps;
use crate::report::{finding, rule, Bound, Finding, RuleInfo, Severity::*};
use eak_core::Project;
use eak_engineering::impedance::{self, Estimate};
use std::collections::BTreeSet;

pub(crate) fn rules() -> Vec<RuleInfo> {
    vec![rule(
        "DRC-034",
        "Single-ended impedance",
        "each track on a net whose class declares target_z0_ohm estimates (IPC-2141A, track layer of the stack-up) within the class's z0_tolerance_pct; UNKNOWN while the tolerance is undeclared or the layer is outside the model",
        "IPC-2141A closed-form estimates (eak_engineering::impedance; verified_against_standard = false)",
    )]
}

pub(crate) fn check(p: &Project, f: &mut Vec<Finding>) -> Gaps {
    let mut gaps = Gaps::default();
    let c = &p.constraints;
    let st = &p.pcb.board.stackup;
    let (mut checked, mut why) = (0, BTreeSet::new());
    for t in p.pcb.tracks.values() {
        let class = c.class_for(&t.net);
        let Some(target) = class.target_z0_ohm else {
            continue;
        };
        checked += 1;
        let Some(tol) = class.z0_tolerance_pct else {
            why.insert(format!(
                "net class {}: no z0_tolerance_pct declared",
                class.name
            ));
            continue;
        };
        let est = impedance::geometry(st, t.layer).map(|g| impedance::z0(g, t.width));
        let ohm = match est {
            Err(missing) | Ok(Estimate::Unknown { missing }) => {
                why.insert(format!(
                    "track {} on {}: needs {missing}",
                    t.id,
                    t.layer.name()
                ));
                continue;
            }
            Ok(Estimate::Known { ohm, .. }) => ohm,
        };
        let band = target * tol / 100.0;
        if (ohm - target).abs() > band {
            let (bound, limit) = match ohm > target {
                true => (Bound::Max, target + band),
                false => (Bound::Min, target - band),
            };
            let msg = format!(
                "track {} ({}) is about {ohm:.1} Ω on {}, target {target:.1} Ω ± {tol} % (class {})",
                t.id,
                t.net,
                t.layer.name(),
                class.name
            );
            f.push(
                finding("DRC-034", Error, msg, vec![t.id.clone()], Some(t.a))
                    .key(&t.id)
                    .measured(ohm, "Ω")
                    .required(bound, limit, "Ω")
                    .fix(format!(
                        "Change the width of {} (or its layer) so it estimates {target:.1} Ω.",
                        t.id
                    )),
            );
        }
    }
    if checked == 0 {
        gaps.not_applicable.push((
            "DRC-034",
            "no track on a net whose class declares a target impedance".into(),
        ));
    }
    if !why.is_empty() {
        let list: Vec<String> = why.into_iter().collect();
        gaps.unknown.push(("DRC-034", list.join("; ")));
    }
    gaps
}

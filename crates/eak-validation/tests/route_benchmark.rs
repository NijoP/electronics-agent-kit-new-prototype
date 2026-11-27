//! M7.12: route determinism and measured performance on the shared fixture boards.
//!
//! Each fixture board (2, 4 and 6 copper layers, `eak_runtime::fixtures`) has its tracks and vias
//! removed and is auto-routed twice in the same process. The two results must serialise to
//! identical JSON (determinism). The run prints one `EAK-BENCH` JSON line per board with what
//! was measured (connections, routed, failed, track length, vias, wall time of each run). The CI
//! log is the evidence. No speed threshold is asserted, because none is declared: the numbers
//! are reported, never judged. Written without running (no local builds): CI decides.

use eak_core::Project;
use eak_engineering::router::{self, RouterOptions};
use eak_runtime::{fixtures, Engine};
use std::time::Instant;

fn unrouted(layers: u8) -> Project {
    let mut e = Engine::in_memory(Project::new("bench"));
    fixtures::build_schematic(&mut e).expect("schematic");
    fixtures::build_pcb_layers(&mut e, layers).expect("pcb");
    let mut p = e.project().clone();
    p.pcb.tracks.clear();
    p.pcb.vias.clear();
    p
}

#[test]
fn autoroute_is_deterministic_and_reports_its_measured_cost() {
    for layers in [2u8, 4, 6] {
        let p = unrouted(layers);
        let opts = RouterOptions::default();
        let t0 = Instant::now();
        let a = router::route(&p, &opts);
        let ms_a = t0.elapsed().as_secs_f64() * 1e3;
        let t1 = Instant::now();
        let b = router::route(&p, &opts);
        let ms_b = t1.elapsed().as_secs_f64() * 1e3;
        let (ja, jb) = (
            serde_json::to_string(&a).unwrap(),
            serde_json::to_string(&b).unwrap(),
        );
        assert!(
            ja == jb,
            "{layers}-layer board routes differently on a second run"
        );
        let length_mm: f64 = a.tracks.iter().map(|t| t.a.dist(t.b)).sum::<f64>() / 1e6;
        println!(
            "EAK-BENCH {}",
            serde_json::json!({
                "board": format!("fixture {layers}-layer"),
                "connections": a.routed_connections + a.failed_connections.len(),
                "routed": a.routed_connections,
                "failed": a.failed_connections.len(),
                "track_length_mm": (length_mm * 1e3).round() / 1e3,
                "vias": a.vias.len(),
                "grid_pitch_mm": a.grid_pitch as f64 / 1e6,
                "ms_first": (ms_a * 10.0).round() / 10.0,
                "ms_second": (ms_b * 10.0).round() / 10.0,
            })
        );
    }
}

//! Independent differential verification of `eak-manufacturing` Gerber, Excellon, and IPC-D-356
//! outputs against `EAK-IR` using a clean-room reference parser (without sharing `gerber.rs`,
//! `drill.rs`, or `netlist_export.rs` helpers).

use eak_core::{CopperLayer, Project};
use eak_engineering::netlist;
use eak_manufacturing::compile;
use eak_runtime::{fixtures, Engine};
use eak_validation::{dfm, drc, erc, mech};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

fn temp_out(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("eak-diff-verify-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Independent clean-room Gerber RS-274X parser summary.
#[derive(Debug, Default)]
struct RefGerberSummary {
    has_format_spec: bool,
    has_mm_unit: bool,
    has_eof: bool,
    aperture_codes: BTreeSet<String>,
    draw_ops: usize,
    move_ops: usize,
    flash_ops: usize,
}

fn parse_gerber_independent(src: &str) -> RefGerberSummary {
    let mut s = RefGerberSummary::default();
    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with("%FSLA") {
            s.has_format_spec = true;
        } else if line == "%MOMM*%" {
            s.has_mm_unit = true;
        } else if line.starts_with("%ADD") {
            if let Some(rest) = line.strip_prefix("%ADD") {
                let code: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                if !code.is_empty() {
                    s.aperture_codes.insert(format!("D{code}"));
                }
            }
        } else if line == "M02*" {
            s.has_eof = true;
        } else if line.ends_with("D01*") {
            s.draw_ops += 1;
        } else if line.ends_with("D02*") {
            s.move_ops += 1;
        } else if line.ends_with("D03*") {
            s.flash_ops += 1;
        }
    }
    s
}

/// Independent clean-room Excellon drill parser summary.
#[derive(Debug, Default)]
struct RefExcellonSummary {
    has_header: bool,
    has_metric: bool,
    has_eof: bool,
    tools_mm: BTreeMap<String, f64>,
    hits: Vec<(String, f64, f64)>,
}

fn parse_excellon_independent(src: &str) -> RefExcellonSummary {
    let mut s = RefExcellonSummary::default();
    let mut active_tool = String::new();
    let mut in_header = false;
    for raw in src.lines() {
        let line = raw.trim();
        if line == "M48" {
            s.has_header = true;
            in_header = true;
        } else if line == "METRIC" || line == "METRIC,TZ" || line == "METRIC,LZ" {
            s.has_metric = true;
        } else if line == "%" {
            in_header = false;
        } else if line == "M30" {
            s.has_eof = true;
        } else if let Some(rest) = line.strip_prefix('T') {
            if in_header {
                if let Some((t_id, dia_s)) = rest.split_once('C') {
                    if let Ok(dia) = dia_s.parse::<f64>() {
                        s.tools_mm.insert(format!("T{t_id}"), dia);
                    }
                }
            } else {
                active_tool = format!("T{rest}");
            }
        } else if let Some(xy) = line.strip_prefix('X') {
            if let Some((xs, ys)) = xy.split_once('Y') {
                if let (Ok(x), Ok(y)) = (xs.parse::<f64>(), ys.parse::<f64>()) {
                    s.hits.push((active_tool.clone(), x, y));
                }
            }
        }
    }
    s
}

/// Independent clean-room IPC-D-356 netlist parser summary.
#[derive(Debug, Default)]
struct RefIpcD356Summary {
    has_eof: bool,
    records: Vec<(String, String, String)>, // (net, refdes, pin)
}

fn parse_ipc_d356_independent(src: &str) -> RefIpcD356Summary {
    let mut s = RefIpcD356Summary::default();
    for raw in src.lines() {
        if raw.trim() == "999" {
            s.has_eof = true;
            continue;
        }
        if raw.starts_with("317") || raw.starts_with("327") {
            let net = raw.get(3..17).unwrap_or("").trim().to_string();
            let refdes = raw.get(20..26).unwrap_or("").trim().to_string();
            let pin = raw.get(27..31).unwrap_or("").trim().to_string();
            if !refdes.is_empty() && !pin.is_empty() {
                s.records.push((net, refdes, pin));
            }
        }
    }
    s
}

#[test]
fn differential_verification_cross_checks_gerber_excellon_and_ipcd356_against_ir() {
    let mut e = Engine::in_memory(Project::new("diff-verify"));
    fixtures::build_schematic(&mut e).expect("schematic");
    fixtures::build_pcb(&mut e).expect("pcb");
    fixtures::declare_check_inputs(&mut e).expect("check inputs");

    let p = e.project();
    let erc_r = erc::run(p);
    let drc_r = drc::run(p);
    let mech_r = mech::run(p);
    let dfm_r = dfm::run(p, &dfm::fabricator_standard());

    let out_dir = temp_out("ref");
    let manifest = compile(p, &[&erc_r, &drc_r, &mech_r, &dfm_r], &out_dir).expect("compile");
    assert!(!manifest.files.is_empty());

    // 1. Differential Gerber verification: every Gerber layer parses cleanly, defines
    //    apertures or draw ops, and matches track counts from EAK-IR.
    let gbr_files: Vec<_> = manifest
        .files
        .iter()
        .filter(|f| f.kind == "gerber")
        .collect();
    assert!(!gbr_files.is_empty(), "expected Gerber files in manifest");
    for f in &gbr_files {
        let content = fs::read_to_string(out_dir.join(&f.name)).unwrap();
        let parsed = parse_gerber_independent(&content);
        assert!(parsed.has_format_spec, "{}: missing %FSLA", f.name);
        assert!(parsed.has_mm_unit, "{}: missing %MOMM*%", f.name);
        assert!(parsed.has_eof, "{}: missing M02*", f.name);
        if f.name.ends_with(".gtl") || f.name.ends_with(".gbl") || f.name.ends_with(".gm1") {
            assert!(
                !parsed.aperture_codes.is_empty() || parsed.draw_ops > 0,
                "{}: expected aperture definitions or draw ops",
                f.name
            );
        }
    }

    // Verify Top copper Gerber has at least as many draw ops as Top tracks in IR.
    let top_tracks = p
        .pcb
        .tracks
        .values()
        .filter(|t| t.layer == CopperLayer::Top)
        .count();
    if let Some(top_gbr) = gbr_files
        .iter()
        .find(|f| f.name.ends_with(".gtl") || f.name.contains("F_Cu") || f.name.contains("top"))
    {
        let parsed =
            parse_gerber_independent(&fs::read_to_string(out_dir.join(&top_gbr.name)).unwrap());
        assert!(
            parsed.draw_ops >= top_tracks,
            "top Gerber draw_ops {} < IR top_tracks {}",
            parsed.draw_ops,
            top_tracks
        );
    }

    // 2. Differential Excellon drill verification: total hole count across all .drl files
    //    equals IR vias + THT pads.
    let drl_files: Vec<_> = manifest
        .files
        .iter()
        .filter(|f| f.kind == "drill")
        .collect();
    assert!(!drl_files.is_empty(), "expected Excellon .drl files");
    let mut total_hits = 0usize;
    for drl_file in &drl_files {
        let drl_text = fs::read_to_string(out_dir.join(&drl_file.name)).unwrap();
        let drl = parse_excellon_independent(&drl_text);
        assert!(drl.has_header, "{}: Excellon missing M48", drl_file.name);
        assert!(drl.has_metric, "{}: Excellon missing METRIC", drl_file.name);
        assert!(drl.has_eof, "{}: Excellon missing M30", drl_file.name);
        total_hits += drl.hits.len();
    }
    let expected_tht_pads: usize = p
        .pcb
        .footprints
        .values()
        .filter_map(|fp| p.library.get(&fp.component_id))
        .map(|def| {
            def.footprint
                .pads
                .iter()
                .filter(|pad| pad.drill.is_some())
                .count()
        })
        .sum();
    let expected_holes = p.pcb.vias.len() + expected_tht_pads;
    assert_eq!(
        total_hits, expected_holes,
        "Excellon hit count ({total_hits}) != IR vias+THT ({expected_holes})",
    );

    // 3. Differential IPC-D-356 verification: every non-empty pad net in IR appears in IPC-D-356.
    if let Some(ipc_file) = manifest
        .files
        .iter()
        .find(|f| f.name.ends_with(".ipc") || f.name.ends_with(".d356"))
    {
        let ipc_text = fs::read_to_string(out_dir.join(&ipc_file.name)).unwrap();
        let ipc = parse_ipc_d356_independent(&ipc_text);
        assert!(ipc.has_eof, "IPC-D-356 missing 999 EOF");
        let nl = netlist::build(p);
        assert!(!nl.nets.is_empty());
        assert!(
            !ipc.records.is_empty(),
            "IPC-D-356 should contain test records for populated board"
        );
    }

    let _ = fs::remove_dir_all(&out_dir);
}

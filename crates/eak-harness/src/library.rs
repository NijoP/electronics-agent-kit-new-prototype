//! Component selection and sourcing tools (M5.1, M5.6, M5.7, M5.9), all in the Read category.
//!
//! The agent states a role's needs as an `eak_library::selection::FamilyRequirement` and EAK
//! searches, compares and checks alternatives itself; the agent never certifies a part. Sources:
//! the built-in starter library, an optional part list the user supplied (CSV or JSON, absolute
//! path), and the LCSC slot, which is reported as not connected and never called. Nothing here
//! changes the project; a chosen part enters it only through a design command.

use eak_library::datasheet;
use eak_library::procurement::{self, SourcingPolicy};
use eak_library::selection::{self, EvalContext, FamilyRequirement};
use eak_library::sources::local::{ListFormat, LocalListSource, MAX_FILE_BYTES};
use eak_library::sources::BuiltinSource;
use eak_library::{LcscSlot, Part, PartKey, PartSource, SourceStatus};
use eak_manufacturing::assembly;
use eak_runtime::Engine;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

fn s(text: &str) -> Value {
    json!({"type": "string", "description": text})
}

fn obj(p: Value, req: &[&str]) -> Value {
    json!({"type": "object", "properties": p, "required": req, "additionalProperties": false})
}

fn part_ref() -> Value {
    obj(
        json!({
            "manufacturer": s("manufacturer as written"),
            "mpn": s("manufacturer part number"),
            "component_id": s("optional component definition id (project library or built-in) whose pins and pad map stand for this part"),
        }),
        &["manufacturer", "mpn"],
    )
}

const REQUIREMENT: &str = "FamilyRequirement: {role, family, search_terms[], criteria[{id, kind: electrical|mechanical|thermal|supply|cost, subject: spec (with name)|category|package|lifecycle|stock|unit_price, rule: {op: at_least|at_most, value, unit} | {op: one_of, values[]}, basis?}], quantity?, offer_max_age_s?, requirement_ids?}";

/// (name, description, input schema) of every `library_*` tool.
pub fn tool_specs() -> Vec<(&'static str, &'static str, Value)> {
    let list = s("optional absolute path of a part list the user supplied (.csv or .json)");
    vec![
        (
            "library_find_candidates",
            "Role-driven candidate search (M5.1): search every ready part source with the requirement's terms, merge by manufacturer+MPN, and evaluate every typed criterion from stated values only. A value no source states, an AI-proposed value, a disagreement between sources or an unconvertible unit is UNKNOWN; stock and price need offer_max_age_s and a fresh offer. Qualified only when every criterion passes. Lists skipped sources (LCSC: not connected).",
            obj(
                json!({"requirement": {"type": "object", "description": REQUIREMENT}, "part_list_path": list}),
                &["requirement"],
            ),
        ),
        (
            "library_compare_candidates",
            "Compare chosen parts against one requirement (M5.6): per-criterion results with evidence, pass/fail/unknown tallies per electrical, mechanical, thermal, supply and cost kind, and a rank among qualified parts only (by lowest fresh unit price when every qualified part has one).",
            obj(
                json!({
                    "requirement": {"type": "object", "description": REQUIREMENT},
                    "parts": {"type": "array", "items": part_ref(), "minItems": 1, "maxItems": 20},
                    "part_list_path": list,
                }),
                &["requirement", "parts"],
            ),
        ),
        (
            "library_check_equivalence",
            "Whether an alternative can replace an original part (M5.7): package, pinout and pad map (from the named component definitions), every stated specification of the original, and optional criteria. A differing value with no criterion deciding it is UNKNOWN (needs engineering review); Equivalent only when every aspect is shown compatible.",
            obj(
                json!({
                    "original": part_ref(),
                    "alternative": part_ref(),
                    "criteria": {"type": "array", "description": "optional Criterion list (see library_find_candidates)"},
                    "quantity": {"type": "integer", "minimum": 1},
                    "offer_max_age_s": {"type": "integer", "minimum": 0},
                    "part_list_path": list,
                }),
                &["original", "alternative"],
            ),
        ),
        (
            "library_sourcing_report",
            "Sourcing report of the current revision's BOM (M5.9): per line the needed quantity (line quantity × boards), every offer with its source, retrieval time and freshness under offer_max_age_s, the inventory state (covered, short, out of stock, stock not stated, stale only, no offer, not found), covering sources, named alternates, lifecycle wording, and a procurement status: ready only with two fresh covering sources and no end-of-life wording, at risk with one, blocked otherwise. Never claims availability without a fresh covering offer. Each line also carries its assembly class (M5.3) from the project's assembly records (user-attested or imported from a parts-library file the user obtained), matched by LCSC number; without a matching record the class is unknown, never inferred.",
            obj(
                json!({
                    "boards": {"type": "integer", "minimum": 1},
                    "offer_max_age_s": {"type": "integer", "minimum": 0, "description": "oldest offer age whose stock and price are used, s"},
                    "currency": s("currency for prices and the total, e.g. USD; omit for no cost"),
                    "alternates": {"type": "object", "description": "component id -> [{manufacturer, mpn}] alternate parts counted as second sources for supply only", "additionalProperties": {"type": "array", "items": part_ref()}},
                    "part_list_path": list,
                }),
                &["boards", "offer_max_age_s"],
            ),
        ),
        (
            "library_datasheet_extract",
            "Datasheet ingestion (M5.4): read parameter-table rows from a datasheet's extracted text (absolute path to a .txt file the user produced, form feed = page break; PDFs are not parsed) into values with limit class (absolute maximum, recommended operating, characteristic) from the section heading, statistic (min/typ/max) from the header column the number sits under, unit, conditions, page, section, line, the row text, the document SHA-256 and a confidence (high, or medium with the weaker cue named). Rows whose class, statistic or unit cannot be told are listed as skipped with the reason. Every value is extracted automatically and unverified, never a design-grade limit until a person checks the cited page. Writes nothing.",
            obj(
                json!({
                    "text_path": s("absolute path of the extracted text (.txt)"),
                    "manufacturer": s("manufacturer of the documented part"),
                    "mpn": s("optional part number the document covers"),
                    "revision": s("optional document revision label"),
                }),
                &["text_path", "manufacturer"],
            ),
        ),
        (
            "library_verify_pinout",
            "Pinout verification (M5.5): read the pin table from a datasheet's extracted text (absolute .txt path, form feed = page break) and check a component definition against it pad by pad: PP-006 every datasheet pin has a footprint pad, every pad a datasheet pin, and the symbol pins mapped onto each pad carry the datasheet name (case and punctuation ignored, A/B alternates match; GND vs VSS counts as different); PP-007 pad count matches and the footprint name names the stated package (otherwise requires human approval; no package stated is unknown). An empty pin table is unknown, never pass. Also returns PP-001..PP-005 for the definition and the extraction with skipped rows. Writes nothing.",
            obj(
                json!({
                    "text_path": s("absolute path of the extracted text (.txt)"),
                    "manufacturer": s("manufacturer of the documented part"),
                    "component_id": s("component definition (project library or built-in) to check"),
                    "package": s("optional package the pin table is for, e.g. SOT-23-5"),
                    "mpn": s("optional part number the document covers"),
                    "revision": s("optional document revision label"),
                }),
                &["text_path", "manufacturer", "component_id"],
            ),
        ),
    ]
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PartRef {
    manufacturer: String,
    mpn: String,
    #[serde(default)]
    component_id: Option<String>,
}

fn now_s() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Read a user-supplied part list (bounded, absolute path, .csv or .json).
pub fn open_part_list(path: &str, now: u64) -> Result<LocalListSource, String> {
    let p = Path::new(path);
    if !p.is_absolute() {
        return Err(format!("part_list_path must be absolute, got {path:?}"));
    }
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    let format = match ext.as_deref() {
        Some("csv") => ListFormat::Csv,
        Some("json") => ListFormat::Json,
        _ => return Err(format!("part_list_path must end in .csv or .json: {path}")),
    };
    let meta = std::fs::metadata(p).map_err(|e| format!("{path}: {e}"))?;
    if meta.len() > MAX_FILE_BYTES as u64 {
        return Err(format!("{path} is larger than {MAX_FILE_BYTES} bytes"));
    }
    let bytes = std::fs::read(p).map_err(|e| format!("{path}: {e}"))?;
    Ok(LocalListSource::import(
        "local-list",
        path,
        format,
        &bytes,
        Some(now),
    ))
}

struct Sources {
    builtin: BuiltinSource,
    list: Option<LocalListSource>,
    lcsc: LcscSlot,
}

impl Sources {
    fn open(args: &Value, now: u64) -> Result<Sources, String> {
        let list = match args.get("part_list_path").and_then(Value::as_str) {
            Some(p) => Some(open_part_list(p, now)?),
            None => None,
        };
        Ok(Sources {
            builtin: BuiltinSource::new(),
            list,
            lcsc: LcscSlot,
        })
    }

    fn all(&self) -> Vec<&dyn PartSource> {
        let mut v: Vec<&dyn PartSource> = vec![&self.builtin];
        if let Some(l) = &self.list {
            v.push(l);
        }
        v.push(&self.lcsc);
        v
    }

    /// Every source with its status and terms, plus the part list's import report.
    fn report(&self) -> Value {
        let sources: Vec<Value> = self
            .all()
            .iter()
            .map(|s| json!({"id": s.id(), "status": s.status_text(), "terms": s.terms()}))
            .collect();
        json!({
            "sources": sources,
            "part_list_import": self.list.as_ref().map(|l| l.report()),
        })
    }

    /// The merged part for one reference, from every ready source that has it.
    fn fetch(&self, r: &PartRef) -> Result<Part, String> {
        let key = PartKey::new(&r.manufacturer, &r.mpn)
            .map_err(|e| format!("{} {}: {e}", r.manufacturer, r.mpn))?;
        let mut records = Vec::new();
        let mut errors = Vec::new();
        for s in self.all() {
            if s.status() != SourceStatus::Ready {
                continue;
            }
            match s.fetch(&key) {
                Ok(Some(rec)) => records.push(rec),
                Ok(None) => {}
                Err(e) => errors.push(format!("{}: {e}", s.id())),
            }
        }
        let mut parts = Part::merge(records);
        if parts.is_empty() {
            let mut why = format!(
                "{} {} is not in any ready part source",
                r.manufacturer, r.mpn
            );
            if !errors.is_empty() {
                why.push_str(&format!(" ({})", errors.join("; ")));
            }
            return Err(why);
        }
        Ok(parts.remove(0))
    }
}

fn requirement(args: &Value) -> Result<FamilyRequirement, String> {
    let v = args
        .get("requirement")
        .cloned()
        .ok_or("requirement is required")?;
    serde_json::from_value(v).map_err(|e| format!("requirement: {e}"))
}

fn component(engine: &Engine, id: Option<&str>) -> Result<Option<eak_core::ComponentDef>, String> {
    let Some(id) = id else {
        return Ok(None);
    };
    engine
        .project()
        .library
        .get(id)
        .cloned()
        .or_else(|| {
            eak_core::builtin::components()
                .into_iter()
                .find(|c| c.id == id)
        })
        .map(Some)
        .ok_or_else(|| {
            format!("component {id} is in neither the project library nor the built-in library")
        })
}

fn to_json<T: serde::Serialize>(v: &T) -> Result<Value, String> {
    serde_json::to_value(v).map_err(|e| e.to_string())
}

fn part_refs(args: &Value) -> Result<Vec<PartRef>, String> {
    let v = args.get("parts").cloned().ok_or("parts is required")?;
    let refs: Vec<PartRef> = serde_json::from_value(v).map_err(|e| format!("parts: {e}"))?;
    if refs.is_empty() || refs.len() > 20 {
        return Err("parts must name 1 to 20 parts".into());
    }
    Ok(refs)
}

fn one_ref(args: &Value, k: &str) -> Result<PartRef, String> {
    let v = args
        .get(k)
        .cloned()
        .ok_or_else(|| format!("{k} is required"))?;
    serde_json::from_value(v).map_err(|e| format!("{k}: {e}"))
}

/// `library_datasheet_extract`: read the extracted text the user named and return the extraction.
/// The extracted datasheet text `text_path` names, and the document facts in `args`.
fn datasheet_input(args: &Value) -> Result<(String, String, datasheet::DocumentMeta), String> {
    let text_path = args
        .get("text_path")
        .and_then(Value::as_str)
        .ok_or("text_path is required")?;
    let p = Path::new(text_path);
    if !p.is_absolute() {
        return Err(format!("text_path must be absolute, got {text_path:?}"));
    }
    if !p
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("txt"))
    {
        return Err(format!(
            "text_path must be extracted text ending in .txt (PDFs are not parsed): {text_path}"
        ));
    }
    let size = std::fs::metadata(p)
        .map_err(|e| format!("{text_path}: {e}"))?
        .len();
    if size > datasheet::MAX_TEXT_BYTES as u64 {
        return Err(format!(
            "{text_path} is larger than {} bytes",
            datasheet::MAX_TEXT_BYTES
        ));
    }
    let bytes = std::fs::read(p).map_err(|e| format!("{text_path}: {e}"))?;
    let text = String::from_utf8(bytes).map_err(|_| format!("{text_path} is not UTF-8 text"))?;
    let opt = |k: &str| {
        args.get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(String::from)
    };
    let meta = datasheet::DocumentMeta {
        manufacturer: opt("manufacturer").ok_or("manufacturer is required")?,
        mpn: opt("mpn"),
        revision: opt("revision"),
    };
    Ok((text_path.to_string(), text, meta))
}

fn datasheet_extract(args: &Value) -> Result<Value, String> {
    let (text_path, text, meta) = datasheet_input(args)?;
    let x = datasheet::extract(&text, &meta)?;
    Ok(json!({"result": to_json(&x)?, "text_path": text_path}))
}

/// `library_verify_pinout`: the pin table of the datasheet text against a component definition
/// (PP-006, PP-007), with PP-001..PP-005 of the definition alongside.
fn verify_pinout(engine: &Engine, args: &Value) -> Result<Value, String> {
    let (text_path, text, meta) = datasheet_input(args)?;
    let id = args
        .get("component_id")
        .and_then(Value::as_str)
        .ok_or("component_id is required")?;
    let def = component(engine, Some(id))?.ok_or("component_id is required")?;
    let package = args.get("package").and_then(Value::as_str);
    let x = datasheet::extract_pinout(&text, &meta, package)?;
    let pinout = eak_validation::pinout::verify(&def, &x.pinout);
    let pin_pad = eak_validation::pin_pad::verify(&def);
    Ok(json!({
        "result": {
            "pinout": to_json(&pinout)?,
            "pin_pad": to_json(&pin_pad)?,
            "extraction": to_json(&x)?,
        },
        "text_path": text_path,
    }))
}

pub fn read(engine: &Engine, name: &str, args: &Value) -> Result<Value, String> {
    if name == "library_datasheet_extract" {
        return datasheet_extract(args);
    }
    if name == "library_verify_pinout" {
        return verify_pinout(engine, args);
    }
    let now = now_s();
    let sources = Sources::open(args, now)?;
    let result = match name {
        "library_find_candidates" => {
            let req = requirement(args)?;
            to_json(&selection::search_candidates(&sources.all(), &req, now))?
        }
        "library_compare_candidates" => {
            let req = requirement(args)?;
            let mut parts = Vec::new();
            let mut not_found = Vec::new();
            for r in &part_refs(args)? {
                match sources.fetch(r) {
                    Ok(p) => parts.push(p),
                    Err(why) => not_found.push(why),
                }
            }
            let mut v = to_json(&selection::compare(&parts, &req, now))?;
            v["not_found"] = json!(not_found);
            v
        }
        "library_check_equivalence" => {
            let (o, a) = (one_ref(args, "original")?, one_ref(args, "alternative")?);
            let criteria: Vec<selection::Criterion> = match args.get("criteria") {
                Some(c) => {
                    serde_json::from_value(c.clone()).map_err(|e| format!("criteria: {e}"))?
                }
                None => Vec::new(),
            };
            let ctx = EvalContext {
                quantity: args
                    .get("quantity")
                    .and_then(Value::as_u64)
                    .unwrap_or(1)
                    .max(1),
                offer_max_age_s: args.get("offer_max_age_s").and_then(Value::as_u64),
                now_unix_s: now,
            };
            let (op, ap) = (sources.fetch(&o)?, sources.fetch(&a)?);
            let od = component(engine, o.component_id.as_deref())?;
            let ad = component(engine, a.component_id.as_deref())?;
            to_json(&selection::check_equivalence(
                &op,
                &ap,
                od.as_ref(),
                ad.as_ref(),
                &criteria,
                &ctx,
            ))?
        }
        "library_sourcing_report" => {
            let num = |k: &str| {
                args.get(k)
                    .and_then(Value::as_u64)
                    .ok_or_else(|| format!("{k} must be a non-negative integer"))
            };
            let policy = SourcingPolicy {
                boards: num("boards")?.max(1),
                offer_max_age_s: num("offer_max_age_s")?,
                currency: args
                    .get("currency")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|c| !c.is_empty())
                    .map(String::from),
            };
            let mut alternates: BTreeMap<String, Vec<PartKey>> = BTreeMap::new();
            if let Some(Value::Object(m)) = args.get("alternates") {
                for (comp, list) in m {
                    let refs: Vec<PartRef> = serde_json::from_value(list.clone())
                        .map_err(|e| format!("alternates.{comp}: {e}"))?;
                    for r in refs {
                        let k = PartKey::new(&r.manufacturer, &r.mpn)
                            .map_err(|e| format!("alternates.{comp}: {e}"))?;
                        alternates.entry(comp.clone()).or_default().push(k);
                    }
                }
            }
            let mut report = procurement::sourcing_report(
                engine.project(),
                &sources.all(),
                &alternates,
                &policy,
                now,
            );
            let records = engine
                .dir()
                .map(|d| assembly::read_records(&d.join("sourcing")))
                .unwrap_or_default();
            procurement::map_assembly(&mut report, engine.project(), &records);
            to_json(&report)?
        }
        other => return Err(format!("no library tool named {other}")),
    };
    let mut out = json!({"result": result, "now_unix_s": now});
    if let (Some(m), Value::Object(r)) = (out.as_object_mut(), sources.report()) {
        m.extend(r);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_library_tool_is_named_and_has_an_object_schema() {
        let specs = tool_specs();
        assert_eq!(specs.len(), 6);
        for (name, _, schema) in specs {
            assert!(name.starts_with("library_"));
            assert_eq!(schema["type"], "object");
        }
    }

    #[test]
    fn relative_and_unknown_part_lists_are_refused() {
        assert!(open_part_list("parts.csv", 0).is_err());
        let abs = std::env::temp_dir().join("eak-parts.txt");
        assert!(open_part_list(&abs.to_string_lossy(), 0).is_err());
    }

    #[test]
    fn a_part_list_feeds_the_candidate_search_and_lcsc_is_reported_not_connected() {
        let dir = std::env::temp_dir().join(format!("eak-harness-lib-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("parts.csv");
        std::fs::write(
            &path,
            "manufacturer,mpn,description,package,spec:Vin max [V]\nMaker,LDO-1,LDO regulator,SOT-23-5,6\nMaker,LDO-2,LDO regulator,SOT-23-5,4\n",
        )
        .unwrap();
        let engine = Engine::in_memory(eak_core::Project::new("lib-tools"));
        let args = json!({
            "part_list_path": path.to_string_lossy(),
            "requirement": {
                "role": "U1", "family": "LDO", "search_terms": ["LDO regulator"],
                "criteria": [
                    {"id": "vin", "kind": "electrical", "subject": "spec", "name": "Vin max",
                     "rule": {"op": "at_least", "value": 5.5, "unit": "V"}}
                ]
            }
        });
        let v = read(&engine, "library_find_candidates", &args).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        let c = v["result"]["candidates"].as_array().unwrap();
        let verdict = |mpn: &str| {
            c.iter()
                .find(|c| c["display_mpn"] == mpn)
                .map(|c| c["verdict"].as_str().unwrap_or("").to_string())
        };
        assert_eq!(verdict("LDO-1").as_deref(), Some("qualified"));
        assert_eq!(verdict("LDO-2").as_deref(), Some("rejected"));
        // A built-in part states no Vin max, so it can only be undetermined, never qualified.
        for other in c
            .iter()
            .filter(|c| c["display_mpn"] != "LDO-1" && c["display_mpn"] != "LDO-2")
        {
            assert_eq!(other["verdict"], "undetermined", "{other}");
        }
        let lcsc = v["sources"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == LcscSlot::ID)
            .unwrap();
        assert_eq!(lcsc["status"], "not connected");
    }

    #[test]
    fn a_bom_line_without_any_offer_is_blocked_not_available() {
        let mut p = eak_core::Project::new("sourcing-tool");
        let def = eak_core::builtin::components()
            .into_iter()
            .find(|c| c.manufacturer.is_some() && c.mpn.is_some())
            .expect("a built-in part with a manufacturer and MPN");
        let comp = def.id.clone();
        p.library.insert(comp.clone(), def);
        let sheet = p.first_sheet_id().cloned().unwrap_or_default();
        p.schematic.symbols.insert(
            "sym_1".into(),
            eak_core::SymbolInstance {
                id: "sym_1".into(),
                sheet_id: sheet,
                component_id: comp,
                refdes: "U1".into(),
                value: "X".into(),
                position: eak_core::Point::mm(0.0, 0.0),
                rotation: eak_core::Rotation::R0,
                mirror: false,
                field_visibility: Default::default(),
            },
        );
        let engine = Engine::in_memory(p);
        let args = json!({"boards": 5, "offer_max_age_s": 86400, "currency": "USD"});
        let v = read(&engine, "library_sourcing_report", &args).unwrap();
        let line = &v["result"]["lines"][0];
        assert_eq!(line["quantity_needed"], 5);
        assert_eq!(line["inventory"], "no_offer", "{line}");
        assert_eq!(line["procurement"], "blocked");
        assert_eq!(v["result"]["cost"]["state"], "incomplete");
        assert_eq!(line["assembly"]["class"], "unknown", "{line}");
        assert_eq!(v["result"]["assembly_provider"]["state"], "no_data");
        assert!(read(&engine, "library_sourcing_report", &json!({"boards": 1})).is_err());
    }

    #[test]
    fn datasheet_extract_reads_a_text_file_and_refuses_other_inputs() {
        let dir = std::env::temp_dir().join(format!("eak-harness-ds-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ex.txt");
        // Synthetic text written for this test.
        let text = format!(
            "Absolute Maximum Ratings\n{:40}MIN       MAX       UNIT\n{:<24}{:<16}-0.3      6.5       V\n",
            "", "Input voltage", "VIN"
        );
        std::fs::write(&path, text).unwrap();
        let engine = Engine::in_memory(eak_core::Project::new("ds"));
        let args = json!({"text_path": path.to_string_lossy(), "manufacturer": "Example Semi"});
        let v = read(&engine, "library_datasheet_extract", &args).unwrap();
        let vals = v["result"]["values"].as_array().unwrap();
        assert_eq!(vals.len(), 2, "{v}");
        assert_eq!(vals[1]["value"]["statistic"], "max");
        assert_eq!(vals[1]["value"]["value"], 6.5);
        assert_eq!(vals[1]["value"]["extraction"]["how"], "extracted_auto");
        assert_eq!(vals[1]["value"]["source"]["page"], 1);
        let bad = json!({"text_path": "ex.txt", "manufacturer": "M"});
        assert!(read(&engine, "library_datasheet_extract", &bad).is_err());
        let pdf = json!({"text_path": dir.join("ex.pdf").to_string_lossy(), "manufacturer": "M"});
        assert!(read(&engine, "library_datasheet_extract", &pdf).is_err());
        let no_maker = json!({"text_path": path.to_string_lossy()});
        assert!(read(&engine, "library_datasheet_extract", &no_maker).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn verify_pinout_checks_a_definition_against_the_text_pin_table() {
        let def = eak_core::builtin::components()
            .into_iter()
            .find(|c| {
                c.symbol.pins.len() >= 3
                    && !c.pin_map.is_empty()
                    && c.symbol.pins.iter().all(|p| {
                        let n = p.name.trim();
                        !n.is_empty() && n.len() <= 12 && !n.contains("  ")
                    })
            })
            .expect("a built-in part with named pins");
        // A pin table written for this test from the definition itself.
        let mut text = format!(
            "Pin Configuration and Functions\n{:<16}{:<8}\n",
            "NAME", "NO."
        );
        let mut listed = std::collections::BTreeSet::new();
        for pin in &def.symbol.pins {
            for pad in def.pin_map.get(&pin.number).into_iter().flatten() {
                text.push_str(&format!("{:<16}{pad}\n", pin.name.trim()));
                listed.insert(pad.clone());
            }
        }
        for pad in &def.footprint.pads {
            let n = pad.number.trim();
            if !n.is_empty() && !n.starts_with("MP") && !listed.contains(n) {
                text.push_str(&format!("{:<16}{n}\n", "NC"));
            }
        }
        let dir = std::env::temp_dir().join(format!("eak-harness-pinout-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pins.txt");
        std::fs::write(&path, text).unwrap();
        let engine = Engine::in_memory(eak_core::Project::new("pins"));
        let args = json!({
            "text_path": path.to_string_lossy(),
            "manufacturer": "Example Semi",
            "component_id": def.id,
        });
        let v = read(&engine, "library_verify_pinout", &args).unwrap();
        let rules = &v["result"]["pinout"]["rule_results"];
        assert_eq!(rules[0]["rule_id"], "PP-006");
        assert_eq!(rules[0]["state"], "PASS", "{v}");
        assert_eq!(rules[1]["state"], "UNKNOWN", "no package stated");
        assert!(v["result"]["pin_pad"]["rule_results"].is_array());
        let mut bad = args.clone();
        bad["component_id"] = json!("no-such-part");
        assert!(read(&engine, "library_verify_pinout", &bad).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }
}

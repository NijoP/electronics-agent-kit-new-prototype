//! Sourcing report (M5.9): supplier stock and price freshness, inventory states, second source
//! and a procurement status per BOM line. Library data only; nothing here changes a design.
//!
//! The BOM lines come from `eak_manufacturing::bom::build` (the schematic grouped by component
//! and value). Each line's part identity is the component's manufacturer and MPN; its offers
//! come only from the part sources asked, and every offer is shown with its source, retrieval
//! time and freshness under the caller's age limit:
//! * an offer retrieved longer ago than the limit is **stale** and its stock is not used;
//! * an offer dated after "now" is **future-dated** and not used;
//! * a line with no offer, only stale offers, or fresh offers that state no stock has an
//!   inventory state saying exactly that, never "in stock".
//!
//! A line is [`Procurement::Ready`] only when one fresh offer covers the needed quantity, a
//! second fresh source (another supplier, or a named alternate part) also covers it, and the
//! stated lifecycle carries no end-of-life wording. One covering source is `AtRisk`; anything
//! less is `Blocked`. An alternate part is a second source here only for supply: whether it can
//! replace the part is the equivalence check's question (`selection::check_equivalence`).

use crate::part::{OfferSnapshot, Part, PartKey, SourceId};
use crate::selection::{offer_is_fresh, unit_price_at};
use crate::source::{PartSource, SourceStatus};
use eak_core::Project;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// What the report assumes; every field is the caller's choice and is echoed in the report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourcingPolicy {
    /// Boards to build; the needed quantity is the line quantity times this.
    pub boards: u64,
    /// Oldest offer age, in seconds, whose stock and price are used.
    pub offer_max_age_s: u64,
    /// Currency for prices and totals; `None` reports no cost.
    #[serde(default)]
    pub currency: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Freshness {
    Fresh {
        age_s: u64,
    },
    Stale {
        age_s: u64,
    },
    /// Retrieved after "now": a clock or data error, never used.
    FutureDated,
}

/// One offer as the report shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfferView {
    pub part: PartKey,
    pub source: SourceId,
    pub supplier_pn: Option<String>,
    pub stock: Option<u64>,
    /// Unit price at the needed quantity in the policy currency, as decimal text.
    pub unit_price: Option<String>,
    pub retrieved_at_unix_s: u64,
    pub freshness: Freshness,
    pub terms_note: String,
}

/// What the fresh offers of one part say about the needed quantity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InventoryState {
    /// A fresh offer states stock of at least the needed quantity.
    Covered,
    /// Fresh offers state stock, but none reaches the needed quantity.
    Short,
    /// Every fresh offer that states stock states zero.
    OutOfStock,
    /// Fresh offers exist but none states stock.
    StockNotStated,
    /// Offers exist but none is fresh.
    StaleOnly,
    /// No source states an offer.
    NoOffer,
    /// The part was not found in any ready source (or has no identity).
    NotFound,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Procurement {
    /// Covered by two fresh sources, no end-of-life wording.
    Ready,
    /// Covered by one fresh source, or lifecycle wording says end of life.
    AtRisk,
    /// Availability not established or not available.
    Blocked,
}

/// An alternate part named for a line, with its own supply state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlternateView {
    pub part: PartKey,
    pub display: String,
    pub inventory: InventoryState,
    pub covering_sources: Vec<SourceId>,
}

/// One BOM line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourcingLine {
    pub component_id: String,
    pub value: String,
    pub designators: Vec<String>,
    pub quantity_per_board: u64,
    pub quantity_needed: u64,
    pub manufacturer: Option<String>,
    pub mpn: Option<String>,
    pub part: Option<PartKey>,
    pub offers: Vec<OfferView>,
    pub inventory: InventoryState,
    /// Sources whose fresh offer covers the needed quantity.
    pub covering_sources: Vec<SourceId>,
    pub alternates: Vec<AlternateView>,
    pub second_source: bool,
    pub lifecycle: Vec<String>,
    pub lifecycle_risk: bool,
    /// Lowest fresh unit price among covering offers, as decimal text.
    pub unit_price: Option<String>,
    pub procurement: Procurement,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Summary {
    pub lines: usize,
    pub ready: usize,
    pub at_risk: usize,
    pub blocked: usize,
}

/// A total cost, or why there is none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Cost {
    Total {
        currency: String,
        amount: f64,
    },
    Incomplete {
        currency: String,
        lines_without_price: usize,
    },
    NotRequested,
}

/// A source that was not asked, with its status text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceNotReady {
    pub source: SourceId,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourcingReport {
    pub generated_at_unix_s: u64,
    pub revision: u64,
    pub policy: SourcingPolicy,
    pub lines: Vec<SourcingLine>,
    pub summary: Summary,
    pub cost: Cost,
    pub sources_not_ready: Vec<SourceNotReady>,
    pub limitations: Vec<String>,
}

pub const LIMITATIONS: &[&str] = &[
    "stock and price are each source's statement at its retrieval time; nothing is reserved or ordered",
    "only the part sources asked are considered; a supplier not connected contributes nothing",
    "quantities are per line times boards; attrition, minimum order and reel sizes are not added",
    "a covering offer is one offer with enough stated stock; splitting an order across suppliers is not assumed",
    "lifecycle risk is read from the source's own lifecycle wording only",
    "an alternate counts as a second source for supply only; its equivalence is checked separately",
];

const EOL_PHRASES: &[&str] = &[
    "obsolete",
    "end of life",
    "discontinued",
    "not recommended",
    "last time buy",
];
const EOL_TOKENS: &[&str] = &["eol", "nrnd", "ltb"];

/// Whether lifecycle text states end of life (or not recommended for new designs).
pub fn lifecycle_is_risk(text: &str) -> bool {
    let t = text.to_lowercase();
    EOL_PHRASES.iter().any(|p| t.contains(p))
        || t.split(|c: char| !c.is_alphanumeric())
            .any(|w| EOL_TOKENS.contains(&w))
}

/// Freshness of an offer under an age limit.
pub fn freshness(o: &OfferSnapshot, max_age_s: u64, now_unix_s: u64) -> Freshness {
    if o.retrieved_at_unix_s > now_unix_s {
        Freshness::FutureDated
    } else if offer_is_fresh(o, max_age_s, now_unix_s) {
        Freshness::Fresh {
            age_s: now_unix_s - o.retrieved_at_unix_s,
        }
    } else {
        Freshness::Stale {
            age_s: now_unix_s - o.retrieved_at_unix_s,
        }
    }
}

/// The merged part for a key from every ready source that has it, plus fetch errors.
pub fn fetch_part(sources: &[&dyn PartSource], key: &PartKey) -> (Option<Part>, Vec<String>) {
    let mut records = Vec::new();
    let mut errors = Vec::new();
    for s in sources {
        if s.status() != SourceStatus::Ready {
            continue;
        }
        match s.fetch(key) {
            Ok(Some(r)) => records.push(r),
            Ok(None) => {}
            Err(e) => errors.push(format!("{}: {e}", s.id())),
        }
    }
    (Part::merge(records).into_iter().next(), errors)
}

struct Supply {
    offers: Vec<OfferView>,
    inventory: InventoryState,
    covering: Vec<SourceId>,
    best_price: Option<f64>,
}

fn supply(part: &Part, needed: u64, policy: &SourcingPolicy, now: u64) -> Supply {
    let currency = policy.currency.as_deref();
    let all = part.offers();
    let offers: Vec<OfferView> = all
        .iter()
        .map(|o| OfferView {
            part: part.key.clone(),
            source: o.source.clone(),
            supplier_pn: o.supplier_pn.clone(),
            stock: o.stock,
            unit_price: currency
                .and_then(|c| unit_price_at(o, needed, c))
                .map(|p| p.to_string()),
            retrieved_at_unix_s: o.retrieved_at_unix_s,
            freshness: freshness(o, policy.offer_max_age_s, now),
            terms_note: o.terms_note.clone(),
        })
        .collect();
    let fresh: Vec<&OfferSnapshot> = all
        .into_iter()
        .filter(|o| offer_is_fresh(o, policy.offer_max_age_s, now))
        .collect();
    let stated: Vec<u64> = fresh.iter().filter_map(|o| o.stock).collect();
    let covering_offers: Vec<&OfferSnapshot> = fresh
        .iter()
        .copied()
        .filter(|o| o.stock.is_some_and(|s| s >= needed))
        .collect();
    let inventory = if offers.is_empty() {
        InventoryState::NoOffer
    } else if fresh.is_empty() {
        InventoryState::StaleOnly
    } else if stated.is_empty() {
        InventoryState::StockNotStated
    } else if !covering_offers.is_empty() {
        InventoryState::Covered
    } else if stated.iter().all(|s| *s == 0) {
        InventoryState::OutOfStock
    } else {
        InventoryState::Short
    };
    let covering: Vec<SourceId> = covering_offers
        .iter()
        .map(|o| o.source.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let best_price = currency.and_then(|c| {
        covering_offers
            .iter()
            .filter_map(|o| unit_price_at(o, needed, c))
            .min_by(f64::total_cmp)
    });
    Supply {
        offers,
        inventory,
        covering,
        best_price,
    }
}

fn some_text(s: Option<&str>) -> Option<&str> {
    s.map(str::trim).filter(|s| !s.is_empty())
}

fn part_key_of(manufacturer: Option<&str>, mpn: Option<&str>) -> Result<PartKey, String> {
    match (some_text(manufacturer), some_text(mpn)) {
        (Some(m), Some(n)) => PartKey::new(m, n).map_err(|e| format!("no part identity: {e}")),
        _ => Err("no part identity: the component has no manufacturer and MPN".into()),
    }
}

fn alternate_view(
    sources: &[&dyn PartSource],
    alt: &PartKey,
    needed: u64,
    policy: &SourcingPolicy,
    now: u64,
    line: &mut SourcingLine,
) -> AlternateView {
    let (ap, errs) = fetch_part(sources, alt);
    line.reasons.extend(errs);
    match ap {
        Some(ap) => {
            let s = supply(&ap, needed, policy, now);
            line.offers.extend(s.offers);
            AlternateView {
                part: alt.clone(),
                display: format!("{} {}", ap.display_manufacturer(), ap.display_mpn()),
                inventory: s.inventory,
                covering_sources: s.covering,
            }
        }
        None => AlternateView {
            part: alt.clone(),
            display: format!("{} {}", alt.manufacturer(), alt.mpn()),
            inventory: InventoryState::NotFound,
            covering_sources: Vec::new(),
        },
    }
}

fn decide(line: &mut SourcingLine) {
    let covered = line.inventory == InventoryState::Covered;
    let alt_covered = line
        .alternates
        .iter()
        .any(|a| a.inventory == InventoryState::Covered);
    line.second_source = covered && (line.covering_sources.len() >= 2 || alt_covered);
    line.procurement = if !covered {
        line.reasons.push(format!(
            "inventory {:?} for {} needed: availability is not established",
            line.inventory, line.quantity_needed
        ));
        Procurement::Blocked
    } else if line.lifecycle_risk {
        line.reasons
            .push(format!("lifecycle states {:?}", line.lifecycle));
        Procurement::AtRisk
    } else if !line.second_source {
        line.reasons
            .push("only one fresh source covers the needed quantity".into());
        Procurement::AtRisk
    } else {
        Procurement::Ready
    };
}

fn total_cost(lines: &[SourcingLine], currency: Option<&str>) -> Cost {
    let Some(c) = currency else {
        return Cost::NotRequested;
    };
    let priced: Vec<f64> = lines
        .iter()
        .filter_map(|l| {
            let p: f64 = l.unit_price.as_deref()?.parse().ok()?;
            Some(p * l.quantity_needed as f64)
        })
        .collect();
    if priced.len() == lines.len() && !lines.is_empty() {
        Cost::Total {
            currency: c.to_string(),
            amount: priced.iter().sum(),
        }
    } else {
        Cost::Incomplete {
            currency: c.to_string(),
            lines_without_price: lines.len() - priced.len(),
        }
    }
}

/// Build the sourcing report of a project's BOM. `alternates` maps a component id to alternate
/// parts named for it.
pub fn sourcing_report(
    project: &Project,
    sources: &[&dyn PartSource],
    alternates: &BTreeMap<String, Vec<PartKey>>,
    policy: &SourcingPolicy,
    now_unix_s: u64,
) -> SourcingReport {
    let boards = policy.boards.max(1);
    let mut lines = Vec::new();
    for b in eak_manufacturing::bom::build(project, &[]) {
        let per_board = b.quantity as u64;
        let needed = per_board.saturating_mul(boards);
        let key = part_key_of(b.manufacturer.as_deref(), b.mpn.as_deref());
        let mut line = SourcingLine {
            component_id: b.component_id.clone(),
            value: b.value.clone(),
            designators: b.designators.clone(),
            quantity_per_board: per_board,
            quantity_needed: needed,
            manufacturer: b.manufacturer.clone(),
            mpn: b.mpn.clone(),
            part: key.as_ref().ok().cloned(),
            offers: Vec::new(),
            inventory: InventoryState::NotFound,
            covering_sources: Vec::new(),
            alternates: Vec::new(),
            second_source: false,
            lifecycle: Vec::new(),
            lifecycle_risk: false,
            unit_price: None,
            procurement: Procurement::Blocked,
            reasons: Vec::new(),
        };
        match &key {
            Err(why) => line.reasons.push(why.clone()),
            Ok(k) => {
                let (part, errors) = fetch_part(sources, k);
                line.reasons.extend(errors);
                match part {
                    None => line
                        .reasons
                        .push("the part is not in any ready part source".into()),
                    Some(p) => {
                        let s = supply(&p, needed, policy, now_unix_s);
                        line.offers = s.offers;
                        line.inventory = s.inventory;
                        line.covering_sources = s.covering;
                        line.unit_price = s.best_price.map(|p| p.to_string());
                        line.lifecycle = p
                            .records
                            .iter()
                            .filter_map(|r| r.lifecycle.clone())
                            .collect();
                        line.lifecycle_risk = line.lifecycle.iter().any(|l| lifecycle_is_risk(l));
                    }
                }
            }
        }
        for alt in alternates.get(&b.component_id).into_iter().flatten() {
            if key.as_ref().ok() == Some(alt) {
                continue;
            }
            let view = alternate_view(sources, alt, needed, policy, now_unix_s, &mut line);
            line.alternates.push(view);
        }
        decide(&mut line);
        lines.push(line);
    }
    let count = |p: Procurement| lines.iter().filter(|l| l.procurement == p).count();
    let summary = Summary {
        lines: lines.len(),
        ready: count(Procurement::Ready),
        at_risk: count(Procurement::AtRisk),
        blocked: count(Procurement::Blocked),
    };
    SourcingReport {
        generated_at_unix_s: now_unix_s,
        revision: project.revision,
        policy: policy.clone(),
        cost: total_cost(&lines, policy.currency.as_deref()),
        lines,
        summary,
        sources_not_ready: sources
            .iter()
            .filter(|s| s.status() != SourceStatus::Ready)
            .map(|s| SourceNotReady {
                source: s.id(),
                status: s.status_text(),
            })
            .collect(),
        limitations: LIMITATIONS.iter().map(|s| s.to_string()).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::part::{PartRecord, PriceBreak, Provenance};
    use crate::source::{Capabilities, PartQuery, SourceAnswer, SourceError, SourceKind};
    use eak_core::{Point, Rotation, SymbolInstance};

    const NOW: u64 = 1_800_000_000;

    struct Src(&'static str, Vec<PartRecord>);

    impl PartSource for Src {
        fn id(&self) -> SourceId {
            SourceId::new(self.0)
        }
        fn kind(&self) -> SourceKind {
            SourceKind::Local
        }
        fn capabilities(&self) -> Capabilities {
            Capabilities::default()
        }
        fn status(&self) -> SourceStatus {
            SourceStatus::Ready
        }
        fn terms(&self) -> String {
            "fixture".into()
        }
        fn search(&self, _q: &PartQuery) -> Result<SourceAnswer, SourceError> {
            Ok(SourceAnswer::default())
        }
        fn fetch(&self, key: &PartKey) -> Result<Option<PartRecord>, SourceError> {
            Ok(self.1.iter().find(|r| &r.key == key).cloned())
        }
    }

    fn rec(src: &'static str, maker: &str, mpn: &str, stock: Option<u64>, age: u64) -> PartRecord {
        let mut r = PartRecord::new(
            maker,
            mpn,
            Provenance {
                source: SourceId::new(src),
                reference: "fixture".into(),
                retrieved_at_unix_s: Some(NOW.saturating_sub(age)),
                raw_sha256: None,
            },
        )
        .unwrap();
        r.offers.push(OfferSnapshot {
            source: SourceId::new(src),
            supplier_pn: Some(format!("{src}-{mpn}")),
            stock,
            breaks: vec![PriceBreak {
                min_quantity: 1,
                unit_price: "0.10".into(),
                currency: "USD".into(),
            }],
            retrieved_at_unix_s: NOW.saturating_sub(age),
            terms_note: "fixture".into(),
        });
        r
    }

    /// A project whose one library part has the given identity, placed `n` times.
    fn project(maker: Option<&str>, mpn: Option<&str>, n: usize) -> Project {
        let mut p = Project::new("sourcing");
        let mut def = eak_core::builtin::components().remove(0);
        def.manufacturer = maker.map(String::from);
        def.mpn = mpn.map(String::from);
        let comp = def.id.clone();
        p.library.insert(comp.clone(), def);
        let sheet = p.first_sheet_id().cloned().unwrap_or_default();
        for i in 0..n {
            let id = format!("sym_{i}");
            p.schematic.symbols.insert(
                id.clone(),
                SymbolInstance {
                    id,
                    sheet_id: sheet.clone(),
                    component_id: comp.clone(),
                    refdes: format!("U{}", i + 1),
                    value: "X".into(),
                    position: Point::mm(10.0 * i as f64, 0.0),
                    rotation: Rotation::R0,
                    mirror: false,
                    field_visibility: Default::default(),
                },
            );
        }
        p
    }

    fn policy() -> SourcingPolicy {
        SourcingPolicy {
            boards: 10,
            offer_max_age_s: 3600,
            currency: Some("USD".into()),
        }
    }

    fn report(
        p: &Project,
        s: &[&dyn PartSource],
        alts: &BTreeMap<String, Vec<PartKey>>,
        now: u64,
    ) -> SourcingReport {
        sourcing_report(p, s, alts, &policy(), now)
    }

    #[test]
    fn lifecycle_wording() {
        for t in [
            "Obsolete",
            "EOL",
            "NRND",
            "Not Recommended for New Designs",
            "Last Time Buy",
        ] {
            assert!(lifecycle_is_risk(t), "{t}");
        }
        for t in ["Active", "In Production", "geology"] {
            assert!(!lifecycle_is_risk(t), "{t}");
        }
    }

    #[test]
    fn two_fresh_covering_sources_are_ready_one_is_at_risk() {
        let p = project(Some("Maker"), Some("P1"), 2);
        let a = Src(
            "supplier-a",
            vec![rec("supplier-a", "Maker", "P1", Some(100), 60)],
        );
        let b = Src(
            "supplier-b",
            vec![rec("supplier-b", "Maker", "P1", Some(20), 60)],
        );
        let none = BTreeMap::new();
        let r = report(&p, &[&a, &b], &none, NOW);
        assert_eq!(r.lines.len(), 1);
        let l = &r.lines[0];
        assert_eq!(l.quantity_needed, 20);
        assert_eq!(l.inventory, InventoryState::Covered);
        assert_eq!(l.covering_sources.len(), 2);
        assert_eq!(l.procurement, Procurement::Ready, "{:?}", l.reasons);
        match &r.cost {
            Cost::Total { currency, amount } => {
                assert_eq!(currency, "USD");
                assert!((amount - 2.0).abs() < 1e-9, "{amount}");
            }
            other => panic!("{other:?}"),
        }
        let r = report(&p, &[&a], &none, NOW);
        assert_eq!(r.lines[0].procurement, Procurement::AtRisk);
        assert!(!r.lines[0].second_source);
        assert_eq!(r.summary.at_risk, 1);
    }

    #[test]
    fn stale_missing_and_unstated_stock_is_never_available() {
        let p = project(Some("Maker"), Some("P1"), 1);
        let none = BTreeMap::new();
        let stale = Src("s", vec![rec("s", "Maker", "P1", Some(1000), 7200)]);
        let r = report(&p, &[&stale], &none, NOW);
        assert_eq!(r.lines[0].inventory, InventoryState::StaleOnly);
        assert_eq!(r.lines[0].procurement, Procurement::Blocked);
        assert_eq!(
            r.lines[0].offers[0].freshness,
            Freshness::Stale { age_s: 7200 }
        );

        let unstated = Src("s", vec![rec("s", "Maker", "P1", None, 60)]);
        let r = report(&p, &[&unstated], &none, NOW);
        assert_eq!(r.lines[0].inventory, InventoryState::StockNotStated);
        assert_eq!(r.lines[0].procurement, Procurement::Blocked);

        let zero = Src("s", vec![rec("s", "Maker", "P1", Some(0), 60)]);
        assert_eq!(
            report(&p, &[&zero], &none, NOW).lines[0].inventory,
            InventoryState::OutOfStock
        );

        let short = Src("s", vec![rec("s", "Maker", "P1", Some(3), 60)]);
        assert_eq!(
            report(&p, &[&short], &none, NOW).lines[0].inventory,
            InventoryState::Short
        );

        let future = Src("s", vec![rec("s", "Maker", "P1", Some(1000), 0)]);
        let r = report(&p, &[&future], &none, NOW - 10);
        assert_eq!(r.lines[0].offers[0].freshness, Freshness::FutureDated);
        assert_eq!(r.lines[0].procurement, Procurement::Blocked);

        let empty = Src("s", vec![]);
        let r = report(&p, &[&empty], &none, NOW);
        assert_eq!(r.lines[0].inventory, InventoryState::NotFound);
        assert!(matches!(
            r.cost,
            Cost::Incomplete {
                lines_without_price: 1,
                ..
            }
        ));
    }

    #[test]
    fn a_part_without_identity_is_blocked() {
        let p = project(None, Some("P1"), 1);
        let s = Src("s", vec![rec("s", "Maker", "P1", Some(1000), 60)]);
        let r = report(&p, &[&s], &BTreeMap::new(), NOW);
        assert_eq!(r.lines[0].part, None);
        assert_eq!(r.lines[0].procurement, Procurement::Blocked);
        assert!(r.lines[0].reasons[0].contains("no part identity"));
    }

    #[test]
    fn a_covered_alternate_is_a_second_source_and_eol_is_at_risk() {
        let p = project(Some("Maker"), Some("P1"), 1);
        let comp = p.library.keys().next().unwrap().clone();
        let mut main = rec("s", "Maker", "P1", Some(100), 60);
        let alt = rec("s", "Other", "P9", Some(100), 60);
        let s = Src("s", vec![main.clone(), alt]);
        let alts = BTreeMap::from([(comp, vec![PartKey::new("Other", "P9").unwrap()])]);
        let r = report(&p, &[&s], &alts, NOW);
        assert!(r.lines[0].second_source);
        assert_eq!(r.lines[0].procurement, Procurement::Ready);
        assert_eq!(r.lines[0].alternates[0].inventory, InventoryState::Covered);

        main.lifecycle = Some("NRND".into());
        let s = Src("s", vec![main]);
        let r = report(&p, &[&s], &BTreeMap::new(), NOW);
        assert!(r.lines[0].lifecycle_risk);
        assert_eq!(r.lines[0].procurement, Procurement::AtRisk);
    }
}

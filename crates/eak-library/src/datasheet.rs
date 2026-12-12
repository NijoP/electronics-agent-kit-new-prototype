//! Datasheet ingestion (M5.4): parameter-table rows read from a datasheet's extracted text into
//! [`DatasheetValue`]s, each with its page, section, line, the row text and a confidence.
//!
//! Input is text the user extracted from the document (for example with a layout-preserving PDF
//! text tool); a form feed (`\x0c`) starts a new page. PDFs themselves are not parsed. Rows are
//! read only inside a recognised section (absolute maximum ratings, recommended operating
//! conditions, electrical characteristics, thermal information) so every value has a limit class;
//! the MIN/TYP/MAX header of the section says which statistic a number is, by column position.
//!
//! Nothing is guessed: a row whose statistic, unit or class cannot be told is listed in
//! `skipped` with the reason, not turned into a value. Every value is `ExtractedAuto`, so
//! [`DatasheetValue::is_design_grade_limit`] stays false until a person verifies it against the
//! cited page. Confidence says how the row was read, not whether the number is right.

use eak_core::datasheet::{
    DatasheetSource, DatasheetValue, Extraction, LimitClass, PartScope, Statistic,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Largest text accepted, bytes.
pub const MAX_TEXT_BYTES: usize = 8 * 1024 * 1024;
/// Most skipped rows listed; the rest are counted.
pub const MAX_SKIPPED: usize = 200;

pub const LIMITATIONS: &[&str] = &[
    "reads extracted text only; PDFs, images and scanned pages are not parsed",
    "only rows inside a recognised section heading are read; tables under other headings are not",
    "the statistic comes from the MIN/TYP/MAX header column a number sits under; text extraction that does not keep the layout makes rows ambiguous, and they are skipped",
    "conditions are the row's text cells as written; footnotes and conditions stated in a table title are not attached",
    "every value is extracted automatically and unverified; none is a design-grade limit until a person checks it against the cited page",
];

/// What the document is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentMeta {
    pub manufacturer: String,
    #[serde(default)]
    pub mpn: Option<String>,
    #[serde(default)]
    pub revision: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfidenceLevel {
    /// Section, header column alignment, unit and parameter name are all clear.
    High,
    /// Read, but one step relied on a weaker cue (named in the reasons).
    Medium,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Confidence {
    pub level: ConfidenceLevel,
    /// The weaker cues, empty when `High`.
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExtractedValue {
    pub value: DatasheetValue,
    pub confidence: Confidence,
    /// 1-based line number in the whole text.
    pub line: u32,
    /// The row as written.
    pub row: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkippedRow {
    pub page: u32,
    pub line: u32,
    pub row: String,
    pub why: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DatasheetExtraction {
    pub document_sha256: String,
    pub pages: u32,
    pub meta: DocumentMeta,
    pub values: Vec<ExtractedValue>,
    pub skipped: Vec<SkippedRow>,
    /// Skipped rows beyond [`MAX_SKIPPED`].
    pub skipped_not_listed: usize,
    /// Sections found, as `(page, heading)`.
    pub sections: Vec<(u32, String)>,
    pub limitations: Vec<String>,
}

/// One cell: text and its character span in the line.
#[derive(Debug, Clone)]
struct Cell {
    text: String,
    start: usize,
    end: usize,
}

impl Cell {
    fn centre(&self) -> f64 {
        (self.start + self.end) as f64 / 2.0
    }
}

/// Split on runs of two or more spaces, or any tab.
fn cells(line: &str) -> Vec<Cell> {
    split(line, true)
}

/// Split on any whitespace (for header words).
fn words(line: &str) -> Vec<Cell> {
    split(line, false)
}

fn split(line: &str, need_two: bool) -> Vec<Cell> {
    let chars: Vec<char> = line.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let start = i;
        let mut end = i;
        while i < chars.len() {
            if chars[i] == '\t' {
                break;
            }
            if chars[i].is_whitespace() {
                let gap_two = chars.get(i + 1).is_some_and(|c| c.is_whitespace());
                if !need_two || gap_two {
                    break;
                }
            } else {
                end = i + 1;
            }
            i += 1;
        }
        out.push(Cell {
            text: chars[start..end].iter().collect(),
            start,
            end,
        });
    }
    out
}

/// A number as datasheets write it (Unicode minus or en dash as the sign, leading `+`).
fn number(s: &str) -> Option<f64> {
    let t = s.trim();
    let t = t
        .strip_prefix('\u{2212}')
        .or_else(|| t.strip_prefix('\u{2013}'))
        .map(|r| format!("-{r}"))
        .unwrap_or_else(|| t.to_string());
    let t = t.strip_prefix('+').unwrap_or(&t);
    if t.is_empty() || t.chars().any(|c| c.is_alphabetic() && c != 'e' && c != 'E') {
        return None;
    }
    t.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// `a to b` / `a ~ b` written in one cell.
fn range(s: &str) -> Option<(f64, f64)> {
    for sep in [" to ", "~", "..."] {
        if let Some((a, b)) = s.split_once(sep) {
            if let (Some(a), Some(b)) = (number(a), number(b)) {
                return Some((a, b));
            }
        }
    }
    None
}

const UNIT_BASES: &[&str] = &[
    "V", "A", "W", "Ω", "ohm", "Ohm", "Hz", "F", "H", "s", "°C", "℃", "K", "%", "dB", "dBm", "ppm",
];

/// Whether `s` is a unit as tables write them (SI prefix + base, or `base/base`).
fn is_unit(s: &str) -> bool {
    let s = s.trim();
    if s.is_empty() || s.len() > 12 {
        return false;
    }
    if let Some((a, b)) = s.split_once('/') {
        return is_unit(a) && (is_unit(b) || matches!(b, "√Hz" | "rtHz"));
    }
    if UNIT_BASES.contains(&s) {
        return true;
    }
    let mut it = s.chars();
    let Some(p) = it.next() else { return false };
    let rest: String = it.collect();
    matches!(p, 'p' | 'n' | 'u' | 'µ' | 'μ' | 'm' | 'k' | 'M' | 'G')
        && UNIT_BASES.contains(&rest.as_str())
}

fn section_of(line: &str) -> Option<LimitClass> {
    let l = line.to_ascii_lowercase();
    if l.contains("absolute maximum") {
        Some(LimitClass::AbsoluteMaximum)
    } else if l.contains("recommended operating") {
        Some(LimitClass::RecommendedOperating)
    } else if l.contains("electrical characteristics")
        || l.contains("thermal information")
        || l.contains("thermal characteristics")
    {
        Some(LimitClass::Characteristic)
    } else {
        None
    }
}

/// Header columns `(statistic, centre)`, when the line is a MIN/TYP/MAX header.
fn header_of(line: &str) -> Option<Vec<(Statistic, f64)>> {
    let mut cols = Vec::new();
    let mut unit = false;
    for w in words(line) {
        let t = w.text.to_ascii_uppercase();
        let t = t.trim_matches(|c: char| !c.is_ascii_alphabetic());
        match t {
            "MIN" | "MINIMUM" => cols.push((Statistic::Min, w.centre())),
            "TYP" | "TYPICAL" | "NOM" => cols.push((Statistic::Typ, w.centre())),
            "MAX" | "MAXIMUM" => cols.push((Statistic::Max, w.centre())),
            "UNIT" | "UNITS" => unit = true,
            _ => {}
        }
    }
    (cols.len() >= 2 || (cols.len() == 1 && unit)).then_some(cols)
}

/// A symbol cell: short, no spaces, starts with a letter, not a unit.
fn is_symbol(s: &str) -> bool {
    let s = s.trim();
    !s.is_empty()
        && s.len() <= 10
        && !s.contains(' ')
        && s.chars().next().is_some_and(char::is_alphabetic)
        && !is_unit(s)
        && number(s).is_none()
}

struct State {
    class: Option<LimitClass>,
    heading: Option<String>,
    header: Option<Vec<(Statistic, f64)>>,
    last_parameter: Option<String>,
    /// Column where the last named parameter started.
    param_col: Option<usize>,
}

impl State {
    fn section(class: Option<LimitClass>, heading: Option<String>) -> State {
        State {
            class,
            heading,
            header: None,
            last_parameter: None,
            param_col: None,
        }
    }
}

enum Row {
    /// Not a table row: no number in it.
    NotTabular,
    Skip(String),
    Values {
        vals: Vec<(Option<Statistic>, f64)>,
        parameter: String,
        /// Set when the row named its own parameter (not a continuation row).
        param_col: Option<usize>,
        unit: String,
        conditions: String,
        reasons: Vec<String>,
    },
}

/// How far (characters) a number may sit from its header column and still count as under it.
const ALIGN_TOLERANCE: f64 = 8.0;

fn read_row(line: &str, st: &State) -> Row {
    let cs = cells(line);
    let numeric: Vec<usize> = cs
        .iter()
        .enumerate()
        .filter(|(_, c)| number(&c.text).is_some() || range(&c.text).is_some())
        .map(|(i, _)| i)
        .collect();
    if numeric.is_empty() || cs.len() < 2 {
        return Row::NotTabular;
    }
    let Some(class) = st.class else {
        return Row::Skip("outside a recognised section, so the limit class is unknown".into());
    };
    let last = &cs[cs.len() - 1];
    if !is_unit(&last.text) {
        return Row::Skip(format!(
            "the last cell {:?} is not a recognised unit",
            last.text
        ));
    }
    let unit = last.text.trim().to_string();
    let mut reasons = Vec::new();
    let first_numeric = numeric[0];
    // A continuation row repeats no parameter name: it starts with a number, or is indented
    // past the column where the last parameter name started.
    let continuation = first_numeric == 0
        || (st.last_parameter.is_some() && st.param_col.is_some_and(|c| cs[0].start > c + 2));
    let text: Vec<String> = cs[..first_numeric]
        .iter()
        .map(|c| c.text.trim().to_string())
        .collect();
    let (parameter, param_col, text_cells) = if continuation {
        match &st.last_parameter {
            Some(p) => {
                reasons.push("parameter name carried from the row above".to_string());
                (p.clone(), None, text)
            }
            None => return Row::Skip("row has no parameter name".into()),
        }
    } else {
        let mut rest = text;
        let mut name = rest.remove(0);
        if rest.first().is_some_and(|s| is_symbol(s)) {
            name = format!("{name} ({})", rest.remove(0));
        }
        (name, Some(cs[0].start), rest)
    };
    if numeric.windows(2).any(|w| w[1] - w[0] != 1) || numeric[numeric.len() - 1] + 2 != cs.len() {
        return Row::Skip("numbers are interleaved with text cells; columns are ambiguous".into());
    }
    let conditions = text_cells.join("; ");
    let nums: Vec<&Cell> = numeric.iter().map(|i| &cs[*i]).collect();
    let values = |vals: Vec<(Option<Statistic>, f64)>, reasons: Vec<String>| Row::Values {
        vals,
        parameter: parameter.clone(),
        param_col,
        unit: unit.clone(),
        conditions: conditions.clone(),
        reasons,
    };
    // A single "a to b" cell is min and max.
    if nums.len() == 1 {
        if let Some((a, b)) = range(&nums[0].text) {
            reasons.push("range written as one cell, read as min and max".into());
            return values(
                vec![(Some(Statistic::Min), a), (Some(Statistic::Max), b)],
                reasons,
            );
        }
    }
    if nums.iter().any(|c| number(&c.text).is_none()) {
        return Row::Skip("a range cell among other numbers; columns are ambiguous".into());
    }
    let vals: Vec<f64> = nums.iter().filter_map(|c| number(&c.text)).collect();
    let Some(cols) = &st.header else {
        if class == LimitClass::AbsoluteMaximum && vals.len() == 1 {
            reasons.push("no MIN/TYP/MAX header; a single absolute-maximum value".into());
            return values(vec![(None, vals[0])], reasons);
        }
        return Row::Skip(
            "no MIN/TYP/MAX header in this section, so the statistic is unknown".into(),
        );
    };
    let mut out: Vec<(Option<Statistic>, f64)> = Vec::new();
    let mut by_position = true;
    for (c, v) in nums.iter().zip(&vals) {
        let best = cols.iter().min_by(|a, b| {
            (a.1 - c.centre())
                .abs()
                .total_cmp(&(b.1 - c.centre()).abs())
        });
        match best {
            Some((s, x)) if (x - c.centre()).abs() <= ALIGN_TOLERANCE => {
                if out.iter().any(|(o, _)| *o == Some(*s)) {
                    by_position = false;
                    break;
                }
                out.push((Some(*s), *v));
            }
            _ => {
                by_position = false;
                break;
            }
        }
    }
    if by_position {
        return values(out, reasons);
    }
    if vals.len() == cols.len() {
        reasons.push(
            "numbers do not sit under the header columns; assigned in header order because every column has one".into(),
        );
        let out = cols
            .iter()
            .zip(&vals)
            .map(|((s, _), v)| (Some(*s), *v))
            .collect();
        return values(out, reasons);
    }
    Row::Skip(format!(
        "{} numbers for {} header columns and they do not sit under them",
        vals.len(),
        cols.len()
    ))
}

/// Read every parameter-table row of `text` (see the module documentation).
pub fn extract(text: &str, meta: &DocumentMeta) -> Result<DatasheetExtraction, String> {
    if text.len() > MAX_TEXT_BYTES {
        return Err(format!("text is larger than {MAX_TEXT_BYTES} bytes"));
    }
    if meta.manufacturer.trim().is_empty() {
        return Err("manufacturer is required".into());
    }
    let sha = format!("{:x}", Sha256::digest(text.as_bytes()));
    let mut out = DatasheetExtraction {
        document_sha256: sha.clone(),
        pages: 0,
        meta: meta.clone(),
        values: Vec::new(),
        skipped: Vec::new(),
        skipped_not_listed: 0,
        sections: Vec::new(),
        limitations: LIMITATIONS.iter().map(|s| s.to_string()).collect(),
    };
    let mut st = State::section(None, None);
    let mut line_no: u32 = 0;
    for (pi, page) in text.split('\u{c}').enumerate() {
        let page_no = pi as u32 + 1;
        out.pages = page_no;
        for line in page.lines() {
            line_no += 1;
            if line.trim().is_empty() {
                continue;
            }
            if let Some(class) = section_of(line) {
                let cs = cells(line);
                let numbers = cs.iter().filter(|c| number(&c.text).is_some()).count();
                if numbers <= 1 && !cs.last().is_some_and(|c| is_unit(&c.text)) {
                    let heading = line.trim().to_string();
                    out.sections.push((page_no, heading.clone()));
                    st = State::section(Some(class), Some(heading));
                    continue;
                }
            }
            if st.class.is_some() {
                if let Some(h) = header_of(line) {
                    st.header = Some(h);
                    continue;
                }
            }
            match read_row(line, &st) {
                Row::NotTabular => {}
                Row::Skip(why) => {
                    if out.skipped.len() < MAX_SKIPPED {
                        out.skipped.push(SkippedRow {
                            page: page_no,
                            line: line_no,
                            row: line.trim().to_string(),
                            why,
                        });
                    } else {
                        out.skipped_not_listed += 1;
                    }
                }
                Row::Values {
                    vals,
                    parameter,
                    param_col,
                    unit,
                    conditions,
                    reasons,
                } => {
                    st.last_parameter = Some(parameter.clone());
                    if param_col.is_some() {
                        st.param_col = param_col;
                    }
                    let Some(class) = st.class else { continue };
                    let confidence = Confidence {
                        level: if reasons.is_empty() {
                            ConfidenceLevel::High
                        } else {
                            ConfidenceLevel::Medium
                        },
                        reasons,
                    };
                    for (statistic, v) in vals {
                        out.values.push(ExtractedValue {
                            value: DatasheetValue {
                                parameter: parameter.clone(),
                                class,
                                statistic,
                                value: v,
                                unit: unit.clone(),
                                conditions: conditions.clone(),
                                scope: PartScope {
                                    mpn: meta.mpn.clone(),
                                    package: None,
                                },
                                source: DatasheetSource {
                                    manufacturer: meta.manufacturer.trim().to_string(),
                                    document_sha256: sha.clone(),
                                    document_revision: meta.revision.clone(),
                                    page: Some(page_no),
                                    section: st.heading.clone(),
                                    table: None,
                                },
                                extraction: Extraction::ExtractedAuto,
                            },
                            confidence: confidence.clone(),
                            line: line_no,
                            row: line.trim().to_string(),
                        });
                    }
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta() -> DocumentMeta {
        DocumentMeta {
            manufacturer: "Example Semi".into(),
            mpn: Some("EX1234".into()),
            revision: Some("Rev. B".into()),
        }
    }

    /// A row with each text starting at its column, as layout-preserving extraction writes it.
    fn at(parts: &[(usize, &str)]) -> String {
        let mut s = String::new();
        for (col, t) in parts {
            while s.chars().count() < *col {
                s.push(' ');
            }
            if !s.is_empty() && !s.ends_with("  ") {
                s.push_str("  ");
            }
            s.push_str(t);
        }
        s
    }

    /// A synthetic datasheet written for this test (not taken from any real document).
    fn sample() -> String {
        [
            "EX1234 300-mA low-dropout regulator".to_string(),
            at(&[(0, "Supply range (summary)"), (40, "2.5 to 5.5"), (70, "V")]),
            "\u{c}6.1  Absolute Maximum Ratings".to_string(),
            at(&[(40, "MIN"), (60, "MAX"), (70, "UNIT")]),
            at(&[
                (0, "Input voltage"),
                (24, "VIN"),
                (40, "\u{2212}0.3"),
                (60, "6.5"),
                (70, "V"),
            ]),
            at(&[
                (0, "Junction temperature"),
                (24, "TJ"),
                (60, "150"),
                (70, "°C"),
            ]),
            at(&[(0, "Output current"), (40, "0.1 to 0.4"), (70, "A")]),
            "\u{c}6.3  Recommended Operating Conditions".to_string(),
            at(&[(40, "MIN"), (50, "NOM"), (60, "MAX"), (70, "UNIT")]),
            at(&[
                (0, "Input voltage"),
                (24, "VIN"),
                (40, "2.5"),
                (60, "5.5"),
                (70, "V"),
            ]),
            "6.5  Electrical Characteristics".to_string(),
            at(&[
                (0, "PARAMETER"),
                (24, "TEST CONDITIONS"),
                (40, "MIN"),
                (50, "TYP"),
                (60, "MAX"),
                (70, "UNIT"),
            ]),
            at(&[
                (0, "Quiescent current"),
                (24, "IOUT = 0 mA"),
                (50, "55"),
                (60, "90"),
                (70, "µA"),
            ]),
            at(&[(24, "IOUT = 300 mA"), (50, "250"), (60, "400"), (70, "µA")]),
            at(&[
                (0, "Dropout voltage"),
                (24, "IOUT = 300 mA"),
                (40, "150"),
                (50, "see note"),
                (60, "300"),
                (70, "mV"),
            ]),
            at(&[
                (0, "Line regulation"),
                (24, "VIN = 2.5 V to 5.5 V"),
                (50, "0.02"),
                (70, "%/V"),
            ]),
            at(&[
                (0, "Mystery value"),
                (40, "1"),
                (50, "2"),
                (60, "3"),
                (70, "bogus"),
            ]),
        ]
        .join("\n")
    }

    #[test]
    fn rows_become_values_with_page_section_statistic_and_conditions() {
        let x = extract(&sample(), &meta()).unwrap();
        assert_eq!(x.pages, 3);
        assert_eq!(x.sections.len(), 3, "{:?}", x.sections);
        let find = |p: &str, s: Option<Statistic>| {
            x.values
                .iter()
                .filter(|v| v.value.parameter.starts_with(p) && v.value.statistic == s)
                .collect::<Vec<_>>()
        };
        let vin = find("Input voltage", Some(Statistic::Max));
        assert_eq!(vin.len(), 2, "{:?}", x.skipped);
        assert_eq!(vin[0].value.class, LimitClass::AbsoluteMaximum);
        assert_eq!(vin[0].value.value, 6.5);
        assert_eq!(vin[0].value.parameter, "Input voltage (VIN)");
        assert_eq!(vin[0].value.source.page, Some(2));
        assert_eq!(vin[0].confidence.level, ConfidenceLevel::High);
        assert!(!vin[0].value.is_design_grade_limit(), "unverified");
        assert_eq!(
            find("Input voltage", Some(Statistic::Min))[0].value.value,
            -0.3
        );
        assert_eq!(vin[1].value.class, LimitClass::RecommendedOperating);
        assert_eq!(vin[1].value.value, 5.5);
        assert_eq!(vin[1].value.source.page, Some(3));

        let tj = find("Junction temperature", Some(Statistic::Max));
        assert_eq!(tj.len(), 1, "150 sits under MAX");
        assert_eq!(tj[0].value.unit, "°C");

        let io = find("Output current", Some(Statistic::Min));
        assert_eq!(io[0].value.value, 0.1);
        assert_eq!(io[0].confidence.level, ConfidenceLevel::Medium);

        let iq = find("Quiescent current", Some(Statistic::Typ));
        assert_eq!(iq.len(), 2, "the continuation row carries the name");
        assert_eq!(iq[0].value.value, 55.0);
        assert_eq!(iq[0].value.conditions, "IOUT = 0 mA");
        assert_eq!(iq[1].value.value, 250.0);
        assert_eq!(iq[1].value.conditions, "IOUT = 300 mA");
        assert_eq!(iq[1].confidence.level, ConfidenceLevel::Medium);
        assert_eq!(
            iq[0].value.source.section.as_deref(),
            Some("6.5  Electrical Characteristics")
        );
        assert_eq!(
            find("Line regulation", Some(Statistic::Typ))[0].value.unit,
            "%/V"
        );
        assert!(x
            .values
            .iter()
            .all(|v| v.value.extraction == Extraction::ExtractedAuto));
        assert!(x
            .values
            .iter()
            .all(|v| v.value.source.document_sha256 == x.document_sha256));
    }

    #[test]
    fn unreadable_rows_are_skipped_with_the_reason_never_guessed() {
        let x = extract(&sample(), &meta()).unwrap();
        let why = |frag: &str| {
            x.skipped
                .iter()
                .find(|s| s.row.contains(frag))
                .map(|s| s.why.clone())
                .unwrap_or_default()
        };
        assert!(why("Supply range").contains("outside a recognised section"));
        assert!(why("Mystery").contains("not a recognised unit"));
        assert!(why("Dropout").contains("interleaved"), "{}", why("Dropout"));
        assert!(!x
            .values
            .iter()
            .any(|v| v.value.parameter.starts_with("Dropout")));
        assert!(!x
            .values
            .iter()
            .any(|v| v.value.parameter.starts_with("Mystery")));
    }

    #[test]
    fn helpers_read_datasheet_notation() {
        assert_eq!(number("\u{2212}0.3"), Some(-0.3));
        assert_eq!(number("\u{2013}40"), Some(-40.0));
        assert_eq!(number("+5"), Some(5.0));
        assert_eq!(number("1e-3"), Some(0.001));
        assert_eq!(number("5 V"), None);
        assert_eq!(number("VIN"), None);
        assert_eq!(range("-40 to 125"), Some((-40.0, 125.0)));
        for u in [
            "V", "mV", "µA", "uA", "kΩ", "°C", "%", "%/V", "°C/W", "MHz", "nF",
        ] {
            assert!(is_unit(u), "{u}");
        }
        for u in ["bogus", "VIN", "Vx", ""] {
            assert!(!is_unit(u), "{u}");
        }
        let c = cells("Input voltage   VIN  -0.3\t6");
        let t: Vec<&str> = c.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(t, ["Input voltage", "VIN", "-0.3", "6"]);
    }

    #[test]
    fn a_missing_manufacturer_or_oversized_text_is_refused() {
        let mut m = meta();
        m.manufacturer = " ".into();
        assert!(extract(&sample(), &m).is_err());
        let big = "x".repeat(MAX_TEXT_BYTES + 1);
        assert!(extract(&big, &meta()).is_err());
    }
}

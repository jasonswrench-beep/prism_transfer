//! Prism Statistics projects, .pstat, by the published format PSTAT-1: an archive with one entry, `project.json`.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value as J};
use std::io::Write;
use transfer_model::names::NameRule;
use transfer_model::prep::{Prep, Unit};
use transfer_model::*;

const FORMAT: &str = "PrismStatistics project";

#[derive(Deserialize)]
struct Project {
    version: J,
    #[serde(default)]
    app_version: String,
    dataset: PData,
    #[serde(default)]
    operations: Vec<J>,
    #[serde(default)]
    results: Vec<J>,
    #[serde(default)]
    report: J,
    #[serde(default)]
    data_settings: J,
    #[serde(default)]
    profile: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct PData {
    name: String,
    variables: Vec<PVar>,
    columns: Vec<PCol>,
    next_id: u64,
}

#[derive(Serialize, Deserialize)]
struct PVar {
    id: u64,
    name: String,
    label: String,
    measure: String,
    value_labels: Vec<PLabel>,
    missing_values: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    missing_ranges: Vec<(f64, f64)>,
}

#[derive(Serialize, Deserialize)]
struct PLabel {
    value: f64,
    label: String,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", content = "values", rename_all = "lowercase")]
enum PCol {
    Numeric(Vec<Option<f64>>),
    Text(Vec<Option<String>>),
}

/// Whether a parsed `project.json` belongs to this format.
pub fn is_pstat(b: &[u8]) -> bool {
    #[derive(Deserialize)]
    struct Head {
        format: String,
    }
    serde_json::from_slice::<Head>(b).is_ok_and(|h| h.format == FORMAT)
}

pub fn read(b: &[u8], _: &ReadOptions) -> Result<Dataset> {
    let mut zip = crate::guard_zip(b)?;
    let json = crate::unzip(&mut zip, "project.json")?.ok_or_else(|| Error::damaged("This is not a Prism Statistics project, or it is damaged."))?;
    if !is_pstat(&json) {
        return Err(Error::damaged("This is not a Prism Statistics project, or it is damaged."));
    }
    let bad = || Error::damaged("This Prism Statistics project is damaged. Open it in Prism Statistics and save it again.");
    #[derive(Deserialize)]
    struct Version {
        version: J,
    }
    if serde_json::from_slice::<Version>(&json).map_err(|_| bad())?.version.as_f64().is_some_and(|v| v > 1.0) {
        return Err(Error::unsupported("This project was saved by a newer Prism Statistics than this program knows. Look for a newer Prism Transfer."));
    }
    let p: Project = serde_json::from_slice(&json).map_err(|_| bad())?;
    if p.version.as_u64().is_none() || p.app_version.is_empty() || p.dataset.variables.len() != p.dataset.columns.len() {
        return Err(bad());
    }
    let len = |c: &PCol| match c {
        PCol::Numeric(v) => v.len(),
        PCol::Text(v) => v.len(),
    };
    let n = p.dataset.columns.first().map_or(0, len);
    if p.dataset.columns.iter().any(|c| len(c) != n) {
        return Err(bad());
    }
    let mut ds = Dataset { name: p.dataset.name, n_rows: n, ..Default::default() };
    let mut extra_ranges = 0;
    for (v, c) in p.dataset.variables.into_iter().zip(p.dataset.columns) {
        let mut out = Variable::new(&v.name, if matches!(c, PCol::Text(_)) { VarType::Text } else { VarType::Number });
        out.label = v.label;
        out.level = Level::from_word(&v.measure);
        let text = out.var_type == VarType::Text;
        let value = |x: f64| if text { Scalar::Text(fmt_num(x)) } else { Scalar::Num(x) };
        out.value_labels = v.value_labels.into_iter().map(|l| ValueLabel { value: value(l.value), label: l.label }).collect();
        out.missing.codes = v.missing_values.into_iter().map(value).collect();
        if !text {
            extra_ranges += v.missing_ranges.len().saturating_sub(1);
            out.missing.range = v.missing_ranges.first().map(|(a, b)| (if *a == f64::MIN { f64::NEG_INFINITY } else { *a }, if *b == f64::MAX { f64::INFINITY } else { *b }));
        }
        ds.columns.push(Column::new(
            out,
            match c {
                PCol::Numeric(v) => ColumnData::Num(v.into_iter().map(|x| x.unwrap_or(f64::NAN)).collect()),
                PCol::Text(v) => ColumnData::Text(v),
            },
        ));
    }
    if extra_ranges > 0 {
        ds.notes.push(Finding::lost_all(Topic::Missing, "Second and later ranges of missing codes in one variable. The values stay as ordinary values", extra_ranges));
    }
    if !p.results.is_empty() {
        ds.notes.push(Finding::lost_all(Topic::Other, "Saved analyses. Only the data are carried", p.results.len()));
    }
    if !p.operations.is_empty() {
        ds.notes.push(Finding::lost_all(Topic::Other, "The record of steps taken in Prism Statistics", p.operations.len()));
    }
    if !p.report.is_null() || !p.data_settings.is_null() {
        ds.notes.push(Finding::lost_all(Topic::Other, "Report layout, and settings that select, split or weight cases. Every case is kept", 1));
    }
    if p.profile.is_some() && zip.len() > 1 {
        ds.notes.push(Finding::lost_all(Topic::Other, "Extra records from the program that made this project. The data table itself is carried", zip.len() - 1));
    }
    Ok(ds)
}

const NAMES: NameRule = NameRule { max_chars: 64, max_bytes: 256, first: char::is_alphabetic, rest: |c| c.is_alphanumeric() || c == '_', reserved: |_| false, ignore_case: true };

pub fn prepare(ds: &Dataset, o: &WriteOptions) -> Prep {
    let mut p = Prep::new(ds, "Prism Statistics", o.choices);
    p.list_extras(false);
    p.names(&NAMES);
    p.numbers(f64::MAX);
    p.empty_date_codes();
    // A date has no place for a letter.
    let mut lost = 0;
    for c in p.ds.columns.iter_mut().filter(|c| c.var.var_type.is_time()) {
        lost += c.reasons.len().max(c.var.reason_labels.len());
        c.reasons.clear();
        c.var.reason_labels.clear();
    }
    if lost > 0 {
        p.findings.push(Finding::lost_all(Topic::Missing, "Why dates are missing (letters such as .a): dates are text in Prism Statistics", lost));
    }
    p.drop_date_labels(false);
    p.dates_to_text(|_| true);
    p.text_labels();
    p.letters_to_codes(false);
    p.file_label(0, Unit::Chars);
    let mut codes = 0;
    for c in &mut p.ds.columns {
        let text = c.is_text();
        c.var.level.get_or_insert(if text { Level::Nominal } else { Level::Scale });
        if text {
            codes += c.var.missing.codes.len();
            c.var.missing = Missing::default();
        }
        c.var.value_labels.retain(|l| l.value.num().is_some_and(f64::is_finite));
    }
    if codes > 0 {
        p.findings.push(Finding::lost_all(Topic::Missing, "Missing codes declared for text: they stay in the data as ordinary text", codes));
    }
    p
}

pub fn write(ds: &Dataset, source: &str, notes: &[Finding], o: &WriteOptions) -> Result<Vec<u8>> {
    let mut data = PData { name: o.stem.clone(), variables: Vec::new(), columns: Vec::new(), next_id: ds.columns.len() as u64 + 1 };
    for (k, c) in ds.columns.iter().enumerate() {
        o.ctl.check()?;
        let v = &c.var;
        data.variables.push(PVar {
            id: k as u64 + 1,
            name: v.name.clone(),
            label: v.label.clone(),
            measure: v.level.unwrap_or(Level::Scale).word().into(),
            value_labels: v.value_labels.iter().filter_map(|l| Some(PLabel { value: l.value.num()?, label: l.label.clone() })).collect(),
            missing_values: v.missing.codes.iter().filter_map(Scalar::num).collect(),
            missing_ranges: v.missing.range.iter().map(|(a, b)| (a.max(f64::MIN), b.min(f64::MAX))).collect(),
        });
        data.columns.push(match &c.data {
            ColumnData::Num(v) => PCol::Numeric(v.iter().map(|x| (!x.is_nan()).then_some(*x)).collect()),
            ColumnData::Text(v) => PCol::Text(v.clone()),
        });
    }
    let renamed: Vec<(&str, &str)> = ds.columns.iter().filter(|c| c.var.original_name != c.var.name).map(|c| (c.var.original_name.as_str(), c.var.name.as_str())).collect();
    let lines: Vec<String> = notes.iter().filter(|f| f.kind != Kind::Kept && f.topic != Topic::Names).map(|f| format!("{}{}.", f.subject.as_ref().map_or_else(String::new, |s| format!("{s}: ")), f.what)).collect();
    // The members in this order, written by hand so the data are not held twice.
    let mut j = format!("{{\"format\":\"{FORMAT}\",\"version\":1,\"app_version\":\"Prism Transfer {}\",\"dataset\":", env!("CARGO_PKG_VERSION")).into_bytes();
    let fail = |_| Error::unsupported("These data cannot be written as a Prism Statistics project.");
    serde_json::to_writer(&mut j, &data).map_err(fail)?;
    let report = json!({ "file_name": source, "report": { "rows": ds.n_rows, "variables": ds.columns.len(), "renamed": renamed, "short_rows": 0, "notes": lines } });
    j.extend_from_slice(format!(",\"source\":{report},\"operations\":[],\"results\":[]}}").as_bytes());
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let io = |e: std::io::Error| Error::io("The project could not be written", e);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(j.len() > u32::MAX as usize);
    z.start_file("project.json", opts).map_err(|e| io(e.into()))?;
    z.write_all(&j).map_err(io)?;
    Ok(z.finish().map_err(|e| io(e.into()))?.into_inner())
}

//! The dataset: columns with their dictionary entries.
//!
//! Dates are held as numbers in one unit whatever the file they came from: a `Date` in days since 1 January 1970, a
//! `DateTime` in seconds since then, and a `Time` in seconds. Value labels and missing codes of such a variable are in
//! the same unit.

use crate::finding::Finding;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Scalar {
    Num(f64),
    Text(String),
}

impl Scalar {
    pub fn num(&self) -> Option<f64> {
        if let Scalar::Num(x) = self { Some(*x) } else { None }
    }
    pub fn text(&self) -> Option<&str> {
        if let Scalar::Text(t) = self { Some(t) } else { None }
    }
    pub fn display(&self) -> String {
        match self {
            Scalar::Num(x) => fmt_num(*x),
            Scalar::Text(t) => t.clone(),
        }
    }
}

/// The shortest decimal that reads back as exactly the stored number, with no exponent and no `.0`.
pub fn fmt_num(v: f64) -> String {
    if v == 0.0 {
        "0".into()
    } else if v.fract() == 0.0 && v.abs() < 9.0e15 {
        (v as i64).to_string()
    } else if v.is_infinite() {
        if v > 0.0 { "Inf".into() } else { "-Inf".into() }
    } else {
        v.to_string()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VarType {
    Number,
    Text,
    Date,
    DateTime,
    Time,
}

impl VarType {
    pub fn word(self) -> &'static str {
        match self {
            VarType::Number => "number",
            VarType::Text => "text",
            VarType::Date => "date",
            VarType::DateTime => "date and time",
            VarType::Time => "time",
        }
    }
    pub fn is_time(self) -> bool {
        matches!(self, VarType::Date | VarType::DateTime | VarType::Time)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Nominal,
    Ordinal,
    Scale,
}

impl Level {
    pub fn word(self) -> &'static str {
        match self {
            Level::Nominal => "nominal",
            Level::Ordinal => "ordinal",
            Level::Scale => "scale",
        }
    }
    pub fn from_word(s: &str) -> Option<Level> {
        match s.trim().to_ascii_lowercase().as_str() {
            "nominal" => Some(Level::Nominal),
            "ordinal" => Some(Level::Ordinal),
            "scale" => Some(Level::Scale),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ValueLabel {
    pub value: Scalar,
    pub label: String,
}

/// Declared missing values: codes that stay in the data, and at most one range (inclusive, ends may be infinite). The
/// meaning of a code is its value label.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Missing {
    pub codes: Vec<Scalar>,
    pub range: Option<(f64, f64)>,
}

impl Missing {
    pub fn is_empty(&self) -> bool {
        self.codes.is_empty() && self.range.is_none()
    }
    pub fn declares(&self, x: f64) -> bool {
        self.range.is_some_and(|(lo, hi)| x >= lo && x <= hi) || self.codes.iter().any(|c| c.num() == Some(x))
    }
}

/// What one format knows and the model does not. A writer of the same format puts it back; others ignore it, and
/// [`crate::prep::list_extras`] lists what matters.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Extras {
    /// Decimals to show, shared by the formats that have the idea.
    pub decimals: Option<u8>,
    /// An SPSS print format: type, width, decimals.
    pub spss_format: Option<(u8, u8, u8)>,
    pub stata_format: Option<String>,
    /// Stata characteristics and notes, by name.
    pub stata_chars: Vec<(String, String)>,
    pub sas_format: Option<String>,
    pub sas_informat: Option<String>,
    /// The letter each declared code had in the Stata file it came from.
    pub letters: Vec<(char, f64)>,
    /// The variable was an R factor.
    pub r_factor: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Variable {
    pub name: String,
    /// The name in the source file.
    pub original_name: String,
    pub label: String,
    pub var_type: VarType,
    /// `None` when the source does not say.
    pub level: Option<Level>,
    pub value_labels: Vec<ValueLabel>,
    pub missing: Missing,
    /// Labels of missing reasons: `a` for a Stata or SAS `.a`, `_` for the SAS `._`.
    pub reason_labels: BTreeMap<char, String>,
    pub extras: Extras,
}

impl Variable {
    pub fn new(name: &str, var_type: VarType) -> Self {
        Variable {
            name: name.into(),
            original_name: name.into(),
            label: String::new(),
            var_type,
            level: None,
            value_labels: Vec::new(),
            missing: Missing::default(),
            reason_labels: BTreeMap::new(),
            extras: Extras::default(),
        }
    }
    pub fn label_of(&self, v: &Scalar) -> Option<&str> {
        self.value_labels.iter().find(|l| l.value == *v).map(|l| l.label.as_str())
    }
}

/// Why a cell is missing, by row: the letter of a Stata or SAS extended missing value.
pub type Reasons = BTreeMap<u32, char>;

#[derive(Debug, Clone, PartialEq)]
pub enum ColumnData {
    /// `NaN` is system missing.
    Num(Vec<f64>),
    Text(Vec<Option<String>>),
}

impl ColumnData {
    pub fn len(&self) -> usize {
        match self {
            ColumnData::Num(v) => v.len(),
            ColumnData::Text(v) => v.len(),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    pub var: Variable,
    pub data: ColumnData,
    pub reasons: Reasons,
}

impl Column {
    pub fn new(var: Variable, data: ColumnData) -> Self {
        Column { var, data, reasons: Reasons::new() }
    }
    pub fn num(name: &str, v: Vec<f64>) -> Self {
        Self::new(Variable::new(name, VarType::Number), ColumnData::Num(v))
    }
    pub fn text(name: &str, v: Vec<Option<String>>) -> Self {
        Self::new(Variable::new(name, VarType::Text), ColumnData::Text(v))
    }
    pub fn nums(&self) -> Option<&[f64]> {
        if let ColumnData::Num(v) = &self.data { Some(v) } else { None }
    }
    pub fn texts(&self) -> Option<&[Option<String>]> {
        if let ColumnData::Text(v) = &self.data { Some(v) } else { None }
    }
    pub fn is_text(&self) -> bool {
        matches!(self.data, ColumnData::Text(_))
    }
    /// A cell as text for a preview or a delimited file. `None` is an empty cell.
    pub fn cell(&self, row: usize) -> Option<String> {
        match &self.data {
            ColumnData::Num(v) => {
                let x = v[row];
                if x.is_nan() { None } else { Some(crate::dates::show(self.var.var_type, x)) }
            }
            ColumnData::Text(v) => v[row].clone(),
        }
    }
    pub fn keep_rows(&mut self, rows: &[usize]) {
        match &mut self.data {
            ColumnData::Num(v) => *v = rows.iter().map(|&r| v[r]).collect(),
            ColumnData::Text(v) => *v = rows.iter().map(|&r| v[r].take()).collect(),
        }
        if !self.reasons.is_empty() {
            self.reasons = rows.iter().enumerate().filter_map(|(new, old)| self.reasons.get(&(*old as u32)).map(|c| (new as u32, *c))).collect();
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Dataset {
    pub name: String,
    pub label: String,
    pub n_rows: usize,
    pub columns: Vec<Column>,
    /// Characteristics and notes of a whole Stata file.
    pub stata_chars: Vec<(String, String)>,
    /// What the reader could not carry into the model, or read differently.
    pub notes: Vec<Finding>,
}

impl Dataset {
    pub fn new(name: &str, columns: Vec<Column>) -> Self {
        let n_rows = columns.first().map_or(0, |c| c.data.len());
        Dataset { name: name.into(), n_rows, columns, ..Default::default() }
    }
    pub fn col(&self, name: &str) -> Option<&Column> {
        self.columns.iter().find(|c| c.var.name == name)
    }
    pub fn keep_rows(&mut self, rows: &[usize]) {
        for c in &mut self.columns {
            c.keep_rows(rows);
        }
        self.n_rows = rows.len();
    }
}

//! What delimited files and workbooks share: header rows above the data, working out the type of a column, and the
//! list of labels that goes in a file or sheet beside the data.

use std::collections::{HashMap, HashSet};
use transfer_model::finding::plural;
use transfer_model::*;

/// The first row of the labels list. A file or sheet with exactly this row is read back.
pub const LABEL_HEAD: [&str; 4] = ["variable", "kind", "value", "label"];

/// Whether the values alone would not tell a reader what kind of variable this is: a column with nothing in it, text
/// that looks like numbers, or times that all fall on midnight.
fn needs_type(c: &Column) -> bool {
    match &c.data {
        ColumnData::Num(v) => match c.var.var_type {
            VarType::Number => v.iter().any(|x| too_long(&fmt_num(*x))),
            VarType::DateTime => v.iter().all(|x| x.is_nan() || x % dates::DAY == 0.0),
            _ => v.iter().all(|x| x.is_nan()),
        },
        ColumnData::Text(v) => {
            let mut real = v.iter().flatten().map(|s| s.trim()).filter(|s| !NOT_THERE.contains(s)).peekable();
            let any = real.peek().is_some();
            let all = |f: fn(&str) -> bool| v.iter().flatten().map(|s| s.trim()).filter(|s| !NOT_THERE.contains(s)).all(f);
            !any || all(|s| number(s).is_some()) || all(|s| dates::parse_date(s).is_some()) || all(|s| dates::parse_datetime(s).is_some()) || all(|s| dates::parse_time(s).is_some())
        }
    }
}

/// The types and the number of cases that a labels list names.
#[derive(Default)]
pub struct Told {
    pub types: HashMap<String, VarType>,
    pub cases: Option<usize>,
}

pub fn told(rows: &[Vec<String>]) -> Told {
    let mut t = Told::default();
    for r in rows {
        let [name, kind, value, label] = r.as_slice() else { continue };
        match kind.as_str() {
            "type" => {
                let all = [VarType::Number, VarType::Text, VarType::Date, VarType::DateTime, VarType::Time];
                t.types.extend(all.into_iter().find(|v| v.word() == label).map(|v| (name.clone(), v)));
            }
            "cases" if name.is_empty() => t.cases = value.parse().ok(),
            _ => {}
        }
    }
    t
}

/// Converts a column of text to a type that is known.
pub fn as_type(mut var: Variable, cells: Vec<Option<String>>, t: VarType, notes: &mut Vec<Finding>) -> Column {
    let f: fn(&str) -> Option<f64> = match t {
        VarType::Text => {
            var.var_type = t;
            return Column::new(var, ColumnData::Text(cells));
        }
        VarType::Number => |s| s.parse().ok().filter(|x: &f64| x.is_finite()),
        VarType::Date => dates::parse_date,
        VarType::DateTime => dates::parse_datetime,
        VarType::Time => dates::parse_time,
    };
    let x: Vec<Option<f64>> = cells.iter().map(|s| s.as_deref().and_then(|s| f(s.trim()))).collect();
    if x.iter().zip(&cells).any(|(x, s)| x.is_none() && s.is_some()) {
        // The data were changed since the list was made.
        return typed(var, cells, false, notes);
    }
    var.var_type = t;
    Column::new(var, ColumnData::Num(x.into_iter().map(|x| x.unwrap_or(f64::NAN)).collect()))
}

/// Everything the dictionary holds beyond names, one row for each thing. Numbers are given as numbers.
pub fn label_rows(ds: &Dataset) -> Vec<(String, &'static str, Option<Scalar>, String)> {
    let mut out = Vec::new();
    let last = ds.n_rows.wrapping_sub(1);
    if ds.n_rows > 0 && ds.columns.iter().all(|c| c.cell(last).is_none()) {
        // Empty cases at the end would not be seen.
        out.push((String::new(), "cases", Some(Scalar::Num(ds.n_rows as f64)), String::new()));
    }
    for c in &ds.columns {
        let v = &c.var;
        let show = |s: &Scalar| if v.var_type.is_time() { Scalar::Text(s.num().map_or_else(String::new, |x| dates::show(v.var_type, x))) } else { s.clone() };
        let mut add = |kind, value, label: &str| out.push((v.name.clone(), kind, value, label.to_string()));
        if needs_type(c) {
            add("type", None, v.var_type.word());
        }
        if !v.label.is_empty() {
            add("variable label", None, &v.label);
        }
        if let Some(l) = v.level {
            add("level", None, l.word());
        }
        for l in &v.value_labels {
            add("value label", Some(show(&l.value)), &l.label);
        }
        for m in &v.missing.codes {
            add("missing code", Some(show(m)), v.label_of(m).unwrap_or(""));
        }
        if let Some((a, b)) = v.missing.range {
            let end = |x: f64, w: &str| if x.is_infinite() { w.to_string() } else { show(&Scalar::Num(x)).display() };
            add("missing range", Some(Scalar::Text(format!("{} to {}", end(a, "lowest"), end(b, "highest")))), "");
        }
    }
    out
}

/// Gives a dataset the labels from rows written by [`label_rows`]. Returns how many rows were used.
pub fn apply_labels(ds: &mut Dataset, rows: &[Vec<String>]) -> usize {
    let index: HashMap<String, usize> = ds.columns.iter().enumerate().map(|(i, c)| (c.var.name.clone(), i)).collect();
    let mut used = 0;
    for r in rows {
        let [name, kind, value, label] = r.as_slice() else { continue };
        let Some(c) = index.get(name).map(|i| &mut ds.columns[*i]) else { continue };
        let t = c.var.var_type;
        let parse = |s: &str| match t {
            VarType::Text => Some(Scalar::Text(s.into())),
            VarType::Date => dates::parse_date(s).map(Scalar::Num),
            VarType::DateTime => dates::parse_datetime(s).map(Scalar::Num),
            VarType::Time => dates::parse_time(s).map(Scalar::Num),
            VarType::Number => s.parse().ok().filter(|x: &f64| x.is_finite()).map(Scalar::Num),
        };
        match (kind.as_str(), parse(value)) {
            ("variable label", _) => c.var.label = label.clone(),
            ("level", _) => c.var.level = Level::from_word(label),
            ("value label", Some(value)) => c.var.value_labels.push(ValueLabel { value, label: label.clone() }),
            ("missing code", Some(v)) => c.var.missing.codes.push(v),
            ("missing range", _) => {
                let end = |s: &str, w: &str, x: f64| if s == w { Some(x) } else { parse(s).and_then(|s| s.num()) };
                c.var.missing.range = value.split_once(" to ").and_then(|(a, b)| Some((end(a, "lowest", f64::NEG_INFINITY)?, end(b, "highest", f64::INFINITY)?)));
            }
            _ => continue,
        }
        used += 1;
    }
    used
}

fn is_import_id_row(row: &[String]) -> bool {
    let filled: Vec<&str> = row.iter().map(|c| c.trim()).filter(|c| !c.is_empty()).collect();
    let id = |c: &&&str| c.starts_with("{\"ImportId\"") || c.starts_with("{'ImportId'");
    if filled.is_empty() {
        return false;
    }
    if filled.iter().filter(id).count() * 2 > filled.len() {
        return true;
    }
    // Any row whose every filled cell is one unbroken, different, code-like word with a digit or bracket in it.
    let codes: HashSet<&&str> = filled.iter().collect();
    filled.len() > 2 && codes.len() == filled.len() && filled.iter().all(|c| c.starts_with(['{', '[']) && c.ends_with(['}', ']']))
}

/// Whether the first of `rows` (the rows under the names) is question text and not an answer: it fills nearly every
/// column with different words, over at least two columns whose other values are all numbers or dates.
fn is_question_row(rows: &[Vec<String>], ncols: usize) -> bool {
    if rows.len() < 3 {
        return false;
    }
    let cell = |r: usize, c: usize| rows[r].get(c).map_or("", |s| s.trim());
    let filled: Vec<&str> = (0..ncols).map(|c| cell(0, c)).filter(|s| !s.is_empty()).collect();
    if filled.len() * 10 < ncols * 8 || !filled.iter().any(|s| s.contains(' ')) {
        return false;
    }
    if filled.iter().collect::<HashSet<_>>().len() * 10 < filled.len() * 8 {
        return false;
    }
    let wordless = |s: &str| !s.chars().any(char::is_alphabetic);
    let (mut numeric, mut worded) = (0, 0);
    for c in 0..ncols {
        let mut vals = (1..rows.len()).map(|r| cell(r, c)).filter(|s| !s.is_empty()).peekable();
        if vals.peek().is_some() && vals.all(wordless) {
            numeric += 1;
            worded += usize::from(!wordless(cell(0, c)));
        }
    }
    numeric >= 2 && worded * 10 >= numeric * 8
}

/// How many rows stand above the data, from the first rows of a table (names first), and what to say about it.
pub fn header_rows(top: &[Vec<String>], asked: Option<usize>) -> (usize, Option<Finding>) {
    let n = asked.unwrap_or_else(|| {
        let cols = top.first().map_or(0, Vec::len);
        if top.len() > 2 && is_import_id_row(&top[2]) {
            3
        } else if top.len() > 1 && is_question_row(&top[1..], cols) {
            2
        } else {
            1
        }
    });
    let note = match n {
        0 | 1 => None,
        2 => Some("The second row became variable labels: it looks like question text. If it is a row of answers, choose one header row under More options"),
        _ => Some("The second row (question text) became variable labels, and the rows of IDs under it were left out"),
    };
    (n, note.filter(|_| asked.is_none()).map(|t| Finding::changed_all(Topic::Labels, t, n - 1)))
}

/// Starts a dataset from the header rows. `n == 0` means the file has no names.
pub fn heads(top: &[Vec<String>], n: usize, cols: usize) -> (Vec<Variable>, Option<Finding>) {
    let mut names = if n == 0 { Vec::new() } else { top.first().cloned().unwrap_or_default() };
    names.resize(cols, String::new());
    let (fixed, changed) = names::unique(&names);
    let vars = fixed
        .iter()
        .enumerate()
        .map(|(k, name)| {
            let mut v = Variable::new(name, VarType::Text);
            if n > 1 {
                v.label = top[1].get(k).map(|l| l.trim().to_string()).unwrap_or_default();
            }
            v
        })
        .collect();
    (vars, (changed > 0).then(|| Finding::changed_all(Topic::Names, "Columns with no name, or the name of another column, were given one (such as column_3 or age_2)", changed)))
}

/// A plain decimal number that keeps its digits. Numbers with leading zeros (007) are codes, not numbers.
pub fn number(s: &str) -> Option<f64> {
    let d = s.strip_prefix('-').unwrap_or(s);
    let b = d.as_bytes();
    if b.is_empty() || !(b[0].is_ascii_digit() || b[0] == b'.') || !b.iter().all(|c| matches!(c, b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')) {
        return None;
    }
    if b[0] == b'0' && b.len() > 1 && b[1].is_ascii_digit() {
        return None;
    }
    s.parse::<f64>().ok().filter(|x| x.is_finite())
}

/// Whether a whole number is written with more digits than a number can hold.
fn too_long(s: &str) -> bool {
    let d = s.trim_start_matches('-');
    d.len() > 15 && d.bytes().all(|c| c.is_ascii_digit()) && s.parse::<f64>().is_ok_and(|x| x.abs() > 9_007_199_254_740_992.0)
}

const NOT_THERE: [&str; 6] = ["NA", "N/A", "#N/A", "NaN", "NULL", "."];

/// Works out what a column of text holds, and converts it.
pub fn typed(mut var: Variable, cells: Vec<Option<String>>, decimal_comma: bool, notes: &mut Vec<Finding>) -> Column {
    let trimmed = |s: &'_ String| s.trim().to_string();
    let filled: Vec<&String> = cells.iter().flatten().collect();
    let gaps = filled.iter().filter(|s| NOT_THERE.contains(&s.trim())).count();
    let real = || filled.iter().map(|s| s.trim()).filter(|s| !NOT_THERE.contains(s));
    let name = var.name.clone();
    let done = |t: VarType, f: &dyn Fn(&str) -> Option<f64>, var: &mut Variable, notes: &mut Vec<Finding>| {
        var.var_type = t;
        if gaps > 0 {
            notes.push(Finding::changed(Topic::Missing, &name, "Cells such as NA in a column of numbers or dates were read as missing", gaps));
        }
        ColumnData::Num(cells.iter().map(|s| s.as_ref().map(trimmed).and_then(|s| f(&s)).unwrap_or(f64::NAN)).collect())
    };
    if real().next().is_none() {
        // An empty column is a column of missing numbers, unless it only ever says NA.
        let data = if gaps > 0 { ColumnData::Text(cells) } else { done(VarType::Number, &|_| None, &mut var, notes) };
        return Column::new(var, data);
    }
    if real().any(too_long) && real().all(|s| number(s).is_some()) {
        notes.push(Finding::changed(Topic::Numbers, &var.name, "Whole numbers with more digits than a number can hold were kept as text, so no digit is lost", real().filter(|s| too_long(s)).count()));
        return Column::new(var, ColumnData::Text(cells));
    }
    if real().all(|s| number(s).is_some()) {
        let data = done(VarType::Number, &number, &mut var, notes);
        return Column::new(var, data);
    }
    let comma = |s: &str| if s.contains('.') { None } else { number(&s.replacen(',', ".", 1)) };
    if decimal_comma && real().all(|s| comma(s).is_some()) {
        notes.push(Finding::changed(Topic::Numbers, &var.name, "Numbers written with a decimal comma (2,5) were read as numbers", real().count()));
        let data = done(VarType::Number, &comma, &mut var, notes);
        return Column::new(var, data);
    }
    for (t, f) in [(VarType::Date, dates::parse_date as fn(&str) -> Option<f64>), (VarType::DateTime, dates::parse_datetime), (VarType::Time, dates::parse_time)] {
        if real().all(|s| f(s).is_some()) {
            let data = done(t, &f, &mut var, notes);
            return Column::new(var, data);
        }
    }
    Column::new(var, ColumnData::Text(cells))
}

pub fn rows_word(n: usize) -> String {
    plural(n as u64, "row", "rows")
}

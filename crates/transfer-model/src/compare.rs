//! Comparing two datasets: used after writing, to be sure the new file holds what was meant, and in tests.

use crate::*;

/// What a format can be held to when its file is read back.
#[derive(Debug, Clone, Copy)]
pub struct Exact {
    /// Types, levels, labels, value labels and missing declarations, not only values.
    pub dictionary: bool,
    pub levels: bool,
}

/// The first few differences, in words, without data values. Empty when the two are the same.
pub fn diff(want: &Dataset, got: &Dataset, how: Exact) -> Vec<String> {
    let mut d = Vec::new();
    if want.n_rows != got.n_rows || want.columns.len() != got.columns.len() {
        d.push(format!("{} cases and {} variables were expected, and {} and {} are there", want.n_rows, want.columns.len(), got.n_rows, got.columns.len()));
        return d;
    }
    for (a, b) in want.columns.iter().zip(&got.columns) {
        if d.len() > 5 {
            break;
        }
        let n = &a.var.name;
        if *n != b.var.name {
            d.push(format!("the name {n} reads back as {}", b.var.name));
        }
        let row = match (&a.data, &b.data) {
            (ColumnData::Num(x), ColumnData::Num(y)) => {
                let slack = if matches!(a.var.var_type, VarType::DateTime | VarType::Time) { 1e-5 } else { 0.0 };
                x.iter().zip(y).position(|(p, q)| !(p == q || (p.is_nan() && q.is_nan()) || (p - q).abs() <= slack))
            }
            (ColumnData::Text(x), ColumnData::Text(y)) => x.iter().zip(y).position(|(p, q)| p != q),
            _ => {
                d.push(format!("{n} changed between numbers and text"));
                None
            }
        };
        if let Some(r) = row {
            d.push(format!("the value of {n} in case {} differs", r + 1));
        }
        if a.reasons != b.reasons {
            d.push(format!("the missing reasons of {n} differ"));
        }
        if !how.dictionary {
            continue;
        }
        let (v, w) = (&a.var, &b.var);
        if v.var_type != w.var_type {
            d.push(format!("{n} is {} and reads back as {}", v.var_type.word(), w.var_type.word()));
        }
        if v.label != w.label {
            d.push(format!("the label of {n} differs"));
        }
        if how.levels && v.level != w.level {
            d.push(format!("the measurement level of {n} differs"));
        }
        let sorted = |l: &[ValueLabel]| {
            let mut l: Vec<(String, String)> = l.iter().map(|x| (x.value.display(), x.label.clone())).collect();
            l.sort();
            l
        };
        if sorted(&v.value_labels) != sorted(&w.value_labels) || v.reason_labels != w.reason_labels {
            d.push(format!("the value labels of {n} differ"));
        }
        let codes = |m: &Missing| {
            let mut c: Vec<String> = m.codes.iter().map(Scalar::display).collect();
            c.sort();
            (c, m.range)
        };
        if codes(&v.missing) != codes(&w.missing) {
            d.push(format!("the missing codes of {n} differ"));
        }
    }
    d
}

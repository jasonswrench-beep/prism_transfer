mod common;
use common::*;
use transfer_formats::{spss, stata};
use transfer_model::*;

fn to_spss(ds: &Dataset) -> (Dataset, Vec<Finding>, Dataset) {
    let o = WriteOptions::default();
    let (p, f) = spss::prepare(ds, &o).ready().unwrap();
    let back = spss::read(&spss::write(&p, &o).unwrap(), &ReadOptions::default()).unwrap();
    (p, f, back)
}

fn to_stata(ds: &Dataset, raw: bool) -> (Dataset, Vec<Finding>, Dataset) {
    let o = WriteOptions::default();
    let (p, f) = stata::prepare(ds, &o).ready().unwrap();
    let back = stata::read(&stata::write(&p, ds, &o).unwrap(), &ReadOptions { raw, ..Default::default() }).unwrap();
    (p, f, back)
}

#[test]
fn spss_holds_the_study_exactly() {
    let ds = study();
    let (p, f, back) = to_spss(&ds);
    same(&p, &back, ALL);
    same(&ds, &back, ALL);
    assert_eq!(f, vec![]);
    assert_eq!(back.label, ds.label);
}

#[test]
fn stata_file_is_what_was_prepared() {
    let (p, _, back) = to_stata(&study(), true);
    same(&p, &back, ALL);
    assert_eq!(back.label, "An invented study");
}

#[test]
fn codes_come_home_from_stata() {
    let ds = study();
    let (_, _, back) = to_stata(&ds, false);
    // Labelled text is numbers in Stata; everything else is as it was.
    let numeric = |d: &Dataset| {
        let mut d = d.clone();
        d.columns.retain(|c| !["sex", "site_name"].contains(&c.var.name.as_str()));
        d
    };
    same(&numeric(&ds), &numeric(&back), ALL);
}

#[test]
fn letters_go_to_spss_and_stay_apart() {
    let ds = letters();
    let (p, _, back) = to_spss(&ds);
    same(&p, &back, ALL);
    let q2 = back.col("q2").unwrap();
    assert!(q2.var.missing.range.is_some());
    assert_eq!(q2.nums().unwrap()[1..].iter().map(|x| x.to_bits()).collect::<std::collections::HashSet<_>>().len(), 4);
    let (p, _, back) = to_stata(&ds, true);
    same(&p, &back, ALL);
    same(&ds, &back, ALL);
}

#[test]
fn an_empty_study_and_many_variables() {
    let mut ds = study();
    ds.keep_rows(&[]);
    let (p, _, back) = to_spss(&ds);
    same(&p, &back, ALL);
    let (p, _, back) = to_stata(&ds, true);
    same(&p, &back, ALL);
    let wide = Dataset::new("w", (0..33_000).map(|i| Column::num(&format!("variable_{i}"), vec![f64::from(i)])).collect());
    same(&wide, &to_spss(&wide).2, ALL);
    same(&wide, &to_stata(&wide, true).2, ALL);
}

/// A file cut short or with any byte changed gives a message, never a panic.
#[test]
fn damaged_files_are_refused_politely() {
    let mut ds = study();
    // Small files, so every byte can be tried.
    for t in ds.columns.iter_mut().filter_map(|c| if let ColumnData::Text(v) = &mut c.data { Some(v) } else { None }).flatten().flatten() {
        *t = t.chars().take(300).collect();
    }
    let o = WriteOptions::default();
    let sav = spss::write(&spss::prepare(&ds, &o).ready().unwrap().0, &o).unwrap();
    let dta = stata::write(&stata::prepare(&ds, &o).ready().unwrap().0, &ds, &o).unwrap();
    damage(&sav, |b| drop(spss::read(b, &ReadOptions::default())));
    damage(&dta, |b| drop(stata::read(b, &ReadOptions::default())));
}

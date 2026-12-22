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

/// PSPP wrote this file, so a mistake shared by the reader and the writer here cannot hide in it.
#[test]
fn long_text_from_another_program() {
    let b = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/pspp-long-text.sav")).unwrap();
    let ds = spss::read(&b, &ReadOptions::default()).unwrap();
    let count = |n: usize| Some((0..n).map(|i| format!("{i:05}")).collect::<String>());
    let want = [count(140), count(51), Some("é".repeat(350))];
    assert_eq!(ds.col("t").unwrap().texts().unwrap(), want);
    // And what is written here lays the text out the same way: the second piece starts at byte 255.
    let o = WriteOptions::default();
    let w = spss::write(&spss::prepare(&ds, &o).ready().unwrap().0, &o).unwrap();
    let holds = |b: &[u8], t: &[u8]| b.windows(t.len()).any(|x| x == t);
    assert!(holds(&w, b"0004900050 ") && holds(&b, b"0004900050 "));
}

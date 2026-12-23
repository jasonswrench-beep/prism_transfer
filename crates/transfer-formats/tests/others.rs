mod common;
use common::*;
use transfer_formats::{csv, excel, pstat, rds, sas};
use transfer_model::compare::Exact;
use transfer_model::*;

fn o() -> WriteOptions {
    WriteOptions { stem: "study".into(), stamp: 1_797_867_000.0, ..Default::default() }
}
fn raw() -> ReadOptions {
    ReadOptions { raw: true, ..Default::default() }
}

#[test]
fn delimited_text() {
    for ds in [study(), letters()] {
        for d in [',', '\t', ';'] {
            let o = WriteOptions { delimiter: d, ..o() };
            let p = csv::prepare(&ds, &o).ready().unwrap().0;
            let out = csv::write(&p, &o).unwrap();
            assert_eq!(csv::verify(&p, &out.main, &o).unwrap(), Vec::<String>::new());
            // With the labels file, everything is back, types included.
            let labels = csv::label_file(&out.beside[0].1).unwrap();
            let back = csv::read_with(&out.main, &ReadOptions::default(), Some(&labels)).unwrap();
            same(&p, &back, ALL);
        }
    }
}

#[test]
fn survey_exports_with_three_header_rows() {
    let t = "Q1,Q2,Q3\nI trust my team,My age,Tell us more\n\"{\"\"ImportId\"\":\"\"QID1\"\"}\",\"{\"\"ImportId\"\":\"\"QID2\"\"}\",\"{\"\"ImportId\"\":\"\"QID3\"\"}\"\n1,30,fine\n2,41,\"well,\nmaybe\"\n";
    let ds = csv::read(t.as_bytes(), &ReadOptions::default()).unwrap();
    assert_eq!((ds.n_rows, ds.columns.len()), (2, 3));
    assert_eq!(ds.columns[0].var.label, "I trust my team");
    assert_eq!(ds.columns[1].nums().unwrap(), [30.0, 41.0]);
    assert_eq!(ds.columns[2].texts().unwrap()[1].as_deref(), Some("well,\nmaybe"));
}

#[test]
fn delimited_text_as_people_make_it() {
    let r = |b: &[u8]| csv::read(b, &ReadOptions::default()).unwrap();
    let ds = r(b"id;x;code;long;when\r\n1;2,5;007;12345678901234567890;2026-12-21\r\n2;NA;010;1;2026-01-01\r\n;;;;\r\n");
    assert_eq!(ds.n_rows, 2);
    assert_eq!(ds.columns[1].nums().unwrap()[0], 2.5);
    assert!(ds.columns[2].is_text() && ds.columns[3].is_text());
    assert_eq!(ds.columns[4].var.var_type, VarType::Date);
    // Windows-1252, and UTF-16 with a mark.
    assert_eq!(r(b"t\nna\xefve\n").columns[0].texts().unwrap()[0].as_deref(), Some("na\u{ef}ve"));
    let u: Vec<u8> = [0xff, 0xfe].into_iter().chain("t\tu\n\u{6771}\tb\n".encode_utf16().flat_map(u16::to_le_bytes)).collect();
    assert_eq!(r(&u).columns[0].texts().unwrap()[0].as_deref(), Some("\u{6771}"));
    // One column with a gap in it.
    assert_eq!(r(b"x\n1\n\n3\n").n_rows, 3);
}

#[test]
fn excel_both_ways() {
    for ds in [study(), letters()] {
        let p = excel::prepare(&ds, &o()).ready().unwrap().0;
        let b = excel::write(&p, &o()).unwrap();
        assert_eq!(b, excel::write(&p, &o()).unwrap(), "the same data give the same file");
        same(&p, &excel::read(&b, &ReadOptions::default()).unwrap(), ALL);
    }
}

#[test]
fn excel_dates_fit_their_columns() {
    let p = excel::prepare(&study(), &o()).ready().unwrap().0;
    let b = excel::write(&p, &o()).unwrap();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(b)).unwrap();
    let mut x = String::new();
    std::io::Read::read_to_string(&mut z.by_name("xl/worksheets/sheet1.xml").unwrap(), &mut x).unwrap();
    for (k, c) in p.columns.iter().enumerate() {
        let least = match c.var.var_type {
            VarType::Date | VarType::Time => 11.0,
            VarType::DateTime => 19.5,
            _ => continue,
        };
        let k = k + 1;
        let wide = x.split("<col ").skip(1).any(|t| {
            let n = |a: &str| t.split(&format!("{a}=\"")).nth(1).and_then(|s| s.split('"').next()).and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
            (n("min") as usize..=n("max") as usize).contains(&k) && n("width") >= least
        });
        assert!(wide, "{} is too narrow", c.var.name);
    }
}

#[test]
fn transport_files_both_versions() {
    for ds in [study(), letters()] {
        for v in [5, 8] {
            let o = WriteOptions { xpt_version: v, choices: Choices { long_text: LongText::Cut, ..Default::default() }, ..o() };
            let p = sas::prepare_xpt(&ds, &o).ready().unwrap().0;
            let out = sas::write_xpt(&p, &o).unwrap();
            assert_eq!(out.main.len() % 80, 0);
            let back = sas::read_xpt(&out.main, &raw()).unwrap();
            same(&p, &back, Exact { dictionary: false, levels: false });
            for (a, b) in p.columns.iter().zip(&back.columns) {
                assert_eq!((&a.var.label, a.var.var_type), (&b.var.label, b.var.var_type));
            }
            assert_eq!(sas::members_of(&out.main).unwrap(), ["STUDY"]);
            let s = String::from_utf8(out.beside[0].1.clone()).unwrap();
            assert!(s.contains("proc format;") && s.contains(".A = 'Refused'"), "{s}");
            // SAS would run a % or & between double quotes, so the file's name goes between single ones.
            let odd = sas::write_xpt(&p, &WriteOptions { stem: "it's %sysfunc(today()) &x".into(), ..o }).unwrap();
            let s = String::from_utf8(odd.beside[0].1.clone()).unwrap();
            assert!(s.contains(r"'C:\your folder\it''s %sysfunc(today()) &x.xpt'") && !s.contains('"'), "{s}");
        }
    }
}

#[test]
fn r_both_ways() {
    for ds in [study(), letters()] {
        let p = rds::prepare(&ds, &o()).ready().unwrap().0;
        let back = rds::read(&rds::write(&p, &o()).unwrap(), &raw()).unwrap();
        same(&p, &back, ALL);
        assert_eq!(back.label, ds.label);
    }
}

#[test]
fn pstat_both_ways() {
    for ds in [study(), letters()] {
        let (p, f) = pstat::prepare(&ds, &o()).ready().unwrap();
        let back = pstat::read(&pstat::write(&p, "study.sav", &f, &o()).unwrap(), &raw()).unwrap();
        same(&p, &back, ALL);
    }
}

fn small() -> Dataset {
    let mut ds = study();
    for t in ds.columns.iter_mut().filter_map(|c| if let ColumnData::Text(v) = &mut c.data { Some(v) } else { None }).flatten().flatten() {
        *t = t.chars().take(40).collect();
    }
    ds
}

#[test]
fn damaged_transport_files() {
    let p = sas::prepare_xpt(&small(), &o()).ready().unwrap().0;
    damage(&sas::write_xpt(&p, &o()).unwrap().main, |b| drop(sas::read_xpt(b, &ReadOptions::default())));
}

#[test]
fn damaged_r_files() {
    let p = rds::prepare(&small(), &o()).ready().unwrap().0;
    let b = rds::write(&p, &o()).unwrap();
    damage(&b, |b| drop(rds::read(b, &ReadOptions::default())));
    damage(&rds::unpack(&b).unwrap(), |b| drop(rds::read(b, &ReadOptions::default())));
}

#[test]
fn damaged_projects_and_text() {
    let p = pstat::prepare(&small(), &o()).ready().unwrap().0;
    damage(&pstat::write(&p, "a", &[], &o()).unwrap(), |b| drop(pstat::read(b, &ReadOptions::default())));
    let p = csv::prepare(&small(), &o()).ready().unwrap().0;
    damage(&csv::write(&p, &o()).unwrap().main, |b| drop(csv::read(b, &ReadOptions::default())));
}

#[test]
fn damaged_workbooks() {
    let p = excel::prepare(&small(), &o()).ready().unwrap().0;
    let b = excel::write(&p, &o()).unwrap();
    // A reader from another project: its own panics are caught where files are opened (see the engine).
    damage(&b[..b.len().min(3000)], |b| drop(std::panic::catch_unwind(|| excel::read(b, &ReadOptions::default()).is_ok())));
}

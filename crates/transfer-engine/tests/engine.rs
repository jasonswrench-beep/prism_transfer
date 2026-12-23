use std::path::Path;
use transfer_engine::*;
use transfer_model::*;

const WAVE: &str = "id,age,sex,trust\n1,17,f,1\n2,30,m,5\n3,45,f,\n4,52,m,2\n";

fn put(dir: &Path, name: &str, s: &[u8]) -> std::path::PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, s).unwrap();
    p
}
fn read(p: &Path) -> Opened {
    open(p, None, &ReadOptions::default()).unwrap()
}
fn listing(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    v.sort();
    v
}

#[test]
fn a_file_is_never_replaced_without_leave() {
    let d = tempfile::tempdir().unwrap();
    let src = read(&put(d.path(), "wave1.csv", WAVE.as_bytes()));
    let out = put(d.path(), "wave1.sav", b"mine");
    let mut t = Target::new(Format::Spss);
    let e = transfer(&src, &Selection::default(), &t, &out).unwrap_err();
    assert!(e.message.contains("wave1.sav is already there"), "{e}");
    assert_eq!(std::fs::read(&out).unwrap(), b"mine");
    t.overwrite = true;
    let done = transfer(&src, &Selection::default(), &t, &out).unwrap();
    assert_eq!(done.size, "4 cases and 4 variables");
    // Never the source itself, even with leave.
    t.format = Format::Csv;
    assert!(transfer(&src, &Selection::default(), &t, &d.path().join("wave1.csv")).is_err());
    assert_eq!(std::fs::read_to_string(d.path().join("wave1.csv")).unwrap(), WAVE);
    assert_eq!(listing(d.path()), ["wave1.csv", "wave1.sav"]);
}

#[test]
fn stopping_leaves_nothing_behind() {
    let d = tempfile::tempdir().unwrap();
    let src = read(&put(d.path(), "a.csv", WAVE.as_bytes()));
    for f in Format::ALL.iter().filter(|f| Format::Spss.goes_to(**f)) {
        let t = Target::new(*f);
        t.write.ctl.cancel();
        let e = transfer(&src, &Selection::default(), &t, &d.path().join(format!("new.{}", f.ext()))).unwrap_err();
        assert_eq!(e.kind, ErrorKind::Cancelled, "{f:?}");
    }
    assert_eq!(listing(d.path()), ["a.csv"]);
}

#[test]
fn a_question_stops_the_transfer_and_not_the_check() {
    let d = tempfile::tempdir().unwrap();
    let src = read(&put(d.path(), "a.csv", format!("x,long\n1,{}\n", "word ".repeat(60)).as_bytes()));
    let mut t = Target::new(Format::Sas);
    t.write.xpt_version = 5;
    assert_eq!(check(&src, &Selection::default(), &t).unwrap().questions[0].choice, "long_text");
    let out = d.path().join("a.xpt");
    assert_eq!(transfer(&src, &Selection::default(), &t, &out).unwrap_err().kind, ErrorKind::Needs("long_text"));
    assert_eq!(listing(d.path()), ["a.csv"]);
    t.write.choices.long_text = LongText::Cut;
    let done = transfer(&src, &Selection::default(), &t, &out).unwrap();
    assert_eq!(transfer::exit_code(&done.findings), 2);
}

#[test]
fn a_saved_transfer_gives_the_same_file() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "wave1.csv", WAVE.as_bytes());
    std::fs::create_dir(d.path().join("out")).unwrap();
    let saved = put(
        d.path(),
        "weekly.prismtransfer",
        b"# Prism Transfer saved transfer\nversion = 1\n[input]\nfile = \"wave1.csv\"\n[output]\nfile = \"out/wave1.dta\"\nformat = \"stata\"\n[variables]\ndrop = [\"id\"]\n[variables.rename]\ntrust = \"trust_1\"\n[cases]\nwhere = \"age >= 18\"\n[choices]\ntext_value_labels = \"recode\"\nnames = \"shorten\"\n",
    );
    let run = |s: &saved::Saved| {
        let src = open(Path::new(&s.input.file), s.input_format().unwrap(), &s.read_options().unwrap()).unwrap();
        let mut t = s.target().unwrap();
        t.overwrite = true;
        transfer(&src, &s.selection(), &t, Path::new(&s.output.file)).unwrap()
    };
    let s = saved::Saved::load(&saved).unwrap();
    let done = run(&s);
    assert_eq!(done.size, "3 cases and 3 variables");
    let first = std::fs::read(&done.path).unwrap();
    // Stored and read again, with paths from its own folder.
    let again = d.path().join("again.prismtransfer");
    s.store(&again).unwrap();
    let text = std::fs::read_to_string(&again).unwrap();
    assert!(text.contains("file = \"wave1.csv\"") && text.contains("file = \"out/wave1.dta\""), "{text}");
    assert_eq!(saved::Saved::load(&again).unwrap(), s);
    assert_eq!(std::fs::read(run(&s).path).unwrap(), first);
}

#[test]
fn saved_transfers_with_mistakes_are_refused() {
    for (t, says) in [
        ("version = 2\n[input]\nfile='a'\n[output]\nfile='b'\n", "newer"),
        ("version = 1\n[input]\nfile='a'\nrun='calc.exe'\n[output]\nfile='b'\n", "run"),
        ("nonsense", "cannot be read"),
        ("version = 1\n[input]\nfile='a'\n[output]\nfile='b.sav'\n[choices]\nnames='guess'\n", "guess"),
    ] {
        let e = saved::Saved::parse(t).unwrap_err();
        assert!(e.message.contains(says), "{e}");
    }
}

#[test]
fn a_folder_goes_on_past_a_damaged_file() {
    let d = tempfile::tempdir().unwrap();
    for k in 0..19 {
        put(d.path(), &format!("w{k:02}.csv"), WAVE.as_bytes());
    }
    put(d.path(), "w05.sav", b"$FL2 not really");
    put(d.path(), "w03-labels.csv", b"variable,kind,value,label\r\nage,variable label,,Age in years\r\n");
    put(d.path(), "notes.md", b"not data");
    let list = folder::files(d.path(), Format::Stata).unwrap();
    assert_eq!(list.len(), 20);
    let out = d.path().join("out");
    let items = folder::convert(&list, &out, &ReadOptions::default(), &Selection::default(), &Target::new(Format::Stata), |_, _, _| ()).unwrap();
    assert_eq!(items.iter().filter(|i| i.result.is_err()).map(|i| open::file_name(&i.path)).collect::<Vec<_>>(), ["w05.sav"]);
    assert_eq!(folder::sentence(&items), "19 files converted. 1 file could not be converted. Nothing lost.");
    assert_eq!(listing(&out).len(), 19);
    assert_eq!(read(&out.join("w03.dta")).data.columns[1].var.label, "Age in years");
    assert!(folder::report(&items).contains("w05.sav\r\n  Not converted."));
}

#[test]
fn files_are_known_by_what_is_in_them() {
    let d = tempfile::tempdir().unwrap();
    let src = read(&put(d.path(), "a.csv", WAVE.as_bytes()));
    for f in Format::ALL.iter().filter(|f| Format::Spss.goes_to(**f)) {
        let p = d.path().join(format!("new.{}", f.ext()));
        transfer(&src, &Selection::default(), &Target::new(*f), &p).unwrap();
        let wrong = d.path().join("name.dat");
        std::fs::copy(&p, &wrong).unwrap();
        assert_eq!(read(&wrong).format, *f);
    }
    for (name, b, says) in [
        ("p.nvpx", &b"x"[..], "REFI-QDA"),
        ("p.mx24", b"SQLite", "REFI-QDA"),
        ("a.pdf", b"%PDF-1.7", "PDF"),
        ("e.csv", b"", "empty"),
        ("z.zip", b"PK\x05\x06\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0", "ZIP"),
        ("b.bin", &[1, 2, 3, 4, 0, 0, 0, 5], "does not know"),
        ("w.xls", b"<html><table></table></html>", "web page"),
        ("c.xpt", b"**COMPRESSED** **COMPRESSED**", "CPORT"),
    ] {
        let e = open(&put(d.path(), name, b), None, &ReadOptions::default()).unwrap_err();
        assert!(e.message.contains(says), "{name}: {e}");
    }
    assert!(open(&d.path().join("gone.sav"), None, &ReadOptions::default()).unwrap_err().message.contains("not there"));
}

#[test]
fn ten_thousand_variables() {
    let d = tempfile::tempdir().unwrap();
    let ds = Dataset::new("wide", (0..10_001).map(|k| Column::num(&format!("v{k}"), vec![f64::from(k), 2.0])).collect());
    let src = Opened::of(&d.path().join("none"), Format::Spss, ds);
    std::thread::scope(|s| {
        for f in Format::ALL.iter().filter(|f| Format::Spss.goes_to(**f)) {
            let (src, d) = (&src, d.path());
            s.spawn(move || {
                let to = d.join(format!("w.{}", f.ext()));
                assert!(transfer(src, &Selection::default(), &Target::new(*f), &to).unwrap_or_else(|e| panic!("{f:?}: {e}")).size.contains("10,001 variables"));
                assert_eq!(read(&to).data.columns[10_000].nums().unwrap(), [10_000.0, 2.0], "{f:?}");
            });
        }
    });
}

#[test]
fn a_folder_never_replaces_an_original_or_shares_a_labels_file() {
    let d = tempfile::tempdir().unwrap();
    let all = |to: Format, out: &Path| {
        let mut t = Target::new(to);
        t.overwrite = true;
        folder::convert(&folder::files(d.path(), to).unwrap(), out, &ReadOptions::default(), &Selection::default(), &t, |_, _, _| ()).unwrap()
    };
    // a.csv becomes SPSS data in the folder where a.sav, not yet read, already is.
    let labelled = |cases: usize| {
        let mut c = Column::num("q", vec![1.0; cases]);
        c.var.label = format!("Asked of {cases}");
        Opened::of(&d.path().join("none"), Format::Spss, Dataset::new("x", vec![c]))
    };
    let sav = Target::new(Format::Spss);
    transfer(&labelled(5), &Selection::default(), &sav, &d.path().join("a.sav")).unwrap();
    put(d.path(), "a.csv", WAVE.as_bytes());
    let before = std::fs::read(d.path().join("a.sav")).unwrap();
    // The same folder written another way is still the same folder.
    for out in [d.path().to_path_buf(), d.path().join("."), std::path::PathBuf::from(d.path().to_string_lossy().to_uppercase())] {
        let items = all(Format::Spss, &out);
        assert!(items.iter().all(|i| i.result.is_ok()));
        assert_eq!(std::fs::read(d.path().join("a.sav")).unwrap(), before);
        assert_eq!(std::fs::read(d.path().join("a.csv")).unwrap(), WAVE.as_bytes());
    }
    // The SAS labels program beside an original stays as it is.
    let d3 = d.path().join("three");
    std::fs::create_dir(&d3).unwrap();
    transfer(&labelled(2), &Selection::default(), &Target::new(Format::Sas), &d3.join("m.xport")).unwrap();
    std::fs::write(d3.join("m-formats.sas"), "mine").unwrap();
    let mut t = Target::new(Format::Sas);
    t.overwrite = true;
    folder::convert(&folder::files(&d3, Format::Sas).unwrap(), &d3, &ReadOptions::default(), &Selection::default(), &t, |_, _, _| ()).unwrap();
    assert_eq!(std::fs::read(d3.join("m-formats.sas")).unwrap(), b"mine");
    assert!(d3.join("m_2.xpt").exists());
    // x-labels.sav and x.sav would both like to write x-labels.csv.
    let d2 = d.path().join("two");
    std::fs::create_dir(&d2).unwrap();
    transfer(&labelled(3), &Selection::default(), &sav, &d2.join("x.sav")).unwrap();
    transfer(&labelled(4), &Selection::default(), &sav, &d2.join("x-labels.sav")).unwrap();
    let mut t = Target::new(Format::Csv);
    t.overwrite = true;
    let out = d2.join("out");
    let items = folder::convert(&folder::files(&d2, Format::Csv).unwrap(), &out, &ReadOptions::default(), &Selection::default(), &t, |_, _, _| ()).unwrap();
    let mut made: Vec<_> = items.iter().flat_map(|i| i.result.as_ref().unwrap().beside.iter().chain([&i.result.as_ref().unwrap().path])).map(|p| open::file_name(p)).collect();
    made.sort();
    let n = made.len();
    made.dedup();
    assert_eq!((n, made.len(), listing(&out).len()), (4, 4, 4), "{made:?}");
    for i in &items {
        let cases = if open::file_name(&i.path) == "x.sav" { 3 } else { 4 };
        let back = read(&i.result.as_ref().unwrap().path);
        assert_eq!((back.data.columns[0].nums().unwrap().len(), back.data.columns[0].var.label.as_str()), (cases, format!("Asked of {cases}").as_str()));
    }
}

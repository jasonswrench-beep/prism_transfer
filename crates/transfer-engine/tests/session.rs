//! The window's commands, as the window sends them.

use serde_json::{json, Value};
use std::path::Path;
use transfer_engine::session::Session;

fn saved(from: &Path, to: &str, out: &Path) -> Value {
    json!({ "version": 1, "input": { "file": from }, "output": { "file": out, "format": to } })
}

#[test]
fn one_file_from_opening_to_the_result() {
    let d = tempfile::tempdir().unwrap();
    let s = Session::default();
    let csv = d.path().join("wave1.csv");
    std::fs::write(&csv, "id,if,name\n1,2,a\n2,3,b\n").unwrap();
    let o = s.call("open", json!({ "input": { "file": csv } })).unwrap();
    assert_eq!((&o["size"], &o["noun"], &o["what"]), (&json!("2 cases and 3 variables"), &json!("Delimited text"), &json!("table")));
    assert_eq!(o["variables"][2], json!({ "name": "name", "label": "", "type": "text", "text": true, "labels": [] }));
    let out = s.call("place", json!({ "path": csv, "to": "stata" })).unwrap();
    assert!(out.as_str().unwrap().ends_with("wave1.dta"));
    assert!(s.call("place", json!({ "path": csv, "to": "csv" })).unwrap().as_str().unwrap().ends_with("wave1-new.csv"));
    let t = saved(&csv, "stata", Path::new(out.as_str().unwrap()));
    let c = s.call("check", json!({ "saved": t })).unwrap();
    assert_eq!(c["sentence"], "2 cases and 3 variables to transfer. 1 name changed. Nothing lost.");
    let r = s.call("transfer", json!({ "saved": t })).unwrap();
    assert_eq!(r["findings"], c["findings"]);
    assert_eq!(s.made().unwrap(), d.path().join("wave1.dta"));
    // A second time it asks first, and offers a name that is free.
    let r = s.call("transfer", json!({ "saved": t })).unwrap();
    assert_eq!(r["exists"], json!(["wave1.dta"]));
    assert!(r["offer"].as_str().unwrap().ends_with("wave1_2.dta"));
    assert!(s.call("transfer", json!({ "saved": t, "overwrite": true })).unwrap()["name"] == "wave1.dta");
    // The file changed on disk since it was opened: what goes across is what is there now.
    std::fs::write(&csv, "id,if,name\n1,2,a\n").unwrap();
    std::fs::File::options().write(true).open(&csv).unwrap().set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(60)).unwrap();
    assert!(s.call("check", json!({ "saved": t })).unwrap()["sentence"].as_str().unwrap().starts_with("1 case and"));
    // Saved and loaded again, it is the same transfer.
    let file = d.path().join("a.prismtransfer");
    s.call("save", json!({ "saved": t, "path": file })).unwrap();
    let l = s.call("load", json!({ "path": file })).unwrap();
    assert_eq!((&l["asks"], &l["documents"]), (&json!([]), &json!(false)));
    let l = &l["saved"];
    assert_eq!((&l["output"], l["input"]["file"].as_str().map(|p| p.replace('\\', "/"))), (&json!({ "file": d.path().join("wave1.dta"), "format": "stata" }), Some(csv.to_string_lossy().replace('\\', "/"))));
    std::fs::write(&file, "version = 1\n[input]\nfile = 'wave1.csv'\n[output]\nfile = 'b.sav'\n").unwrap();
    assert_eq!(s.call("load", json!({ "path": file })).unwrap()["saved"]["output"]["format"], "spss");
    let p = s.call("preview", json!({ "input": { "file": csv } })).unwrap();
    assert_eq!(p["rows"], json!([["1", "2", "a"]]));
    assert!(s.call("nothing", Value::Null).is_err());
}

#[test]
fn projects_and_folders() {
    let d = tempfile::tempdir().unwrap();
    let s = Session::default();
    let elan = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/elan-bus-ride-talk.qdpx");
    let o = s.call("open", json!({ "input": { "file": elan } })).unwrap();
    assert_eq!((&o["what"], &o["size"]), (&json!("project"), &json!("1 document, 4 codes and 3 codings")));
    let p = s.call("preview", json!({ "input": { "file": elan } })).unwrap();
    assert_eq!((p["codes"].as_array().unwrap().len(), &p["sources"][0]["kind"], &p["sources"][0]["codings"]), (4, &json!("Sound"), &json!(3)));
    for n in ["a", "b"] {
        std::fs::write(d.path().join(format!("{n}.csv")), "x,y\n1,2\n").unwrap();
    }
    std::fs::write(d.path().join("c.sav"), "$FL2 broken").unwrap();
    let f = s.call("folder_files", json!({ "path": d.path(), "to": "spss" })).unwrap();
    assert_eq!(f["files"], json!(["a.csv", "b.csv", "c.sav"]));
    let r = s.call("folder", json!({ "path": d.path(), "saved": saved(Path::new(""), "spss", Path::new(f["out"].as_str().unwrap())) })).unwrap();
    assert_eq!(r["sentence"], "2 files converted. 1 file could not be converted. Nothing lost.");
    assert_eq!((&r["items"][0]["to"], r["items"][2]["error"].is_string(), &r["stopped"]), (&json!("a.sav"), true, &json!(false)));
    s.call("folder", json!({ "path": d.path(), "saved": saved(Path::new(""), "stata", Path::new("")) })).unwrap();
    assert!(d.path().join("a.dta").is_file());
}

/// Loads a saved transfer made of these lines and returns what the window is told.
fn loaded(dir: &Path, input: &str, output: &str) -> transfer_model::Result<Value> {
    let p = dir.join("sent.prismtransfer");
    std::fs::write(&p, format!("version = 1\n[input]\n{input}\n[output]\n{output}\n")).unwrap();
    Session::default().call("load", json!({ "path": p }))
}
fn asks(v: &Value) -> Vec<&str> {
    v["asks"].as_array().unwrap().iter().map(|a| a.as_str().unwrap()).collect()
}

#[test]
fn a_saved_transfer_cannot_make_a_program() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("down")).unwrap();
    std::fs::write(d.path().join("down/a.csv"), "rem\necho hello\n").unwrap();
    for name in ["x.bat", "x.cmd", "x.csv.vbs", "x", "x.sav", "x.bat."] {
        let e = loaded(&d.path().join("down"), "file = 'a.csv'", &format!("file = '../start/{name}'\nformat = 'csv'")).unwrap_err();
        assert!(e.message.contains("cannot be the name of the new file"), "{name}: {e}");
        // Nor by any other route.
        let t = saved(&d.path().join("down/a.csv"), "csv", &d.path().join(name));
        assert!(Session::default().call("check", json!({ "saved": t })).is_err(), "{name}");
        let t = saved(&d.path().join("down/a.csv"), "csv", &d.path().join(name));
        assert!(Session::default().call("transfer", json!({ "saved": t })).is_err(), "{name}");
        assert!(!d.path().join(name).exists());
    }
    // Windows stops reading a name at a zero, and a colon names a part inside another file. On a Mac a colon is a
    // character like any other, and the file is a .csv.
    for name in ["y.bat\0.csv", "y.bat\u{1}.csv", "y.bat:z.csv"].into_iter().filter(|n| cfg!(windows) || !n.contains(':')) {
        let quoted = serde_json::to_string(name).unwrap();
        assert!(loaded(&d.path().join("down"), "file = 'a.csv'", &format!("file = {quoted}\nformat = 'csv'")).is_err(), "{name:?}");
        let t = saved(&d.path().join("down/a.csv"), "csv", &d.path().join("down").join(name));
        let e = Session::default().call("transfer", json!({ "saved": t })).unwrap_err();
        assert!(e.message.contains("a character that names of files cannot have"), "{e}");
    }
    assert!(!d.path().join("down/y.bat").exists());
}

#[test]
fn a_saved_transfer_asks_before_it_writes_outside_its_folder() {
    let d = tempfile::tempdir().unwrap();
    for (out, says) in [("b.CSV", false), ("sub/b.tsv", false), ("sub/../b.txt", false), ("../b.csv", true), ("sub/../../b.csv", true)] {
        let v = loaded(d.path(), "file = 'a.csv'", &format!("file = '{out}'\nformat = 'csv'")).unwrap();
        assert_eq!(asks(&v).iter().any(|a| a.contains("outside its own folder")), says, "{out}");
        // The window shows the place it really is.
        assert!(!v["saved"]["output"]["file"].as_str().unwrap().contains(".."), "{v}");
    }
}

#[cfg(windows)]
#[test]
fn a_saved_transfer_asks_before_it_uses_a_network() {
    let d = tempfile::tempdir().unwrap();
    // A name that no computer has: had it been looked for, this would take seconds.
    let start = std::time::Instant::now();
    for far in [r"\\nobody.invalid\s\x.csv", "//nobody.invalid/s/x.csv", r"\\?\UNC\nobody.invalid\s\x.csv"] {
        let v = loaded(d.path(), &format!("file = '{far}'"), "file = 'b.csv'").unwrap();
        assert!(asks(&v).len() == 1 && asks(&v)[0].contains("reads a file on another computer") && asks(&v)[0].contains("nobody.invalid"), "{v}");
        let v = loaded(d.path(), &format!("file = 'a.txt'\nmore = ['{far}']"), "file = 'b.qdpx'").unwrap();
        assert!(asks(&v).len() == 1 && asks(&v)[0].contains("reads a file on another computer"), "{v}");
        let v = loaded(d.path(), "file = 'a.csv'", &format!("file = '{far}'")).unwrap();
        assert!(asks(&v).len() == 1 && asks(&v)[0].contains("saves the new file on another computer"), "{v}");
    }
    assert!(start.elapsed().as_secs() < 2);
    // On a share, files beside the saved transfer are where the person already is.
    let s = transfer_engine::saved::Saved::parse(concat!("version = 1\n[input]\nfile = '", r"\\srv\s\d\a.csv", "'\n[output]\nfile = '", r"\\SRV\s\d\b.csv", "'\n")).unwrap();
    assert!(s.asks(Path::new(r"\\srv\s\d\t.prismtransfer")).is_empty());
    assert_eq!(s.asks(Path::new(r"C:\d\t.prismtransfer")).len(), 2);
}

#[cfg(not(windows))]
#[test]
fn a_saved_transfer_asks_before_it_uses_a_network() {
    let d = tempfile::tempdir().unwrap();
    for far in ["/net/nobody.invalid/x.csv", "/Network/Servers/nobody.invalid/x.csv", "//net/nobody.invalid/x.csv", "/tmp/../net/nobody.invalid/x.csv"] {
        let v = loaded(d.path(), &format!("file = '{far}'"), "file = 'b.csv'").unwrap();
        assert!(asks(&v).len() == 1 && asks(&v)[0].contains("reads a file on another computer") && asks(&v)[0].contains("nobody.invalid"), "{v}");
        let v = loaded(d.path(), "file = 'a.csv'", &format!("file = '{far}'")).unwrap();
        assert!(asks(&v).len() == 1 && asks(&v)[0].contains("saves the new file on another computer"), "{v}");
    }
}

#[test]
fn a_saved_transfer_cannot_agree_to_outside_files_itself() {
    let d = tempfile::tempdir().unwrap();
    let qde = r#"<?xml version="1.0" encoding="utf-8"?><Project xmlns="urn:QDA-XML:project:1.0" name="p"><Sources><TextSource guid="22222222-2222-4222-8222-222222222222" name="n" plainTextPath="relative:///sub/../notes.txt"/><TextSource guid="22222222-2222-4222-8222-222222222223" name="m" plainTextPath="relative:///gone.txt"/></Sources></Project>"#;
    let mut z = zip::ZipWriter::new(std::fs::File::create(d.path().join("p.qdpx")).unwrap());
    z.start_file("project.qde", zip::write::SimpleFileOptions::default()).unwrap();
    std::io::Write::write_all(&mut z, qde.as_bytes()).unwrap();
    z.finish().unwrap();
    std::fs::write(d.path().join("notes.txt"), "invented notes").unwrap();
    let v = loaded(d.path(), "file = 'p.qdpx'", "file = 'q.qdpx'\noutside_files = true").unwrap();
    assert_eq!((&v["documents"], &v["saved"]["output"]["outside_files"]), (&json!(true), &Value::Null));
    let s = Session::default();
    // The person is shown the files by name.
    let named = s.call("documents", json!({ "input": v["saved"]["input"] })).unwrap();
    assert!(named.as_array().unwrap().len() == 1 && named[0].as_str().unwrap().ends_with("notes.txt") && !named[0].as_str().unwrap().contains(".."), "{named}");
    let holds = |f: &str| zip::ZipArchive::new(std::fs::File::open(d.path().join(f)).unwrap()).unwrap().len();
    s.call("transfer", json!({ "saved": v["saved"] })).unwrap();
    assert_eq!(holds("q.qdpx"), 1);
    let mut yes = v["saved"].clone();
    yes["output"]["outside_files"] = json!(true);
    s.call("transfer", json!({ "saved": yes, "overwrite": true })).unwrap();
    assert_eq!(holds("q.qdpx"), 2);
}

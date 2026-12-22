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
    assert_eq!((&l["output"], l["input"]["file"].as_str().map(|p| p.replace('\\', "/"))), (&json!({ "file": d.path().join("wave1.dta"), "format": "stata" }), Some(csv.to_string_lossy().replace('\\', "/"))));
    std::fs::write(&file, "version = 1\n[input]\nfile = 'wave1.csv'\n[output]\nfile = 'b.sav'\n").unwrap();
    assert_eq!(s.call("load", json!({ "path": file })).unwrap()["output"]["format"], "spss");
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

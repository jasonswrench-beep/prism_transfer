//! Qualitative files through the same steps as any other, from file to file.

use std::path::{Path, PathBuf};
use transfer_engine::*;
use transfer_model::*;
use transfer_qda::codebook::codes;

const ELAN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/elan-bus-ride-talk.qdpx");
const TALK: &str = "Interviewer: How was it?\nBo: Fine.\nInterviewer: And then?\nBo: He left.\n";

fn read(p: &Path) -> Opened {
    open(p, None, &ReadOptions::default()).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}
/// The check, then the transfer, which have to say the same.
fn go(src: &Opened, t: &Target, to: &Path) -> Result<Done> {
    let c = check(src, &Selection::default(), t)?;
    let d = transfer(src, &Selection::default(), t, to)?;
    assert_eq!((c.size, c.findings), (d.size.clone(), d.findings.clone()));
    Ok(d)
}
fn put(dir: &Path, name: &str, text: &str) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p
}

#[test]
fn a_project_becomes_a_clean_copy_or_any_table() {
    let d = tempfile::tempdir().unwrap();
    let src = read(Path::new(ELAN));
    assert_eq!((src.format, src.size().as_str()), (Format::Qdpx, "1 document, 4 codes and 3 codings"));
    assert_eq!(src.targets().len(), 8);
    for f in src.targets() {
        let to = d.path().join(format!("new.{}", f.ext()));
        let done = go(&src, &Target::new(f), &to).unwrap_or_else(|e| panic!("{f:?}: {e}"));
        let back = read(&to);
        if f == Format::Qdpx {
            assert_eq!(done.size, "1 document, 4 codes and 3 codings");
            assert!(back.project.unwrap().notes.is_empty());
            assert!(!done.findings.iter().any(|f| f.kind == Kind::Lost));
        } else {
            assert_eq!(done.size, "1 case and 11 variables");
            let count = back.data.columns.iter().find(|c| c.var.name.eq_ignore_ascii_case("code_1_count")).unwrap();
            assert_eq!(count.nums().unwrap(), [1.0], "{f:?}");
            assert!(count.var.label.contains("Cost") || f == Format::Csv);
            assert!(done.findings.iter().any(|f| f.kind == Kind::Lost && f.what.contains("documents themselves")));
        }
    }
    let pstat = std::fs::read(d.path().join("new.pstat")).unwrap();
    assert!(!String::from_utf8_lossy(&pstat).contains("PrismQDA case table"));
    // Choosing cases makes sense for the table and not for the copy.
    let sel = Selection { filter: Some("documents = 9".into()), ..Default::default() };
    assert_eq!(check(&src, &sel, &Target::new(Format::Spss)).unwrap().size, "0 cases and 11 variables");
    assert!(check(&src, &sel, &Target::new(Format::Qdpx)).unwrap_err().message.contains("only for a table"));
    assert!(check(&src, &Selection::default(), &Target::new(Format::Qdc)).unwrap_err().message.contains("QDA project cannot become QDA codebook"));
}

#[test]
fn a_codebook_goes_both_ways() {
    let d = tempfile::tempdir().unwrap();
    let x = "<?xml version=\"1.0\"?>\n<!-- made up -->\n<CodeBook xmlns=\"urn:QDA-XML:codebook:1.0\"><Codes><Code guid=\"00000001-0000-4000-8000-000000000000\" name=\"001\" isCodable=\"true\" color=\"#ff0000\"/><Code guid=\"00000002-0000-4000-8000-000000000000\" name=\"=Barriers\" isCodable=\"false\"><Description>Two\nlines, \"quoted\" </Description><Code guid=\"00000003-0000-4000-8000-000000000000\" name=\"Coste \u{4ef7}\" isCodable=\"true\"/></Code></Codes></CodeBook>";
    let src = read(&put(d.path(), "a.qdc", x));
    assert_eq!((src.targets(), src.size().as_str()), (vec![Format::Excel, Format::Csv, Format::Qdc], "3 codes"));
    let bare = |o: &Opened| codes(&o.codebook.as_ref().unwrap().root).into_iter().map(|c| (c.name, c.parent, c.definition, c.color, c.codable)).collect::<Vec<_>>();
    for f in [Format::Excel, Format::Csv, Format::Qdc] {
        let (to, again) = (d.path().join(format!("b.{}", f.ext())), d.path().join(format!("c-{}.qdc", f.ext())));
        go(&src, &Target::new(f), &to).unwrap();
        let mid = read(&to);
        assert!(mid.targets().contains(&Format::Qdc), "{f:?}");
        go(&mid, &Target::new(Format::Qdc), &again).unwrap();
        assert_eq!(bare(&read(&again)), bare(&src), "{f:?}");
    }
}

#[test]
fn a_codebook_with_columns_of_other_names() {
    let d = tempfile::tempdir().unwrap();
    let src = read(&put(d.path(), "a.csv", "Label of it,Under,Notes\nCost,Barriers,Money\nSafety,Barriers,\n"));
    assert!(!src.targets().contains(&Format::Qdc));
    let mut t = Target::new(Format::Qdc);
    assert!(check(&src, &Selection::default(), &t).unwrap_err().message.contains("which column holds the names"));
    t.columns = Columns { code: Some("Label of it".into()), parent: Some("Under".into()), definition: Some("Notes".into()), color: None };
    let done = go(&src, &t, &d.path().join("a.qdc")).unwrap();
    assert_eq!(done.size, "3 codes");
    let table = read(&put(d.path(), "n.csv", "id,age\n1,2\n"));
    assert!(!table.targets().contains(&Format::Qdc) && !table.targets().contains(&Format::Qdpx));
}

#[test]
fn transcripts_become_one_project() {
    let d = tempfile::tempdir().unwrap();
    let a = put(d.path(), "one.txt", TALK);
    let b = put(d.path(), "two.srt", "1\r\n00:00:01,000 --> 00:00:02,000\r\nBo: Hello\r\n\r\n2\r\n00:00:02,000 --> 00:00:03,000\r\nBo: again\r\n");
    let src = open_all(&[a.clone(), b.clone()], None, &ReadOptions::default()).unwrap();
    assert_eq!((src.format, src.targets()), (Format::Transcript, vec![Format::Qdpx]));
    let to = d.path().join("both.qdpx");
    go(&src, &Target::new(Format::Qdpx), &to).unwrap();
    let new = read(&to);
    let p = new.project.as_ref().unwrap();
    assert_eq!((p.sources().len(), p.root.count("Case"), p.root.count("SelectionRef")), (2, 3, 5));
    assert_eq!(new.data.n_rows, 3);
    // For NVivo, each speaker is a code too, and the size does not count them.
    let nv = d.path().join("nvivo.qdpx");
    let done = go(&src, &Target { case_codes: true, ..Target::new(Format::Qdpx) }, &nv).unwrap();
    assert_eq!(done.size, "2 documents and 3 cases");
    assert_eq!(transfer::exit_code(&done.findings), 0);
    let two = read(&nv);
    let root = &two.project.as_ref().unwrap().root;
    assert_eq!((root.count("Code"), root.count("Coding")), (4, 5));
    std::fs::remove_file(&nv).unwrap();
    // A table among them is refused, by name.
    let c = put(d.path(), "c.csv", "a,b\n1,2\n");
    assert!(open_all(&[a, c], None, &ReadOptions::default()).unwrap_err().message.contains("c.csv is not"));
    assert!(transfer(&src, &Selection::default(), &Target { overwrite: true, ..Target::new(Format::Qdpx) }, &b).unwrap_err().message.contains("cannot take the place"));
    // Each on its own in a folder.
    let list = folder::files(d.path(), Format::Qdpx).unwrap();
    let names: Vec<String> = list.iter().map(|p| p.file_name().unwrap().to_string_lossy().into()).collect();
    assert_eq!(names, ["both.qdpx", "one.txt", "two.srt"]);
    let done = folder::convert(&list, &d.path().join("out"), &ReadOptions::default(), &Selection::default(), &Target::new(Format::Qdpx), |_, _, _| ()).unwrap();
    assert!(done.iter().all(|i| i.result.is_ok()));
}

#[test]
fn text_files_are_told_apart() {
    let d = tempfile::tempdir().unwrap();
    let is = |name: &str, text: &str| open(&put(d.path(), name, text), None, &ReadOptions::default()).map(|o| o.format).map_err(|e| e.message);
    assert_eq!(is("a.txt", TALK), Ok(Format::Transcript));
    assert_eq!(is("b.txt", "id\tage\n1\t20\n2\t30\n"), Ok(Format::Csv));
    assert_eq!(is("c.txt", "id\n1\n2\n"), Ok(Format::Csv));
    assert_eq!(is("d.txt", "It was a long day and we were all tired.\nNobody said much on the way home that night.\n"), Ok(Format::Transcript));
    assert_eq!(is("e.csv", TALK), Ok(Format::Csv));
    assert_eq!(is("f.vtt", "WEBVTT\n\n00:01.000 --> 00:02.000\nHi\n"), Ok(Format::Transcript));
    assert!(is("g.qde", "<Project xmlns=\"urn:QDA-XML:project:1.0\" name=\"x\"/>").unwrap_err().contains("Open the .qdpx file"));
    assert!(is("h.xml", "<html/>").unwrap_err().contains("web page"));
    assert!(is("i.nvp", "x").unwrap_err().contains("export the project as REFI-QDA"));
}

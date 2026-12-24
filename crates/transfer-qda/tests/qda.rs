//! Projects, codebooks, transcripts and the case table, with invented material.

use std::io::{Cursor, Write};
use transfer_model::*;
use transfer_qda::codebook::Columns;
use transfer_qda::project::stored;
use transfer_qda::transcript::{self, Kind as T};
use transfer_qda::xml::Node;
use transfer_qda::{cases, codebook, guid, Codebook, Project};

fn g(n: u32) -> String {
    format!("{n:08x}-0000-4000-8000-000000000000")
}

fn package(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (n, b) in files {
        z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(b).unwrap();
    }
    z.finish().unwrap().into_inner()
}

fn has(v: &[Finding], kind: Kind, words: &str) -> u64 {
    v.iter().filter(|f| f.kind == kind && f.what.contains(words)).map(|f| f.count).sum()
}

/// A PDF with an upright page, one with a crop box, and one turned by 90 degrees.
fn pdf() -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /CropBox [50 100 550 700] >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Rotate 90 >>",
    ];
    let mut s = String::from("%PDF-1.4\n");
    let mut at = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        at.push(s.len());
        s.push_str(&format!("{} 0 obj\n{o}\nendobj\n", i + 1));
    }
    let x = s.len();
    s.push_str("xref\n0 6\n0000000000 65535 f \n");
    for a in at {
        s.push_str(&format!("{a:010} 00000 n \n"));
    }
    s.push_str(&format!("trailer << /Size 6 /Root 1 0 R >>\nstartxref\n{x}\n%%EOF\n"));
    s.into_bytes()
}

/// A project as QualCoder on Windows writes one: line breaks saved as two characters and counted as one, areas of a PDF
/// from the top left, the coder on the coding only, and notes inside the description.
fn qualcoder() -> (Vec<u8>, &'static str) {
    let text = "Cost was high.\r\nIt felt \u{1f600} unsafe.\r\nThe bus was late.";
    let one = "Cost was high.\nIt felt \u{1f600} unsafe.\nThe bus was late.";
    let at = |w: &str| {
        let b = one.find(w).unwrap();
        let a = one[..b].chars().count();
        (a, a + w.chars().count())
    };
    let (a, b) = at("unsafe");
    let (c, d) = at("bus was late");
    let x = format!(
        r##"<?xml version="1.0" encoding="utf-8"?>
<Project xmlns="urn:QDA-XML:project:1.0" name="Bus &amp; ride" origin="Qualcoder-4.0" extra="1">
<Users><User guid="{u1}" name="Ada"/><User guid="{u2}" name="Sam"/></Users>
<CodeBook><Codes>
 <Code guid="{c1}" name="Barriers" isCodable="true" color="#FF0000"><Description>What gets in the way</Description>
  <Code guid="{c2}" name="Cost" isCodable="true"/><Code guid="{c3}" name="Safety" isCodable="true"/></Code>
 <Code guid="{c4}" name="Groups" isCodable="false"/>
</Codes></CodeBook>
<Variables><Variable guid="{v1}" name="Age" typeOfVariable="Integer"/><Variable guid="{v2}" name="Joined" typeOfVariable="Date"/><Variable guid="{v3}" name="documents" typeOfVariable="Boolean"/><Variable guid="{v4}" name="Wave" typeOfVariable="Text"/></Variables>
<Cases>
 <Case guid="{k1}" name="P1"><VariableValue><VariableRef targetGUID="{v1}"/><IntegerValue>34</IntegerValue></VariableValue><VariableValue><VariableRef targetGUID="{v2}"/><DateValue>2026-11-01</DateValue></VariableValue><VariableValue><VariableRef targetGUID="{v3}"/><BooleanValue>True</BooleanValue></VariableValue><SourceRef targetGUID="{s1}"/></Case>
 <Case guid="{k2}" name="P2"><VariableValue><VariableRef targetGUID="{v1}"/><IntegerValue/></VariableValue><SelectionRef targetGUID="{p2}"/></Case>
 <Case guid="{k3}" name="Nobody"/>
</Cases>
<Sources>
 <TextSource guid="{s1}" name="talk" plainTextPath="internal://talk.txt" creatingUser="{u1}">
  <PlainTextSelection guid="{p1}" startPosition="{a}" endPosition="{b}"><Coding guid="{d1}" creatingUser="{u1}"><CodeRef targetGUID="{c3}"/></Coding><Coding guid="{d2}" creatingUser="{u2}"><CodeRef targetGUID="{c3}"/></Coding></PlainTextSelection>
  <PlainTextSelection guid="{p2}" startPosition="{c}" endPosition="{d}"><Coding guid="{d3}" creatingUser="{u2}"><CodeRef targetGUID="{c1}"/><NoteRef targetGUID="{n1}"/></Coding></PlainTextSelection>
  <VariableValue><VariableRef targetGUID="{v4}"/><TextValue>one</TextValue></VariableValue>
 </TextSource>
 <PDFSource guid="{s2}" name="leaflet" path="internal://leaflet">
  <PDFSelection guid="{p3}" page="0" firstX="10" firstY="20" secondX="110" secondY="70"><Coding guid="{d4}" creatingUser="{u1}"><CodeRef targetGUID="{c2}"/></Coding></PDFSelection>
  <PDFSelection guid="{p4}" page="1" firstX="10" firstY="20" secondX="110" secondY="70"><Coding guid="{d5}" creatingUser="{u1}"><CodeRef targetGUID="{c2}"/></Coding></PDFSelection>
  <PDFSelection guid="{p5}" page="2" firstX="10" firstY="20" secondX="110" secondY="70"><Coding guid="{d6}"><CodeRef targetGUID="{missing}"/></Coding></PDFSelection>
 </PDFSource>
 <AudioSource guid="{s3}" name="ride.mp3" path="absolute:///C:/Recordings/ride.mp3"><AudioSelection guid="{p6}" begin="0" end="1500.4"/></AudioSource>
</Sources>
<Notes><Note guid="{n1}" name="Memo"><PlainTextContent>Think about this.</PlainTextContent></Note></Notes>
<Sets><Set guid="{t1}" name="Early"><MemberCode targetGUID="{c1}"/><MemberSource targetGUID="{missing}"/></Set></Sets>
<Mood level="3">calm</Mood>
</Project>"##,
        u1 = g(1), u2 = g(2), c1 = g(11), c2 = g(12), c3 = g(13), c4 = g(14), v1 = g(21), v2 = g(22), v3 = g(23), v4 = g(24), k1 = g(31), k2 = g(32), k3 = g(33),
        s1 = g(41), s2 = g(42), s3 = g(43), p1 = g(51), p2 = g(52), p3 = g(53), p4 = g(54), p5 = g(55), p6 = g(56), d1 = g(61), d2 = g(62), d3 = g(63), d4 = g(64), d5 = g(65), d6 = g(66), n1 = g(71), t1 = g(81), missing = g(99)
    );
    (package(&[("project.qde", x.as_bytes()), ("sources/talk.txt", text.as_bytes()), ("sources/leaflet", &pdf())]), one)
}

/// Writes tests/fixtures/qualcoder-bus-ride.qdpx, for the fuzzer and for trying the program:
/// `cargo test -p transfer-qda --test qda -- --ignored make_the_fixture`
#[test]
#[ignore]
fn make_the_fixture() {
    std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/qualcoder-bus-ride.qdpx"), qualcoder().0).unwrap();
}

/// The words each coding is on, with its code and coder.
fn words(p: &Project) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    p.root.each(&mut |n| {
        let Some((t, _)) = p.text(n) else { return };
        let c: Vec<char> = t.chars().collect();
        for s in n.all("PlainTextSelection") {
            let (a, b) = (s.int("startPosition").unwrap() as usize, s.int("endPosition").unwrap() as usize);
            for k in s.all("Coding") {
                out.push((c[a..b].iter().collect(), k.one("CodeRef").unwrap().target().into(), k.attr("creatingUser").unwrap_or("").into()));
            }
        }
    });
    out
}

fn valid(files: &[(&str, &[u8])]) {
    if !cfg!(windows) {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let mut c = std::process::Command::new("powershell");
    c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/qdpx/validate.ps1")]);
    for (n, b) in files {
        let p = d.path().join(n);
        std::fs::write(&p, b).unwrap();
        c.arg(p);
    }
    let o = c.output().unwrap();
    let said = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(o.status.success() && said.matches("VALID").count() == files.len(), "{said}{}", String::from_utf8_lossy(&o.stderr));
}

#[test]
fn a_project_from_qualcoder_keeps_every_coding_on_its_words() {
    let (b, _) = qualcoder();
    let p = Project::read(&b).unwrap();
    let w = words(&p);
    assert_eq!(w.len(), 3);
    assert_eq!(w[0], ("unsafe".into(), g(13), g(1)));
    assert_eq!(w[2], ("bus was late".into(), g(11), g(2)));
    assert_eq!(has(&p.notes, Kind::Changed, "QualCoder were saved with line breaks"), 1);
    assert_eq!(has(&p.notes, Kind::Changed, "measured from the bottom"), 3);
    // 600 by 800 upright; the part from 50,100 to 550,700; and a page turned by 90 degrees.
    let mut at = Vec::new();
    p.root.each(&mut |n| {
        if n.name == "PDFSelection" {
            at.push(["firstX", "firstY", "secondX", "secondY"].map(|a| n.int(a).unwrap()));
        }
    });
    assert_eq!(at, [[10, 730, 110, 780], [60, 630, 160, 680], [20, 10, 70, 110]]);
    // What the standard does not know, and what points nowhere, is counted.
    assert_eq!(has(&p.notes, Kind::Lost, ": Mood"), 1);
    assert_eq!(has(&p.notes, Kind::Lost, "extra attribute of Project"), 1);
    assert_eq!(has(&p.notes, Kind::Lost, "Codings and set entries of codes that point"), 1);
    assert_eq!(has(&p.notes, Kind::Lost, "that point to something the file does not hold"), 2);

    let (new, found) = p.prepare(false);
    for (what, n) in [("Texts kept inside", 1), ("Stored files were given the ending", 1), ("Names of pictures", 1), ("name of their coder", 5)] {
        assert_eq!(has(&found, Kind::Changed, what), n, "{what}: {found:?}");
    }
    assert_eq!(has(&found, Kind::Kept, "Files outside the package were not opened"), 1);
    let out = new.write().unwrap();
    assert_eq!(new.verify(&out).unwrap(), Vec::<String>::new());
    valid(&[("a.qdpx", &out)]);

    // A copy of the copy is the same file, and so is a second run.
    let again = Project::read(&out).unwrap();
    assert!(again.notes.is_empty(), "{:?}", again.notes);
    let (second, found) = again.prepare(false);
    assert!(found.iter().all(|f| f.kind == Kind::Kept), "{found:?}");
    assert_eq!(second.write().unwrap(), out);
    let mut before = words(&p);
    let mut after = words(&again);
    before.sort();
    after.sort();
    assert_eq!(before, after);
    // Every selection with a coding names its coder, the same one.
    again.root.each(&mut |n| {
        if transfer_qda::schema::SELECTIONS.contains(&n.name.as_str()) {
            for c in n.all("Coding").filter(|c| c.attr("creatingUser").is_some()) {
                assert_eq!(n.attr("creatingUser"), c.attr("creatingUser"));
            }
        }
        for a in ["path", "plainTextPath"] {
            if let Some(f) = n.attr(a).and_then(stored) {
                assert!(again.file(f).is_some() && f.contains('.'), "{f}");
            }
        }
    });
    // The same table comes from both.
    let strip = |mut d: Dataset| {
        d.notes.clear();
        d
    };
    assert_eq!(format!("{:?}", strip(cases::table(&p, "x").unwrap())), format!("{:?}", strip(cases::table(&again, "x").unwrap())));
}

#[test]
fn one_row_per_case() {
    let (b, _) = qualcoder();
    let d = cases::table(&Project::read(&b).unwrap(), "bus").unwrap();
    assert_eq!(d.label, "Bus & ride");
    let names: Vec<&str> = d.columns.iter().map(|c| c.var.name.as_str()).collect();
    assert_eq!(names, ["case_id", "case_name", "Age", "Joined", "documents_2", "Wave", "documents", "code_1_present", "code_1_count", "code_2_present", "code_2_count", "code_3_present", "code_3_count"]);
    let show = |n: &str| -> Vec<String> { (0..3).map(|r| d.col(n).unwrap().cell(r).unwrap_or_default()).collect() };
    assert_eq!(show("case_name"), ["P1", "P2", "Nobody"]);
    assert_eq!(show("Age"), ["34", "", ""]);
    assert_eq!(show("Joined"), ["2026-11-01", "", ""]);
    assert_eq!(show("documents_2"), ["1", "", ""]);
    assert_eq!(show("Wave"), ["one", "", ""]);
    assert_eq!(show("documents"), ["1", "1", "0"]);
    // Barriers: one coding, inside the whole document of P1 and the selection of P2. A case without a document has no 0.
    assert_eq!(show("code_1_count"), ["1", "1", ""]);
    assert_eq!(show("code_2_count"), ["0", "0", ""]);
    // Safety: two coders on one stretch of words is one selection.
    assert_eq!(show("code_3_count"), ["1", "0", ""]);
    assert_eq!(show("code_3_present"), ["1", "0", ""]);
    assert_eq!(d.col("code_3_count").unwrap().var.label, "Barriers > Safety");
    assert_eq!(has(&d.notes, Kind::Kept, "own codings only"), 1);
    assert_eq!(has(&d.notes, Kind::Kept, "Cases without a document"), 1);
    assert_eq!(has(&d.notes, Kind::Lost, "belong to no case"), 2);
    assert_eq!(has(&d.notes, Kind::Lost, "Notes"), 1);
}

/// NVivo writes what a case holds as codings of a code with the identifier of the case, and nothing on the case itself.
#[test]
fn a_case_from_nvivo_has_its_text() {
    let code = |n: u32, name: &str| format!(r#"<Code guid="{}" name="{name}" isCodable="true"/>"#, g(n));
    let coding = |n: u32, c: u32| format!(r#"<Coding guid="{}"><CodeRef targetGUID="{}"/></Coding>"#, g(n), g(c));
    let part = |n: u32, a: u32, b: u32, inside: String| format!(r#"<PlainTextSelection guid="{}" startPosition="{a}" endPosition="{b}">{inside}</PlainTextSelection>"#, g(n));
    let x = format!(
        r#"<Project xmlns="urn:QDA-XML:project:1.0" name="t" origin="NVivo for Windows 15.7"><CodeBook><Codes>{}{}{}{}</Codes></CodeBook><Cases><Case guid="{}" name="Ana"/><Case guid="{}" name="Ben"/><Case guid="{}" name="Nobody"/></Cases><Sources><TextSource guid="{}" name="one" plainTextPath="internal://one.txt">{}{}{}</TextSource><TextSource guid="{}" name="two" plainTextPath="internal://two.txt">{}{}</TextSource></Sources></Project>"#,
        code(1, "Late"), code(31, "Ana"), code(32, "Ben"), code(33, "Nobody"), g(31), g(32), g(33),
        g(41), part(51, 0, 10, coding(61, 31)), part(52, 2, 6, coding(62, 1)), part(53, 12, 16, coding(63, 1)),
        g(42), coding(64, 32), part(54, 0, 4, coding(65, 1)),
    );
    let p = Project::read(&package(&[("project.qde", x.as_bytes()), ("sources/one.txt", b"I was late. Then not late."), ("sources/two.txt", b"Late again, I was.")])).unwrap();
    let d = cases::table(&p, "t").unwrap();
    let names: Vec<&str> = d.columns.iter().map(|c| c.var.name.as_str()).collect();
    assert_eq!(names, ["case_id", "case_name", "documents", "code_1_present", "code_1_count"]);
    let show = |n: &str| -> Vec<String> { (0..3).map(|r| d.col(n).unwrap().cell(r).unwrap_or_default()).collect() };
    assert_eq!(show("case_name"), ["Ana", "Ben", "Nobody"]);
    assert_eq!(show("documents"), ["1", "1", "0"]);
    // Ana holds one of the two codings of the first document. Ben holds the whole second document.
    assert_eq!(show("code_1_count"), ["1", "1", ""]);
    assert_eq!(has(&d.notes, Kind::Kept, "as NVivo writes them"), 3);
    assert!(!d.notes.iter().any(|f| f.what.contains("belong to no case")));
    // A project stays as NVivo wrote it, so NVivo finds the text of its cases again.
    let (whole, _) = p.prepare(false);
    assert_eq!((whole.root.count("Code"), whole.root.count("Coding")), (4, 5));
}

/// The other way: what a case holds is written as NVivo writes it, and the table stays the same.
#[test]
fn cases_as_codes_for_nvivo() {
    let (b, _) = qualcoder();
    let before = Project::read(&b).unwrap().prepare(false).0;
    let mut p = before.clone();
    // P1 holds a document, P2 a selection, and Nobody nothing.
    assert_eq!(p.case_codes(), 2);
    assert_eq!((p.root.count("Code"), p.root.count("Coding")), (before.root.count("Code") + 2, before.root.count("Coding") + 2));
    assert_eq!(p.size(), before.size());
    let out = p.write().unwrap();
    assert_eq!(p.verify(&out).unwrap(), Vec::<String>::new());
    let cells = |p: &Project| cases::table(p, "x").unwrap().columns.iter().map(|c| (c.var.name.clone(), (0..3).map(|r| c.cell(r)).collect::<Vec<_>>())).collect::<Vec<_>>();
    assert_eq!(cells(&Project::read(&out).unwrap()), cells(&before));
    // A second time adds nothing.
    let once = p.clone();
    assert_eq!(p.case_codes(), 2);
    assert_eq!(p.root, once.root);
    // Without the text on the case itself, as NVivo writes it, the table is still the same.
    for c in p.root.one_mut("Cases").unwrap().kids.iter_mut() {
        c.kids.retain(|k| k.name != "SourceRef" && k.name != "SelectionRef");
    }
    let row = |p: &Project| cells(p).into_iter().filter(|c| c.0.starts_with("code_") || c.0 == "documents").collect::<Vec<_>>();
    assert_eq!(row(&p), row(&before));
}

/// Counts from the table against a plain count over an invented project: every case, code and place by hand.
#[test]
fn counts_agree_with_a_plain_count() {
    let mut seed = 7u64;
    let mut roll = |n: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % n
    };
    for round in 0..40 {
        let (n_sources, n_codes, n_cases) = (1 + roll(6) as usize, 1 + roll(12) as usize, roll(7) as usize);
        let id = |k: &str, i: usize| guid(&[k, &round.to_string(), &i.to_string()]);
        let mut sources = Vec::new();
        let mut all: Vec<(usize, i64, i64, usize)> = Vec::new();
        for s in 0..n_sources {
            let mut n = Node::new("TextSource").with("guid", id("s", s)).with("name", format!("S{s}")).holding([Node::text("PlainTextContent", "x".repeat(60))]);
            for k in 0..roll(25) as usize {
                let a = roll(50) as i64;
                let b = a + 1 + roll(9) as i64;
                let code = roll(n_codes as u64) as usize;
                let i = s * 100 + k;
                all.push((s, a, b, code));
                n.kids.push(
                    Node::new("PlainTextSelection").with("guid", id("p", i)).with("startPosition", a.to_string()).with("endPosition", b.to_string())
                        .holding([Node::new("Coding").with("guid", id("d", i)).holding([Node::to("CodeRef", &id("c", code))])]),
                );
            }
            // A stretch no code is on, for a case to hold.
            n.kids.push(Node::new("PlainTextSelection").with("guid", id("h", s)).with("startPosition", "10").with("endPosition", "40"));
            sources.push(n);
        }
        let mut held: Vec<(Vec<usize>, Vec<usize>)> = Vec::new();
        let mut cases_ = Vec::new();
        for c in 0..n_cases {
            let whole: Vec<usize> = (0..n_sources).filter(|_| roll(3) == 0).collect();
            let part: Vec<usize> = (0..n_sources).filter(|_| roll(3) == 0).collect();
            let refs = whole.iter().map(|s| Node::to("SourceRef", &id("s", *s))).chain(part.iter().map(|s| Node::to("SelectionRef", &id("h", *s))));
            cases_.push(Node::new("Case").with("guid", id("k", c)).with("name", format!("P{c}")).holding(refs.collect::<Vec<_>>()));
            held.push((whole, part));
        }
        let codes = (0..n_codes).map(|c| Node::new("Code").with("guid", id("c", c)).with("name", format!("C{c}")).with("isCodable", "true"));
        let mut root = Node::new("Project").with("name", "Plain").holding([Node::new("CodeBook").holding([Node::new("Codes").holding(codes)])]);
        if n_cases > 0 {
            root.kids.push(Node::new("Cases").holding(cases_));
        } else {
            held = (0..n_sources).map(|s| (vec![s], Vec::new())).collect();
        }
        root.kids.push(Node::new("Sources").holding(sources));
        let x = transfer_qda::xml::write(&root, "urn:QDA-XML:project:1.0");
        let p = Project::read(&package(&[("project.qde", x.as_bytes())])).unwrap();
        assert!(p.notes.is_empty(), "{:?}", p.notes);
        let d = cases::table(&p, "t").unwrap();
        for (r, (whole, part)) in held.iter().enumerate() {
            for c in 0..n_codes {
                let mut places: Vec<_> = all.iter().filter(|x| x.3 == c && (whole.contains(&x.0) || (part.contains(&x.0) && x.1 >= 10 && x.2 <= 40))).collect();
                places.sort();
                places.dedup();
                let digits = n_codes.to_string().len();
                let got = d.col(&format!("code_{:0digits$}_count", c + 1)).unwrap().nums().unwrap()[r];
                if whole.is_empty() && part.is_empty() {
                    assert!(got.is_nan());
                } else {
                    assert_eq!(got as usize, places.len(), "round {round} row {r} code {c}");
                }
            }
        }
    }
}

#[test]
fn a_project_from_elan() {
    let b = include_bytes!("../../../tests/fixtures/elan-bus-ride-talk.qdpx");
    let p = Project::read(b).unwrap();
    assert_eq!(p.sources().len(), 1);
    assert_eq!(p.sources()[0].attr("name"), Some("Bus ride talk.wav"));
    assert_eq!(p.root.count("TranscriptSelection"), 2);
    assert_eq!(p.root.count("Coding"), 3);
    // Both stretches begin at a sync point that was there. One ends where there was none.
    let (t, _) = p.text(p.sources()[0].one("Transcript").unwrap()).unwrap();
    assert!(t.chars().count() > 267);
    let (new, found) = p.prepare(false);
    assert_eq!(has(&found, Kind::Changed, "was named Bus ride talk.qde"), 1);
    assert_eq!(has(&found, Kind::Changed, "%20"), 1);
    assert_eq!(has(&found, Kind::Changed, "second copy"), 1);
    assert_eq!(has(&found, Kind::Lost, ""), 0, "{found:?}");
    let out = new.write().unwrap();
    assert!(new.verify(&out).unwrap().is_empty());
    let d = cases::table(&p, "elan").unwrap();
    assert_eq!(d.n_rows, 1);
    let counts: Vec<f64> = d.columns.iter().filter(|c| c.var.name.ends_with("_count")).map(|c| c.nums().unwrap()[0]).collect();
    assert_eq!(counts, [1.0, 1.0, 1.0, 0.0]);
    let talk = transcript::project(&[transcript::read(VTT.as_bytes(), T::Captions, "ride", None).unwrap(), transcript::read(TALK.as_bytes(), T::Text, "talk", None).unwrap()], "Two");
    let two = talk.prepare(false).0.write().unwrap();
    valid(&[("elan.qdpx", &out), ("two.qdpx", &two)]);
}

const QDC: &str = r##"<?xml version="1.0" encoding="utf-8"?>
<CodeBook xmlns="urn:QDA-XML:codebook:1.0" origin="Elsewhere"><Codes>
<Code guid="00000001-0000-4000-8000-000000000000" name="Other" isCodable="true" color="#00ff00"><Description>First line
Second, "quoted"</Description></Code>
<Code guid="00000002-0000-4000-8000-000000000000" name="Barriers" isCodable="false"><Code guid="00000003-0000-4000-8000-000000000000" name="Other" isCodable="true" color="#abc"><Code guid="00000004-0000-4000-8000-000000000000" name="Deep" isCodable="true"/></Code></Code>
<Code guid="00000005-0000-4000-8000-000000000000" name="Barriers" isCodable="true"><Code guid="00000006-0000-4000-8000-000000000000" name="Coste é 价" isCodable="true"/></Code>
</Codes></CodeBook>"##;

#[test]
fn a_codebook_goes_to_a_table_and_back() {
    let c = Codebook::read(QDC.as_bytes()).unwrap();
    assert!(c.notes.is_empty());
    let d = c.table("codes");
    assert_eq!(d.n_rows, 6);
    let back = Codebook::from_table(&d, &Columns::guess(&d)).unwrap();
    let bare = |c: &Codebook| codebook::codes(&c.root).into_iter().map(|c| (c.name, c.parent, c.definition, c.color, c.codable)).collect::<Vec<_>>();
    assert_eq!(bare(&back), bare(&c));
    assert!(back.notes.is_empty(), "{:?}", back.notes);
    let (new, _) = back.prepare().unwrap();
    assert!(new.verify(&new.write()).unwrap().is_empty());
    assert_eq!(new.write(), Codebook::from_table(&d, &Columns::guess(&d)).unwrap().prepare().unwrap().0.write());
}

#[test]
fn a_codebook_typed_by_hand() {
    let t = |v: &[&str]| v.iter().map(|s| (!s.is_empty()).then(|| s.to_string())).collect::<Vec<_>>();
    let d = Dataset::new("x", vec![
        Column::text("Code name", t(&["Cost", "", "Safety", "Loop A", "Loop B"])),
        Column::text("Category", t(&["Barriers", "", "Barriers", "Loop B", "Loop A"])),
        Column::text("Colour", t(&["red", "", "#A1B2C3", "", ""])),
        Column::num("n", vec![1.0; 5]),
    ]);
    let c = Codebook::from_table(&d, &Columns::guess(&d)).unwrap();
    let v = codebook::codes(&c.root);
    let find = |n: &str| v.iter().find(|c| c.name == n).unwrap();
    assert_eq!(v[find("Cost").parent.unwrap()].name, "Barriers");
    assert!(!find("Barriers").codable);
    assert_eq!(find("Safety").color, "#A1B2C3");
    assert_eq!(v.len(), 5);
    for w in ["Colors not written", "place for this column"] {
        assert_eq!(has(&c.notes, Kind::Lost, w), 1, "{w}");
    }
    for w in ["became groups", "own parent"] {
        assert_eq!(has(&c.notes, Kind::Changed, w), 1, "{w}");
    }
    let numbers = Dataset::new("x", vec![Column::num("code", vec![1.0, 2.0])]);
    assert_eq!(Columns::guess(&numbers).code, None);
}

const VTT: &str = "WEBVTT\n\nNOTE made by hand\n\n1\n00:00:01.000 --> 00:00:02.500 align:start\n<v Ann Lee>Was it <i>late</i>?</v>\n\n00:00:03.000 --> 00:00:04.000\n<v Bo>Yes &amp; cold.\n\n00:00:04.000 --> 00:00:06.000\n<v Bo>5 < 6\n";
const TALK: &str = "Interview 4\nDate: 1 May\n\nInterviewer: How was it?\n[00:10] Bo: Fine.\nReally \u{1f600} fine.\n\nINTERVIEWER: And then?\nBo (0:20): He said: go.\n";

#[test]
fn transcripts() {
    let t = transcript::read(TALK.as_bytes(), T::Text, "talk", None).unwrap();
    assert_eq!(t.text, TALK);
    let c: Vec<char> = t.text.chars().collect();
    let said: Vec<(&str, String, Option<&str>)> = t.turns.iter().map(|x| (x.speaker.as_deref().unwrap(), c[x.start..x.end].iter().collect(), x.time.as_deref())).collect();
    assert_eq!(said, [("Interviewer", "How was it?".into(), None), ("Bo", "Fine.\nReally \u{1f600} fine.".into(), Some("00:10")), ("Interviewer", "And then?".into(), None), ("Bo", "He said: go.".into(), Some("0:20"))]);

    let v = transcript::read(VTT.replace('\n', "\r\n").as_bytes(), T::Captions, "ride", None).unwrap();
    assert_eq!(v.text, "Ann Lee: Was it late?\nBo: Yes & cold. 5 < 6");
    assert_eq!(v.turns[1].time.as_deref(), Some("00:00:03.000 to 00:00:06.000"));
    assert_eq!((v.turns[1].start, v.turns[1].end), (26, 43));
    assert_eq!(has(&v.notes, Kind::Lost, "Notes and settings"), 1);

    let srt = "1\n00:00:01,000 --> 00:00:02,000\nAnn: Hello\nthere\n\n2\n00:00:02,000 --> 00:00:03,000\nBo: Hi\n\n3\n00:00:03,000 --> 00:00:04,000\nAnn: Bye\n";
    let s = transcript::read(srt.as_bytes(), T::Captions, "s", None).unwrap();
    assert_eq!(s.text, "Ann: Hello there\nBo: Hi\nAnn: Bye");

    // Two transcripts, one project: a source for each, and a case for each speaker of each.
    let p = transcript::project(&[t.clone(), v], "Two talks");
    assert_eq!((p.sources().len(), p.root.count("Case"), p.root.count("SelectionRef")), (2, 4, 6));
    let mut names = Vec::new();
    p.root.each(&mut |n| if n.name == "Case" { names.push(n.attr("name").unwrap().to_string()) });
    assert_eq!(names, ["Interviewer", "Bo (talk)", "Ann Lee", "Bo (ride)"]);
    let (new, _) = p.prepare(false);
    let out = new.write().unwrap();
    assert!(new.verify(&out).unwrap().is_empty());
    assert_eq!(out, transcript::project(&[t, transcript::read(VTT.as_bytes(), T::Captions, "ride", None).unwrap()], "Two talks").prepare(false).0.write().unwrap());

    // QDA Miner 6 stops with an error on a project without a code, and the standard asks for one in a list of codes.
    let codes = |p: &Project| p.root.one("CodeBook").and_then(|b| b.one("Codes")).map_or(0, |c| c.count("Code"));
    let (one, said) = p.prepare(false);
    assert_eq!((codes(&one), has(&said, Kind::Kept, "one code to start with"), has(&said, Kind::Changed, "had no codes")), (1, 1, 0));
    // A project from elsewhere gets one too, and there it counts as a change.
    let mut with_users = p.clone();
    with_users.root.kids.retain(|k| k.name != "CodeBook");
    let (two, said) = with_users.prepare(false);
    assert_eq!((codes(&two), has(&said, Kind::Changed, "had no codes")), (1, 1));
    with_users.root.kids.insert(0, Node::new("Users").holding([Node::new("User").with("guid", "00000001-0000-4000-8000-000000000001").with("name", "Bo")]));
    with_users.root.kids.push(Node::new("CodeBook").holding([Node::new("Codes")]));
    let order: Vec<String> = with_users.prepare(false).0.root.kids.iter().map(|k| k.name.clone()).collect();
    assert_eq!(order, ["Users", "CodeBook", "Cases", "Sources"]);

    assert!(transcript::has_speakers(TALK));
    assert!(!transcript::has_speakers("a,b\n1,2\nTime: 10:30\nhttp://x\nhttp://y"));
}

#[test]
fn a_transcript_from_word() {
    let w = |body: &str| package(&[("word/document.xml", format!(r#"<w:document xmlns:w="w"><w:body>{body}</w:body></w:document>"#).as_bytes())]);
    let p = |s: &str| format!("<w:p><w:r><w:t xml:space=\"preserve\">{s}</w:t></w:r></w:p>");
    let body = [
        p("Ann: Hello &amp; "),
        r#"<w:p><w:r><w:rPr><w:b/></w:rPr><w:t>Bo:</w:t></w:r><w:r><w:tab/><w:t>Hi</w:t><w:footnoteReference w:id="1"/></w:r><w:del><w:r><w:delText>gone</w:delText></w:r></w:del><w:hyperlink><w:r><w:t> there</w:t></w:r></w:hyperlink></w:p>"#.into(),
        r#"<w:p><w:r><w:rPr><w:vanish/></w:rPr><w:t>secret</w:t></w:r></w:p>"#.into(),
        format!("<w:tbl><w:tr><w:tc>{}</w:tc><w:tc>{}</w:tc></w:tr></w:tbl>", p("Ann:"), p("Bye")),
    ]
    .concat();
    let t = transcript::read(&w(&body), T::Word, "w", None).unwrap();
    assert_eq!(t.text, "Ann: Hello & \nBo:\tHi there\n\nAnn:\tBye");
    assert_eq!(t.turns.iter().map(|t| t.speaker.as_deref().unwrap()).collect::<Vec<_>>(), ["Ann", "Bo", "Ann"]);
    for x in ["Formatting", "Footnotes", "Hidden", "tracked change"] {
        assert_eq!(has(&t.notes, Kind::Lost, x), 1, "{x}");
    }
}

#[test]
fn hostile_and_damaged_files_get_a_plain_answer() {
    let q = |x: &str| Project::read(&package(&[("project.qde", x.as_bytes())]));
    assert!(q("<!DOCTYPE a [<!ENTITY b \"c\">]><Project name=\"&b;\"/>").is_err());
    assert!(q("<!DOCTYPE a [<!ENTITY b \"c\">]><Project name=\"x\"><Description>&b;</Description></Project>").is_err());
    assert!(q(&"<Project>".repeat(5000)).is_err());
    assert!(q("<Project name=\"x\">").is_err());
    assert!(q("").is_err());
    assert!(q("<Other/>").is_err());
    assert!(Project::read(&package(&[("project.qde", b"<Project name=\"x\"/>"), ("sources/../../x.txt", b"x")])).is_err());
    assert!(Project::read(&package(&[("a.txt", b"x")])).is_err());
    // An empty project is sound, and has no rows.
    let p = q("<Project name=\"x\"/>").unwrap();
    assert!(cases::table(&p, "x").is_err());
    let out = p.prepare(false).0;
    assert!(out.verify(&out.write().unwrap()).unwrap().is_empty());
    // Cut short and changed at every place: an answer, never a fault.
    let (b, _) = qualcoder();
    for i in (0..b.len()).step_by(13) {
        drop(Project::read(&b[..i]).map(|p| cases::table(&p, "x")));
        let mut c = b.clone();
        c[i] ^= 0x55;
        drop(Project::read(&c).map(|p| (cases::table(&p, "x"), p.prepare(false))));
    }
}

#[test]
fn outside_files_come_in_only_when_agreed() {
    let d = tempfile::tempdir().unwrap();
    // The real place: a Mac's temporary folder is reached through a link.
    let home = std::path::PathBuf::from(d.path().canonicalize().unwrap().to_string_lossy().trim_start_matches(r"\\?\"));
    let f = home.join("ride one.mp3");
    std::fs::write(&f, b"ID3 sound").unwrap();
    let secret = home.join("passwords.ini");
    std::fs::write(&secret, b"x").unwrap();
    let url = |p: &std::path::Path| format!("absolute:///{}", p.to_string_lossy().replace('\\', "/").replace(' ', "%20"));
    let x = format!(
        r#"<Project name="x"><Sources><AudioSource guid="{}" name="ride one.mp3" path="{}"/><AudioSource guid="{}" name="r" path="relative:///ride one.mp3"/><TextSource guid="{}" name="t" plainTextPath="{}"/><VideoSource guid="{}" name="v" path="\\server\share\v.mp4"/></Sources></Project>"#,
        g(1), url(&f), g(2), g(3), url(&secret), g(4)
    );
    let mut p = Project::read(&package(&[("project.qde", x.as_bytes())])).unwrap();
    p.folder = home;
    // The person is shown the files that would come in, and only those.
    assert_eq!(p.outside(), [p.folder.join("ride one.mp3")]);
    let (no, found) = p.prepare(false);
    assert!(no.files.is_empty());
    assert_eq!(has(&found, Kind::Kept, "were not opened"), 4);
    let (yes, found) = p.prepare(true);
    assert_eq!(yes.files.len(), 2, "{found:?}");
    assert_eq!(has(&found, Kind::Changed, "Copied into the package"), 2);
    assert_eq!(has(&found, Kind::Kept, "could not be taken in"), 2);
    assert!(yes.verify(&yes.write().unwrap()).unwrap().is_empty());
}

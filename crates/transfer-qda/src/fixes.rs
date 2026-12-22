//! Known problems of files from other programs, put right only where the file shows them. All were found by testing the
//! programs themselves.

use crate::guid;
use crate::project::{stored, unescape, Project};
use crate::schema::{key, TEXTS};
use crate::xml::Node;
use std::collections::{BTreeMap, BTreeSet};
use transfer_model::{Finding, Topic};

pub fn apply(p: &mut Project) {
    if p.root.attr("origin").is_some_and(|o| o.trim_start().to_ascii_lowercase().starts_with("qualcoder")) {
        line_breaks(p);
        rectangles(p);
    }
    names(p);
    second_sources(p);
}

fn fixed(p: &mut Project, what: &str, n: usize) {
    if n > 0 {
        p.notes.push(Finding::changed_all(Topic::Fixes, what, n));
    }
}

/// QualCoder on Windows counts a line break as one character and saves two.
fn line_breaks(p: &mut Project) {
    let mut names = BTreeSet::new();
    p.root.each(&mut |n| {
        if TEXTS.contains(&n.name.as_str()) {
            names.extend(n.attr("plainTextPath").and_then(stored).and_then(|f| p.file(f)).map(|f| f.0.clone()));
        }
    });
    let mut n = 0;
    for f in names {
        if let Some(b) = p.files.get_mut(&f).filter(|b| b.windows(2).any(|w| w == b"\r\n") && !b.starts_with(&[0xff, 0xfe]) && !b.starts_with(&[0xfe, 0xff])) {
            let mut out = Vec::with_capacity(b.len());
            for (i, c) in b.iter().enumerate() {
                if !(*c == b'\r' && b.get(i + 1) == Some(&b'\n')) {
                    out.push(*c);
                }
            }
            *b = out;
            n += 1;
        }
    }
    fixed(p, "Texts from QualCoder were saved with line breaks of two characters and coded as if they had one. They now have one, so each coding is on its own words", n);
}

/// How a page of a PDF sits in its file: its turn, the part drawn, and its media box, in points with y going up.
#[derive(Clone, Copy)]
pub struct Page {
    pub turn: u16,
    pub drawn: (f64, f64, f64, f64),
    pub media: (f64, f64, f64, f64),
}

impl Page {
    /// A point from the top left of the page as drawn, as a point from the bottom left of the media box.
    pub fn place(&self, u: f64, v: f64) -> (f64, f64) {
        let (w, h) = (self.drawn.2 - self.drawn.0, self.drawn.3 - self.drawn.1);
        let (x, y) = match self.turn {
            90 => (v, u),
            180 => (w - u, v),
            270 => (w - v, h - u),
            _ => (u, h - v),
        };
        (self.drawn.0 + x - self.media.0, self.drawn.1 + y - self.media.1)
    }
}

/// The pages of a PDF. The work is done on a thread of its own with room for deep files, and a fault in it ends there.
pub fn pages(b: &[u8]) -> Option<Vec<Page>> {
    use hayro_syntax::{page::Rotation, Pdf};
    let b = b.to_vec();
    let work = move || {
        let pdf = Pdf::new(b).ok()?;
        let v = pdf.pages().iter().map(|p| {
            let (m, d) = (p.media_box(), p.intersected_crop_box());
            let turn = match p.rotation() {
                Rotation::None => 0,
                Rotation::Horizontal => 90,
                Rotation::Flipped => 180,
                Rotation::FlippedHorizontal => 270,
            };
            Page { turn, drawn: (d.x0, d.y0, d.x1, d.y1), media: (m.x0, m.y0, m.x1, m.y1) }
        });
        Some(v.collect())
    };
    std::thread::Builder::new().stack_size(64 << 20).spawn(work).ok()?.join().ok()?
}

/// QualCoder measures an area of a PDF page from the top left. The standard measures from the bottom left.
fn rectangles(p: &mut Project) {
    let (mut n, mut left) = (0, 0);
    let mut sources = p.root.one_mut("Sources").map(|s| std::mem::take(&mut s.kids)).unwrap_or_default();
    for s in sources.iter_mut().filter(|s| s.one("PDFSelection").is_some()) {
        let geometry = s.attr("path").and_then(stored).and_then(|f| p.file(f)).and_then(|f| pages(f.1)).unwrap_or_default();
        for sel in s.kids.iter_mut().filter(|k| k.name == "PDFSelection") {
            let v: Vec<f64> = ["firstX", "firstY", "secondX", "secondY"].iter().filter_map(|a| sel.int(a)).map(|x| x as f64).collect();
            match (sel.int("page").and_then(|i| geometry.get(usize::try_from(i).ok()?)), v.as_slice()) {
                (Some(g), &[a, b, c, d]) => {
                    let (q, r) = (g.place(a, b), g.place(c, d));
                    for (k, x) in [("firstX", q.0.min(r.0)), ("firstY", q.1.min(r.1)), ("secondX", q.0.max(r.0)), ("secondY", q.1.max(r.1))] {
                        sel.set(k, (x.round() as i64).to_string());
                    }
                    n += 1;
                }
                _ => left += 1,
            }
        }
    }
    if let Some(s) = p.root.one_mut("Sources") {
        s.kids = sources;
    }
    fixed(p, "Areas on PDF pages from QualCoder were measured from the top of the page. They are now measured from the bottom, as the standard asks", n);
    if left > 0 {
        p.notes.push(Finding::lost_all(Topic::Codings, "The right place of areas on PDF pages: the PDF could not be read, so they are measured from the wrong corner", left));
    }
}

/// ELAN names a recording by the last part of its address, where a space is `%20`.
fn names(p: &mut Project) {
    let mut n = 0;
    for s in p.root.one_mut("Sources").map(|s| s.kids.iter_mut()).into_iter().flatten() {
        let Some(name) = s.attr("name").filter(|n| n.contains('%')).map(str::to_string) else { continue };
        let last = |a: &str| s.attr(a).and_then(|p| p.rsplit(['/', '\\']).next()) == Some(name.as_str());
        let better = unescape(&name);
        if better != name && (last("path") || last("currentPath")) {
            s.set("name", better);
            n += 1;
        }
    }
    fixed(p, "Names written as web addresses (with %20 for a space) are plain names again", n);
}

/// ELAN writes the codings of a transcript as a second source on the same file. They go back on the transcript, between
/// its sync points.
fn second_sources(p: &mut Project) {
    let Some(sources) = p.root.one_mut("Sources") else { return };
    let file = |n: &Node| n.attr("plainTextPath").and_then(stored).map(str::to_lowercase);
    let mut owner: BTreeMap<String, usize> = BTreeMap::new();
    for (i, s) in sources.kids.iter().enumerate() {
        for f in s.all("Transcript").filter_map(file) {
            owner.entry(f).or_insert(i);
        }
    }
    let doubles: Vec<(usize, usize)> = sources.kids.iter().enumerate().filter(|(_, s)| s.name == "TextSource").filter_map(|(i, s)| Some((i, *owner.get(&file(s)?)?))).collect();
    if doubles.is_empty() {
        return;
    }
    let mut same: BTreeMap<String, String> = BTreeMap::new();
    let mut described = 0;
    for &(i, o) in &doubles {
        let second = std::mem::take(&mut sources.kids[i]);
        let f = file(&second);
        let main = &mut sources.kids[o];
        same.insert(key(second.id()), main.id().to_string());
        described += usize::from(second.one("Description").is_some_and(|d| !d.text.trim().is_empty()));
        let (rest, picks): (Vec<Node>, Vec<Node>) = second.kids.into_iter().partition(|k| k.name != "PlainTextSelection");
        main.kids.extend(rest.into_iter().filter(|k| matches!(k.name.as_str(), "Coding" | "NoteRef" | "VariableValue")));
        let Some(t) = main.kids.iter_mut().find(|k| k.name == "Transcript" && file(k) == f) else { continue };
        let mut points: BTreeMap<i64, String> = BTreeMap::new();
        for s in t.all("SyncPoint") {
            if let Some(at) = s.int("position") {
                points.entry(at).or_insert_with(|| s.id().to_string());
            }
        }
        let id = t.id().to_string();
        for mut s in picks {
            s.name = "TranscriptSelection".into();
            for (from, to) in [("startPosition", "fromSyncPoint"), ("endPosition", "toSyncPoint")] {
                let at = s.int(from).unwrap_or(0);
                let g = points.entry(at).or_insert_with(|| {
                    let g = guid(&["sync", &id, &at.to_string()]);
                    t.kids.push(Node::new("SyncPoint").with("guid", g.clone()).with("position", at.to_string()));
                    g
                });
                s.unset(from);
                s.set(to, g.clone());
            }
            t.kids.push(s);
        }
    }
    sources.kids.retain(|s| !s.name.is_empty());
    p.root.each_mut(&mut |n| {
        for a in ["targetGUID", "originGUID", "representedGUID"] {
            if let Some(g) = n.attr(a).and_then(|g| same.get(&key(g))).cloned() {
                n.set(a, g);
            }
        }
    });
    crate::schema::tidy(&mut p.root);
    fixed(p, "Codings of a transcript stood on a second copy of it. They are on the transcript itself again", doubles.len());
    if described > 0 {
        p.notes.push(Finding::lost_all(Topic::Sources, "Descriptions of the second copies of transcripts", described));
    }
}

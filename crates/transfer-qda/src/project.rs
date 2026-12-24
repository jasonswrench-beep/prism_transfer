//! The project package (.qdpx): a ZIP file with the project description and a folder of sources.

use crate::schema::{self, SOURCES, TEXTS};
use crate::xml::{self, Node};
use crate::{fixes, guid, ORIGIN};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use transfer_model::finding::plural;
use transfer_model::*;

const NAMESPACE: &str = "urn:QDA-XML:project:1.0";
const INTERNAL: &str = "internal://";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Project {
    pub root: Node,
    /// The stored files, by name.
    pub files: BTreeMap<String, Vec<u8>>,
    /// The name of the project description in the package it came from.
    pub qde: String,
    /// What reading changed or could not take.
    pub notes: Vec<Finding>,
    /// The folder of the package, from which some projects name their outside files.
    pub folder: PathBuf,
}

fn damaged() -> Error {
    Error::damaged("This project package is damaged, or only part of it was copied. Ask for a new copy, or export it again.")
}

/// A name inside an archive that would put a file outside its folder.
fn unsafe_name(n: &str) -> bool {
    n.starts_with('/') || n.split('/').any(|p| p == "..") || n.as_bytes().get(1) == Some(&b':')
}

pub fn ending(name: &str) -> Option<&str> {
    let (stem, e) = name.rsplit_once('.')?;
    (!stem.is_empty() && (1..=5).contains(&e.len()) && e.bytes().all(|c| c.is_ascii_alphanumeric())).then_some(e)
}

/// The file a path names inside the package, as its name in the sources folder.
pub fn stored(path: &str) -> Option<&str> {
    let p = path.trim().strip_prefix(INTERNAL)?;
    Some(p.rsplit(['/', '\\']).next().unwrap_or(p))
}

impl Project {
    pub fn read(b: &[u8]) -> Result<Project> {
        let mut z = zip::ZipArchive::new(Cursor::new(b)).map_err(|_| damaged())?;
        if z.len() > limits::ENTRIES {
            return Err(Error::too_large("This project package holds more than 50,000 files, more than this release can work with."));
        }
        let mut files = BTreeMap::new();
        let mut qde: Option<(usize, String, Vec<u8>)> = None;
        let (mut total, mut other) = (0u64, 0);
        for i in 0..z.len() {
            let f = z.by_index(i).map_err(|_| damaged())?;
            if f.is_dir() {
                continue;
            }
            let name = f.name().map_err(|_| damaged())?.replace('\\', "/");
            if unsafe_name(&name) {
                return Err(Error::damaged("This project package names a file outside its own folder, which a sound package never does. It was not opened."));
            }
            let lower = name.to_lowercase();
            let is_qde = lower.ends_with(".qde");
            let source = lower.starts_with("sources/") || lower.contains("/sources/");
            if !is_qde && !source {
                other += 1;
                continue;
            }
            let mut v = Vec::new();
            let left = limits::UNPACKED.saturating_sub(total);
            f.take(left + 1).read_to_end(&mut v).map_err(|_| damaged())?;
            total += v.len() as u64;
            if v.len() as u64 > left {
                return Err(Error::too_large("This project package unpacks to more than 4 GB, more than this release can work with."));
            }
            let last = name.rsplit('/').next().unwrap_or(&name).to_string();
            if is_qde && !source {
                // The standard says project.qde at the top. Any other name is taken when that one is not there.
                let rank = if last.eq_ignore_ascii_case("project.qde") { 0 } else { 1000 } + name.matches('/').count();
                if qde.as_ref().is_none_or(|q| rank < q.0) {
                    qde = Some((rank, last, v));
                }
            } else {
                files.insert(last, v);
            }
        }
        let (_, qde, x) = qde.ok_or_else(|| Error::unsupported("This package holds no project description (project.qde), so it is not a REFI-QDA project."))?;
        let root = xml::parse(&x)?;
        if root.name != "Project" {
            return Err(Error::damaged("The project description in this package does not start as a REFI-QDA project does."));
        }
        let mut p = Project { root, files, qde, ..Default::default() };
        p.notes = schema::tidy(&mut p.root);
        if other > 0 {
            p.notes.push(Finding::lost_all(Topic::Files, "Files in the package outside its sources folder", other));
        }
        fixes::apply(&mut p);
        let bad: usize = {
            let mut n = 0;
            p.root.each(&mut |x| n += if TEXTS.contains(&x.name.as_str()) { p.text(x).map_or(0, |t| t.1) } else { 0 });
            n
        };
        p.notes.extend((bad > 0).then(|| text::unreadable(bad, "UTF-8")));
        Ok(p)
    }

    /// A stored file by name, whatever the case of its letters.
    pub fn file(&self, name: &str) -> Option<(&String, &Vec<u8>)> {
        self.files.get_key_value(name).or_else(|| self.files.iter().find(|f| f.0.eq_ignore_ascii_case(name)))
    }

    /// The words of a text, and how many characters could not be read.
    pub fn text(&self, n: &Node) -> Option<(String, usize)> {
        let kept = n.attr("plainTextPath").and_then(stored).and_then(|f| self.file(f)).map(|f| xml::decode(f.1));
        kept.or_else(|| n.one("PlainTextContent").map(|t| (t.text.clone(), 0)))
    }

    pub fn sources(&self) -> &[Node] {
        self.root.one("Sources").map_or(&[], |s| &s.kids)
    }

    /// "3 documents, 12 codes and 40 codings", or "2 documents and 4 cases" before anything is coded. The code a
    /// new project starts with does not count, and neither do codes that only hold the text of a case.
    pub fn size(&self) -> String {
        let cases = self.case_ids();
        let (mut codes, mut codings) = (0u64, 0u64);
        self.root.each(&mut |x| match x.name.as_str() {
            "Code" => codes += u64::from(!cases.contains(&schema::key(x.id()))),
            "Coding" => codings += u64::from(!x.one("CodeRef").is_some_and(|r| cases.contains(&schema::key(r.target())))),
            _ => {}
        });
        let n = |k: &str| self.root.count(k) as u64;
        if codes <= 1 && codings == 0 && n("Case") > 0 {
            return format!("{} and {}", plural(self.sources().len() as u64, "document", "documents"), plural(n("Case"), "case", "cases"));
        }
        format!("{}, {} and {}", plural(self.sources().len() as u64, "document", "documents"), plural(codes, "code", "codes"), plural(codings, "coding", "codings"))
    }

    /// The project as it will be written, and what that changes.
    pub fn prepare(&self, outside: bool) -> (Project, Vec<Finding>) {
        let mut p = Project { root: self.root.clone(), files: self.files.clone(), qde: "project.qde".into(), notes: Vec::new(), folder: self.folder.clone() };
        let mut out = self.notes.clone();
        let fix = |what: &str, n: usize| (n > 0).then(|| Finding::changed_all(Topic::Fixes, what, n));
        if !self.qde.eq_ignore_ascii_case("project.qde") && !self.qde.is_empty() {
            out.push(Finding::changed_all(Topic::Fixes, format!("The project description was named {}. The standard asks for project.qde", self.qde), 1));
        }
        if let Some(o) = p.root.attr("origin").filter(|o| *o != ORIGIN && !o.is_empty()) {
            out.push(Finding::kept(Topic::Other, format!("The project came from {o}. The new file says Prism Transfer made it"), 1));
        }
        p.root.set("origin", ORIGIN);
        out.extend(p.bring(outside));
        out.extend(fix("Texts kept inside the project description are now files in the package, as some programs need", p.texts_out()));
        out.extend(fix("Stored files were given the ending of their kind", p.endings()));
        out.extend(fix("Names of pictures, PDFs and recordings were given the ending of their file, as some programs need", p.name_endings()));
        out.extend(fix("Selections were given the name of their coder, as some programs need", coders(&mut p.root)));
        let mut lost = 0;
        p.root.each(&mut |n| {
            for a in ["path", "plainTextPath", "richTextPath"] {
                lost += usize::from(n.attr(a).and_then(stored).is_some_and(|f| p.file(f).is_none()));
            }
        });
        if lost > 0 {
            out.push(Finding::kept(Topic::Files, "Files the project names were not in the package you opened. The project still names them", lost));
        }
        let past = p.past_the_end();
        if past > 0 {
            out.push(Finding::kept(Topic::Codings, "Selections that reach past the end of their text were left as they were", past));
        }
        // The order the standard asks for, after the changes above.
        out.extend(schema::tidy(&mut p.root));
        out.extend(fix("The project had no codes, and some programs cannot open one like that. It now has a code named \"New code\", which you can rename or delete", usize::from(p.first_code())));
        (p, out)
    }

    fn case_ids(&self) -> HashSet<String> {
        self.root.one("Cases").map_or(HashSet::new(), |c| c.all("Case").map(|c| schema::key(c.id())).collect())
    }

    /// Writes what each case holds a second time, as codings of a code with the identifier of the case. NVivo takes the
    /// text of a case from there and from nowhere else. Returns how many cases have such a code now.
    pub fn case_codes(&mut self) -> usize {
        let mut held: HashMap<String, Vec<String>> = HashMap::new();
        let mut codes = Vec::new();
        for c in self.root.one("Cases").map(|c| c.all("Case")).into_iter().flatten() {
            let to: Vec<String> = c.kids.iter().filter(|k| k.name == "SourceRef" || k.name == "SelectionRef").map(|r| schema::key(r.target())).collect();
            if to.is_empty() {
                continue;
            }
            for t in to {
                let of = held.entry(t).or_default();
                if !of.iter().any(|g| g == c.id()) {
                    of.push(c.id().into());
                }
            }
            codes.push(Node::new("Code").with("guid", c.id()).with("name", c.attr("name").unwrap_or("")).with("isCodable", "true"));
        }
        let n = codes.len();
        if n == 0 {
            return 0;
        }
        self.root.each_mut(&mut |x| {
            if !is_source(x) && !schema::SELECTIONS.contains(&x.name.as_str()) {
                return;
            }
            let id = x.id().to_string();
            for case in held.get(&schema::key(&id)).into_iter().flatten() {
                let there = x.all("Coding").any(|c| c.one("CodeRef").is_some_and(|r| schema::key(r.target()) == schema::key(case)));
                if !there {
                    x.kids.push(Node::new("Coding").with("guid", guid(&["case text", &id, case])).holding([Node::to("CodeRef", case)]));
                }
            }
        });
        let mut known = HashSet::new();
        self.root.each(&mut |x| {
            if x.name == "Code" {
                known.insert(schema::key(x.id()));
            }
        });
        codes.retain(|c| !known.contains(&schema::key(c.id())));
        match self.root.one_mut("CodeBook").and_then(|b| b.one_mut("Codes")) {
            Some(list) => list.kids.extend(codes),
            None => self.root.kids.push(Node::new("CodeBook").holding([Node::new("Codes").holding(codes)])),
        }
        schema::tidy(&mut self.root);
        n
    }

    /// Gives a project without codes one to start with. The standard does not allow an empty list of codes, and QDA
    /// Miner 6 stops with an error on a project that has no list at all.
    pub(crate) fn first_code(&mut self) -> bool {
        if self.root.count("Code") > 0 {
            return false;
        }
        let id = guid(&["first code", self.root.attr("name").unwrap_or("")]);
        let about = "Prism Transfer added this code because some programs cannot open a project without one. You can rename or delete it.";
        let code = Node::new("Code").with("guid", id).with("name", "New code").with("isCodable", "true").holding([Node::text("Description", about)]);
        self.root.kids.retain(|k| k.name != "CodeBook");
        let at = usize::from(self.root.kids.first().is_some_and(|k| k.name == "Users"));
        self.root.kids.insert(at, Node::new("CodeBook").holding([Node::new("Codes").holding([code])]));
        true
    }

    fn past_the_end(&self) -> usize {
        let mut n = 0;
        self.root.each(&mut |x| {
            if x.one("PlainTextSelection").is_some() {
                if let Some((t, _)) = self.text(x) {
                    let len = t.chars().count() as i64;
                    n += x.all("PlainTextSelection").filter(|s| s.int("endPosition").is_some_and(|e| e > len)).count();
                }
            }
        });
        n
    }

    /// Texts held in the description become files.
    fn texts_out(&mut self) -> usize {
        let Project { root, files, .. } = self;
        let mut made = 0;
        root.each_mut(&mut |n| {
            if !TEXTS.contains(&n.name.as_str()) || n.one("PlainTextContent").is_none() {
                return;
            }
            let there = n.attr("plainTextPath").and_then(stored).is_some_and(|f| files.keys().any(|k| k.eq_ignore_ascii_case(f)));
            if !there {
                let t = n.one("PlainTextContent").map(|t| t.text.clone()).unwrap_or_default();
                let mut name = format!("{}.txt", schema::key(n.id()));
                if files.contains_key(&name) {
                    name = format!("{}.txt", guid(&["text", n.id(), &t]));
                }
                n.set("plainTextPath", format!("{INTERNAL}{name}"));
                files.insert(name, t.into_bytes());
                made += 1;
            }
            n.kids.retain(|k| k.name != "PlainTextContent");
        });
        made
    }

    fn endings(&mut self) -> usize {
        let Project { root, files, .. } = self;
        let mut new: BTreeMap<String, String> = BTreeMap::new();
        root.each_mut(&mut |n| {
            for a in ["path", "currentPath", "plainTextPath", "richTextPath"] {
                let Some(f) = n.attr(a).and_then(stored).filter(|f| ending(f).is_none()) else { continue };
                let Some((f, b)) = files.get_key_value(f) else { continue };
                let Some(e) = kind_of(b).or((a == "plainTextPath").then_some("txt")) else { continue };
                let to = format!("{f}.{e}");
                if !files.contains_key(&to) {
                    new.insert(f.clone(), to.clone());
                    n.set(a, format!("{INTERNAL}{to}"));
                }
            }
        });
        for (from, to) in &new {
            if let Some(b) = files.remove(from) {
                files.insert(to.clone(), b);
            }
        }
        new.len()
    }

    fn name_endings(&mut self) -> usize {
        let mut n = 0;
        for s in self.root.one_mut("Sources").map(|s| s.kids.iter_mut()).into_iter().flatten().filter(|s| s.name != "TextSource") {
            let Some(e) = s.attr("path").or(s.attr("currentPath")).and_then(ending).map(str::to_string) else { continue };
            let name = s.attr("name").unwrap_or("").to_string();
            if !name.is_empty() && !name.to_lowercase().ends_with(&format!(".{}", e.to_lowercase())) {
                s.set("name", format!("{name}.{e}"));
                n += 1;
            }
        }
        n
    }

    /// The folder from which the project names its outside files.
    fn base(&self) -> PathBuf {
        self.root.attr("basePath").and_then(local).filter(|p| on_this_computer(p)).unwrap_or_else(|| self.folder.clone())
    }

    /// The files of this computer that would be copied into the package if the person agrees.
    pub fn outside(&self) -> Vec<PathBuf> {
        let base = self.base();
        let mut out = Vec::new();
        self.root.each(&mut |n| {
            for p in PATHS.iter().filter_map(|a| taken(n, a, &base)) {
                if !out.contains(&p) {
                    out.push(p);
                }
            }
        });
        out
    }

    /// The files outside the package that the project points to, and what happens to them.
    fn bring(&mut self, agreed: bool) -> Vec<Finding> {
        let base = self.base();
        let Project { root, files, .. } = self;
        let mut out = Vec::new();
        let mut left = 0;
        root.each_mut(&mut |n| {
            for a in PATHS {
                if !points_out(n, a) {
                    continue;
                }
                match Some(()).filter(|()| agreed).and_then(|()| taken(n, a, &base)).and_then(|f| Some((std::fs::read(&f).ok()?, f))) {
                    Some((b, f)) => {
                        let shown = crate::xml::clean(&f.file_name().unwrap_or_default().to_string_lossy());
                        let e = f.extension().unwrap_or_default().to_string_lossy().to_lowercase();
                        let name = format!("{}.{e}", guid(&["file", n.id(), a]));
                        n.set(a, format!("{INTERNAL}{name}"));
                        n.unset("currentPath");
                        files.insert(name, b);
                        out.push(Finding::changed(Topic::Files, &shown, "Copied into the package from its place on this computer", 1));
                    }
                    None => left += 1,
                }
            }
        });
        if left > 0 {
            let why = if agreed { "could not be taken in: they are not there, or are on a network, or are of a kind a project does not hold" } else { "were not opened" };
            out.push(Finding::kept(Topic::Files, format!("Files outside the package {why}. The project still points to them"), left));
        }
        out
    }

    pub fn write(&self) -> Result<Vec<u8>> {
        let bad = |_| Error::new(ErrorKind::Io, "The project package could not be made.");
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let o = zip::write::SimpleFileOptions::default().last_modified_time(zip::DateTime::default()).large_file(false);
        let packed = |n: &str| ending(n).is_some_and(|e| ["mp3", "m4a", "mp4", "png", "jpg", "jpeg", "docx", "ogg", "webm", "mkv", "mov", "wma", "flac"].contains(&e.to_lowercase().as_str()));
        z.start_file("project.qde", o).map_err(bad)?;
        z.write_all(xml::write(&self.root, NAMESPACE).as_bytes()).map_err(|_| Error::new(ErrorKind::Io, "The project package could not be made."))?;
        for (n, b) in &self.files {
            let o = if packed(n) { o.compression_method(zip::CompressionMethod::Stored) } else { o };
            z.start_file(format!("sources/{n}"), o).map_err(bad)?;
            z.write_all(b).map_err(|_| Error::new(ErrorKind::Io, "The project package could not be made."))?;
        }
        Ok(z.finish().map_err(bad)?.into_inner())
    }

    /// Reads a new package back. The differences from what was meant, none when it is sound.
    pub fn verify(&self, b: &[u8]) -> Result<Vec<String>> {
        let got = Project::read(b)?;
        let mut out = Vec::new();
        if got.root != self.root {
            out.push("the project description differs".into());
        }
        if got.files != self.files {
            out.push("the stored files differ".into());
        }
        out.extend(got.notes.into_iter().filter(|n| n.kind != Kind::Kept && n.topic != Topic::Text).map(|n| n.what));
        Ok(out)
    }
}

/// The attributes that name a file.
const PATHS: [&str; 3] = ["path", "plainTextPath", "richTextPath"];

/// Whether this attribute names a file outside the package.
fn points_out(n: &Node, a: &str) -> bool {
    n.attr(a).is_some_and(|p| !p.trim().is_empty() && stored(p).is_none())
}

/// The file outside the package that this attribute names, when it is there and of a kind that may be taken in.
fn taken(n: &Node, a: &str, base: &Path) -> Option<PathBuf> {
    let also = n.attr("currentPath").filter(|_| a == "path");
    [n.attr(a).filter(|_| points_out(n, a))?].into_iter().chain(also).filter_map(|p| outside_path(p, base)).filter(|p| p.is_absolute()).filter_map(|p| whole(&p).ok()).find(|p| may_take(p))
}

/// Some readers take the coder from the selection and not from the coding in it. A selection coded by several people
/// becomes one for each, at the same place.
fn coders(root: &mut Node) -> usize {
    let mut n = 0;
    let mut twins: BTreeMap<String, Vec<String>> = BTreeMap::new();
    root.each_mut(&mut |x| {
        let mut i = 0;
        while i < x.kids.len() {
            let s = &mut x.kids[i];
            i += 1;
            if !schema::SELECTIONS.contains(&s.name.as_str()) {
                continue;
            }
            let of = |c: &Node| c.attr("creatingUser").map(str::to_string);
            let mut who: Vec<Option<String>> = Vec::new();
            for c in s.all("Coding") {
                if !who.contains(&of(c)) {
                    who.push(of(c));
                }
            }
            let Some(Some(first)) = who.iter().find(|w| w.is_some()).cloned() else { continue };
            if who.len() < 2 {
                if s.attr("creatingUser") != Some(&first) {
                    s.set("creatingUser", first);
                    n += 1;
                }
                continue;
            }
            let (id, whole) = (s.id().to_string(), s.clone());
            s.set("creatingUser", first.clone());
            // A coding without a coder stays with the first, which the selection cannot speak for.
            s.kids.retain(|c| c.name != "Coding" || of(c).is_none_or(|w| w == first));
            n += 1;
            for w in who.into_iter().flatten().filter(|w| *w != first) {
                let mut t = whole.clone();
                let g = guid(&["coder", &id, &w]);
                twins.entry(schema::key(&id)).or_default().push(g.clone());
                t.set("guid", g);
                t.set("creatingUser", w.clone());
                t.kids.retain(|c| c.name == "Coding" && of(c).as_ref() == Some(&w));
                x.kids.insert(i, t);
                i += 1;
                n += 1;
            }
        }
    });
    if !twins.is_empty() {
        for c in root.one_mut("Cases").map(|c| c.kids.iter_mut()).into_iter().flatten() {
            let more: Vec<Node> = c.all("SelectionRef").filter_map(|r| twins.get(&schema::key(r.target()))).flatten().map(|g| Node::to("SelectionRef", g)).collect();
            c.kids.extend(more);
        }
    }
    n
}

/// The ending for a file by what is in it.
fn kind_of(b: &[u8]) -> Option<&'static str> {
    let has = |at: usize, s: &[u8]| b.get(at..at + s.len()) == Some(s);
    Some(match () {
        _ if has(0, b"%PDF") => "pdf",
        _ if has(0, b"\x89PNG") => "png",
        _ if has(0, b"\xff\xd8\xff") => "jpg",
        _ if has(0, b"GIF8") => "gif",
        _ if has(0, b"BM") && b.len() > 30 => "bmp",
        _ if has(0, b"RIFF") && has(8, b"WAVE") => "wav",
        _ if has(0, b"RIFF") && has(8, b"AVI ") => "avi",
        _ if has(0, b"ID3") || has(0, b"\xff\xfb") => "mp3",
        _ if has(4, b"ftypM4A") => "m4a",
        _ if has(4, b"ftyp") => "mp4",
        _ if has(0, b"OggS") => "ogg",
        _ if has(0, b"\x1a\x45\xdf\xa3") => "webm",
        _ if has(0, b"PK\x03\x04") => "docx",
        _ => return None,
    })
}

/// What `%20` and the like stand for.
pub fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        if let (b'%', Some(h), Some(l)) = (b[i], b.get(i + 1).copied().and_then(hex), b.get(i + 2).copied().and_then(hex)) {
            out.push((h * 16 + l) as u8);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}

/// `absolute:///C:/folder/talk.mp3`, or a plain path, as a path of this computer.
fn local(p: &str) -> Option<PathBuf> {
    let p = p.trim();
    let p = match p.split_once("://") {
        Some(("absolute" | "file", rest)) => unescape(rest),
        Some(_) => return None,
        None => p.to_string(),
    };
    let b = p.as_bytes();
    let p = if b.len() > 2 && b[0] == b'/' && b[2] == b':' { &p[1..] } else { &p };
    Some(PathBuf::from(p))
}

fn outside_path(p: &str, base: &Path) -> Option<PathBuf> {
    match p.trim().strip_prefix("relative://") {
        Some(r) => Some(base.join(unescape(r).trim_start_matches(['/', '\\']))),
        None => local(p),
    }
}

/// The whole path without any "..", from the text of the path alone, so what is checked, shown and used is one place.
/// Windows does this itself. Elsewhere the system leaves the ".." in.
pub fn whole(p: &Path) -> std::io::Result<PathBuf> {
    let p = std::path::absolute(p)?;
    if cfg!(windows) {
        return Ok(p);
    }
    let mut out = PathBuf::new();
    for c in p.components() {
        if c == std::path::Component::ParentDir {
            out.pop();
        } else {
            out.push(c);
        }
    }
    Ok(out)
}

/// A whole path on a drive of this computer. The disk is not asked about any other, since asking about a network place
/// connects to it.
#[cfg(windows)]
fn on_this_computer(p: &Path) -> bool {
    use std::path::{Component, Prefix};
    let Some(Component::Prefix(x)) = p.components().next() else { return false };
    let Prefix::Disk(d) = x.kind() else { return false };
    p.is_absolute() && matches!(drive(d), 2 | 3 | 5 | 6)
}

/// What Windows says a drive is: 2 removable, 3 fixed, 4 network, 5 disc, 6 memory. It does not ask the network.
#[cfg(windows)]
fn drive(letter: u8) -> u32 {
    let root = [u16::from(letter), u16::from(b':'), u16::from(b'\\'), 0];
    // SAFETY: the argument is a pointer to a string that ends in 0 and outlives the call.
    unsafe { windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(root.as_ptr()) }
}

/// Whether using this whole path would connect to another computer. The path is only looked at, never opened.
#[cfg(windows)]
pub fn on_a_network(p: &Path) -> bool {
    use std::path::{Component, Prefix};
    let Some(Component::Prefix(x)) = p.components().next() else { return false };
    match x.kind() {
        Prefix::Disk(d) | Prefix::VerbatimDisk(d) => drive(d) == 4,
        // Shares, and the device names that can lead to one.
        _ => true,
    }
}

/// The folders where a Mac or Linux connects to another computer as soon as a name in them is used. A shared folder that is
/// already connected looks like any other place.
#[cfg(not(windows))]
pub fn on_a_network(p: &Path) -> bool {
    let mut c = p.components().skip(1);
    c.next().is_some_and(|x| ["net", "network"].iter().any(|n| x.as_os_str().eq_ignore_ascii_case(n))) && c.next().is_some()
}

#[cfg(not(windows))]
fn on_this_computer(p: &Path) -> bool {
    p.is_absolute() && !on_a_network(p)
}

/// Only documents, pictures and recordings are taken in, so a project cannot ask for just any file.
fn may_take(p: &Path) -> bool {
    const KINDS: &[&str] = &["txt", "docx", "rtf", "odt", "pdf", "png", "jpg", "jpeg", "gif", "bmp", "tif", "tiff", "mp3", "wav", "m4a", "ogg", "flac", "wma", "aac", "mp4", "avi", "mov", "mkv", "webm", "wmv", "mpg", "mpeg", "m4v"];
    let e = p.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    if !KINDS.contains(&e.as_str()) || !on_this_computer(p) {
        return false;
    }
    // A link on this computer may lead to a network.
    let Ok(real) = std::fs::canonicalize(p) else { return false };
    !real.to_string_lossy().starts_with(r"\\?\UNC") && std::fs::metadata(&real).is_ok_and(|m| m.is_file() && m.len() <= limits::FILE)
}

/// The kinds of source, for the case table and the tests.
pub fn is_source(n: &Node) -> bool {
    SOURCES.contains(&n.name.as_str())
}

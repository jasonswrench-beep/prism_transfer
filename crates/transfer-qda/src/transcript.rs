//! Transcripts: Word and text files with speaker names, and WebVTT and SubRip captions. Each becomes one source, with a
//! selection for each speaker turn and a case for each speaker.

use crate::xml::{self, Node};
use crate::{guid, Project, ORIGIN};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Cursor, Read};
use transfer_model::*;

#[derive(Debug, Clone, PartialEq)]
pub struct Turn {
    pub speaker: Option<String>,
    /// Where the words are, without the speaker's name, in characters from 0 with the end left out.
    pub start: usize,
    pub end: usize,
    /// When it was said, as the file gives it.
    pub time: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Transcript {
    pub name: String,
    pub text: String,
    pub turns: Vec<Turn>,
    pub notes: Vec<Finding>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Word,
    Text,
    Captions,
}

pub fn read(b: &[u8], kind: Kind, name: &str, encoding: Option<&str>) -> Result<Transcript> {
    let mut t = Transcript { name: name.into(), ..Default::default() };
    match kind {
        Kind::Word => {
            t.text = word(b, &mut t.notes)?;
            t.turns = turns(&t.text);
        }
        Kind::Text => {
            t.text = plain(b, encoding, &mut t.notes)?;
            t.turns = turns(&t.text);
        }
        Kind::Captions => {
            let s = plain(b, encoding, &mut t.notes)?;
            captions(&s, &mut t)?;
        }
    }
    if t.text.trim().is_empty() {
        return Err(Error::unsupported("This file holds no words, so there is no transcript to write."));
    }
    let who: HashSet<&String> = t.turns.iter().filter_map(|t| t.speaker.as_ref()).collect();
    if who.is_empty() {
        t.notes.push(Finding::kept(Topic::Cases, "No speaker names such as \"Interviewer:\" were found, so there are no cases for speakers", 1));
    }
    let times = t.turns.iter().filter(|t| t.time.is_some()).count();
    if times > 0 {
        t.notes.push(Finding::kept(Topic::Codings, "The times of the turns are in the descriptions of their selections", times));
    }
    Ok(t)
}

fn plain(b: &[u8], encoding: Option<&str>, notes: &mut Vec<Finding>) -> Result<String> {
    let enc = match encoding {
        Some(e) => encoding_rs::Encoding::for_label(e.as_bytes()).ok_or_else(|| Error::settings(format!("\"{e}\" is not a text encoding this program knows.")))?,
        None if encoding_rs::Encoding::for_bom(b).is_some() || std::str::from_utf8(b).is_ok() => encoding_rs::UTF_8,
        None => {
            notes.push(Finding::kept(Topic::Text, "The text is not UTF-8, so it was read as windows-1252, the usual encoding of older Windows files", 1));
            encoding_rs::WINDOWS_1252
        }
    };
    let (s, used, bad) = enc.decode(b);
    if bad {
        notes.push(text::unreadable(s.matches('\u{fffd}').count(), used.name()));
    }
    Ok(s.replace("\r\n", "\n").replace('\r', "\n").replace('\0', ""))
}

// ---- speakers

/// Words that start lines in the head of a transcript and are never a speaker.
const NOT_SPEAKERS: &[&str] = &[
    "note", "notes", "date", "time", "re", "subject", "transcript", "summary", "topic", "location", "duration", "context", "setting", "warning", "example", "important", "interview", "recording", "title", "name", "age",
    "gender", "from", "to", "cc", "tip", "see", "source", "page", "line", "step", "http", "https", "file", "place",
];

struct Label {
    who: String,
    time: Option<String>,
    /// Where the words start on the line, in bytes.
    rest: usize,
}

/// `m:ss`, `mm:ss` or `h:mm:ss`, with a fraction or without.
fn is_time(s: &str) -> bool {
    let (main, frac) = s.split_once(['.', ',']).unwrap_or((s, "0"));
    let p: Vec<&str> = main.split(':').collect();
    let ok = |s: &str, max| (1..=max).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_digit());
    ok(frac, 3) && (2..=3).contains(&p.len()) && p.iter().all(|x| ok(x, 2)) && p[1..].iter().all(|x| x.parse::<u32>().is_ok_and(|n| n < 60))
}

fn name_like(s: &str) -> bool {
    let words: Vec<&str> = s.split_whitespace().collect();
    let titled = ["Dr.", "Mr.", "Ms.", "Mrs.", "Mx.", "Prof."].iter().any(|t| s.starts_with(t));
    (1..=4).contains(&words.len())
        && s.chars().count() <= 40
        && s.starts_with(char::is_alphanumeric)
        && !s.chars().all(|c| c.is_ascii_digit())
        && !s.contains(['/', '?', '!', ',', ';', '"'])
        && s.matches('.').count() <= usize::from(titled)
        // "Participant 3" is a name and "and then he said" is not.
        && (words.len() == 1 || words.iter().all(|w| w.starts_with(|c: char| !c.is_lowercase())))
}

/// `Name: words`, `[00:01:23] Name: words`, `Name [00:01:23]: words`, or `Name:` alone.
fn label(line: &str) -> Option<Label> {
    let mut at = line.len() - line.trim_start().len();
    let mut time = None;
    let s = &line[at..];
    let (inner, used) = match s.chars().next()? {
        o @ ('[' | '(') => {
            let end = s.find(if o == '[' { ']' } else { ')' })?;
            (s[1..end].trim(), end + 1)
        }
        _ => {
            let end = s.find(char::is_whitespace).unwrap_or(s.len());
            (&s[..end], end)
        }
    };
    if is_time(inner) {
        time = Some(inner.to_string());
        let after = &s[used..];
        at += used + after.len() - after.trim_start_matches(|c: char| c.is_whitespace() || c == '-' || c == '\u{2013}').len();
    }
    let s = &line[at..];
    let mut depth = 0i32;
    let (colon, c) = s.char_indices().find(|(_, c)| {
        depth += i32::from(matches!(c, '[' | '(')) - i32::from(matches!(c, ']' | ')'));
        depth == 0 && matches!(c, ':' | '\u{ff1a}')
    })?;
    let mut who = s[..colon].trim();
    if let Some(o) = who.rfind(['[', '(']).filter(|_| time.is_none() && who.ends_with([']', ')'])) {
        let inner = who[o + 1..who.len() - 1].trim();
        if is_time(inner) {
            time = Some(inner.to_string());
            who = who[..o].trim();
        }
    }
    if !name_like(who) || NOT_SPEAKERS.contains(&who.to_lowercase().as_str()) {
        return None;
    }
    let after = &s[colon + c.len_utf8()..];
    // "http://" and "10:30" are not names.
    if after.starts_with('/') || (who.ends_with(|c: char| c.is_ascii_digit()) && after.starts_with(|c: char| c.is_ascii_digit())) {
        return None;
    }
    let rest = at + colon + c.len_utf8() + after.len() - after.trim_start().len();
    Some(Label { who: who.split_whitespace().collect::<Vec<_>>().join(" "), time, rest })
}

/// Which labels are speakers: one seen twice is, and so is one seen once after that, as in a short exchange. One before
/// it is a line of the heading.
fn speakers(labels: &[Option<Label>]) -> Vec<bool> {
    let keys: Vec<Option<String>> = labels.iter().map(|l| l.as_ref().map(|l| l.who.to_lowercase())).collect();
    let mut n: HashMap<&str, usize> = HashMap::new();
    for k in keys.iter().flatten() {
        *n.entry(k).or_default() += 1;
    }
    let first = keys.iter().position(|k| k.as_ref().is_some_and(|k| n[k.as_str()] > 1));
    keys.iter().enumerate().map(|(i, k)| k.as_ref().is_some_and(|k| n[k.as_str()] > 1 || first.is_some_and(|f| i > f))).collect()
}

/// Whether a text reads as a transcript with speakers.
pub fn has_speakers(text: &str) -> bool {
    let labels: Vec<Option<Label>> = text.lines().map(label).collect();
    speakers(&labels).iter().filter(|x| **x).count() >= 2
}

fn turns(text: &str) -> Vec<Turn> {
    let lines: Vec<&str> = text.split('\n').collect();
    let labels: Vec<Option<Label>> = lines.iter().map(|l| label(l)).collect();
    let ok = speakers(&labels);
    let mut out: Vec<Turn> = Vec::new();
    let mut open: Option<Turn> = None;
    let mut at = 0;
    // The first spelling of a name stands for it.
    let mut spelled: HashMap<String, String> = HashMap::new();
    let mut close = |t: Option<Turn>| out.extend(t.filter(|t| t.end > t.start));
    for ((line, l), ok) in lines.iter().zip(&labels).zip(ok) {
        let mut from = line.len() - line.trim_start().len();
        if let Some(l) = l.as_ref().filter(|_| ok) {
            let who = spelled.entry(l.who.to_lowercase()).or_insert_with(|| l.who.clone()).clone();
            close(open.replace(Turn { speaker: Some(who), start: 0, end: 0, time: l.time.clone() }));
            from = l.rest;
        }
        let words = line[from..].trim_end();
        if let Some(t) = open.as_mut().filter(|_| !words.is_empty()) {
            let start = at + line[..from].chars().count();
            if t.end == 0 {
                t.start = start;
            }
            t.end = start + words.chars().count();
        }
        at += line.chars().count() + 1;
    }
    close(open);
    out
}

// ---- captions

struct Cue {
    from: String,
    to: String,
    who: Option<String>,
    words: String,
}

fn untag(line: &str) -> (String, Option<String>) {
    let (mut out, mut who, mut rest) = (String::new(), None, line);
    while let Some(o) = rest.find('<') {
        let Some(e) = rest[o..].find('>') else { break };
        let tag = &rest[o + 1..o + e];
        // Only what a caption file means by a tag. "<" in the words stays.
        let first = tag.trim_start_matches('/').chars().next().unwrap_or(' ');
        if !(first.is_ascii_alphanumeric()) || tag.len() > 200 {
            out.push_str(&rest[..o + 1]);
            rest = &rest[o + 1..];
            continue;
        }
        out.push_str(&rest[..o]);
        if let Some((t, name)) = tag.split_once(char::is_whitespace) {
            if t == "v" || t.starts_with("v.") {
                who = Some(name.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|n| !n.is_empty());
            }
        }
        rest = &rest[o + e + 1..];
    }
    out.push_str(rest);
    let s = out.replace("&lt;", "<").replace("&gt;", ">").replace("&nbsp;", " ").replace("&lrm;", "").replace("&rlm;", "").replace("&amp;", "&");
    (s.split_whitespace().collect::<Vec<_>>().join(" "), who)
}

fn captions(s: &str, t: &mut Transcript) -> Result<()> {
    let mut cues: Vec<Cue> = Vec::new();
    let mut other = 0;
    let lines: Vec<&str> = s.lines().collect();
    for (k, block) in lines.split(|l| l.trim().is_empty()).filter(|b| !b.is_empty()).enumerate() {
        let timing = block.iter().take(2).position(|l| l.contains("-->"));
        let Some((i, (from, to))) = timing.and_then(|i| Some((i, block[i].split_once("-->")?))) else {
            other += usize::from(k > 0 || !block[0].trim_start_matches('\u{feff}').starts_with("WEBVTT"));
            continue;
        };
        let clock = |s: &str| s.split_whitespace().next().unwrap_or("").replace(',', ".");
        let (from, to) = (clock(from), clock(to));
        if !is_time(&from) && from.matches(':').count() != 2 {
            other += 1;
            continue;
        }
        let mut who = None;
        for line in &block[i + 1..] {
            let (words, voice) = untag(line);
            // A second voice in one caption is a turn of its own.
            let fresh = voice.is_some() && voice != who;
            who = voice.or(who);
            if words.is_empty() {
                continue;
            }
            match cues.last_mut().filter(|c| !fresh && c.from == from && c.to == to && c.who == who && line.as_ptr() != block[i + 1].as_ptr()) {
                Some(c) => {
                    c.words.push(' ');
                    c.words.push_str(&words);
                }
                None => cues.push(Cue { from: from.clone(), to: to.clone(), who: who.clone(), words }),
            }
        }
    }
    if cues.is_empty() {
        return Err(Error::unsupported("No captions were found in this file. A caption file has lines such as 00:00:01.000 --> 00:00:04.000, each followed by words."));
    }
    // "Name: words" counts as in a transcript.
    let labels: Vec<Option<Label>> = cues.iter().map(|c| if c.who.is_none() { label(&c.words) } else { None }).collect();
    let ok = speakers(&labels);
    for ((c, l), ok) in cues.iter_mut().zip(labels).zip(ok) {
        if let Some(l) = l.filter(|_| ok) {
            c.words = c.words[l.rest..].to_string();
            c.who = Some(l.who);
        }
    }
    let mut spelled: HashMap<String, String> = HashMap::new();
    let mut at = 0;
    let mut last: Option<Option<String>> = None;
    let mut to = String::new();
    for c in cues.iter().filter(|c| !c.words.is_empty()) {
        let who = c.who.as_ref().map(|w| spelled.entry(w.to_lowercase()).or_insert_with(|| w.clone()).clone());
        let n = c.words.chars().count();
        if who.is_some() && last.as_ref() == Some(&who) {
            t.text.push(' ');
            t.text.push_str(&c.words);
            at += 1 + n;
            if let Some(turn) = t.turns.last_mut() {
                turn.end = at;
                turn.time = turn.time.take().map(|s| s.replace(&format!(" to {to}"), &format!(" to {}", c.to)));
            }
        } else {
            if at > 0 {
                t.text.push('\n');
                at += 1;
            }
            if let Some(w) = &who {
                t.text.push_str(&format!("{w}: "));
                at += w.chars().count() + 2;
            }
            t.text.push_str(&c.words);
            t.turns.push(Turn { speaker: who.clone(), start: at, end: at + n, time: Some(format!("{} to {}", c.from, c.to)) });
            at += n;
        }
        to = c.to.clone();
        last = Some(who);
    }
    if other > 0 {
        t.notes.push(Finding::lost_all(Topic::Text, "Notes and settings of the caption file that are not captions", other));
    }
    Ok(())
}

// ---- Word

#[derive(Default)]
struct Left {
    deleted: usize,
    pictures: usize,
    boxes: usize,
    feet: usize,
    comments: usize,
    hidden: usize,
    formatted: usize,
}

fn part(z: &mut zip::ZipArchive<Cursor<&[u8]>>, name: &str) -> Result<Option<Vec<u8>>> {
    let damaged = || Error::damaged("This Word file is damaged, or only part of it was copied. Open it in Word, save it again, then open the new file here.");
    let Some(i) = (0..z.len()).find(|i| z.by_index_raw(*i).is_ok_and(|f| f.name().is_ok_and(|n| n.eq_ignore_ascii_case(name)))) else { return Ok(None) };
    let mut v = Vec::new();
    let max = 512 << 20;
    z.by_index(i).map_err(|_| damaged())?.take(max + 1).read_to_end(&mut v).map_err(|_| damaged())?;
    if v.len() as u64 > max {
        return Err(Error::too_large("The text of this Word file unpacks to more than 512 MB, more than this release can work with."));
    }
    Ok(Some(v))
}

fn word(b: &[u8], notes: &mut Vec<Finding>) -> Result<String> {
    let bad = || Error::damaged("This Word file is damaged, or only part of it was copied. Open it in Word, save it again, then open the new file here.");
    let mut z = zip::ZipArchive::new(Cursor::new(b)).map_err(|_| bad())?;
    let doc = part(&mut z, "word/document.xml")?.ok_or_else(bad)?;
    let root = xml::parse(&doc).map_err(|e| if e.message.contains("project") { bad() } else { e })?;
    let mut left = Left::default();
    let mut out = String::new();
    blocks(root.one("body").ok_or_else(bad)?, &mut out, &mut left);
    let heads = z.file_names().filter(|n| n.as_ref().is_ok_and(|n| n.starts_with("word/header") || n.starts_with("word/footer"))).count();
    let mut say = |topic, what: &str, n: usize| notes.extend((n > 0).then(|| Finding::lost_all(topic, what, n)));
    say(Topic::Text, "Formatting such as bold and headings", left.formatted);
    say(Topic::Text, "Footnotes and endnotes", left.feet);
    say(Topic::Text, "Comments", left.comments);
    say(Topic::Text, "Pictures and drawings", left.pictures);
    say(Topic::Text, "Text boxes", left.boxes);
    say(Topic::Text, "Hidden text", left.hidden);
    say(Topic::Text, "Page headers and footers", heads);
    say(Topic::Text, "Words a tracked change took out", left.deleted);
    Ok(out.trim_end().to_string())
}

/// Paragraphs and tables, one line for each paragraph, with a tab between the cells of a row.
fn blocks(n: &Node, out: &mut String, left: &mut Left) {
    for k in &n.kids {
        match k.name.as_str() {
            "p" => {
                if k.one("pPr").and_then(|p| p.one("pStyle")).and_then(|s| s.attr("val")).is_some_and(|v| v.to_lowercase().starts_with("heading") || v == "Title") {
                    left.formatted += 1;
                }
                inline(k, out, left);
                out.push('\n');
            }
            "tbl" => {
                for r in k.all("tr") {
                    let cells: Vec<String> = r
                        .all("tc")
                        .map(|c| {
                            let mut s = String::new();
                            blocks(c, &mut s, left);
                            s.trim_end().replace('\n', " ")
                        })
                        .collect();
                    out.push_str(&cells.join("\t"));
                    out.push('\n');
                }
            }
            "del" | "moveFrom" => left.deleted += 1,
            "sdt" | "sdtContent" | "ins" | "moveTo" | "customXml" => blocks(k, out, left),
            _ => {}
        }
    }
}

fn inline(n: &Node, out: &mut String, left: &mut Left) {
    for k in &n.kids {
        match k.name.as_str() {
            "t" => out.push_str(&k.text.replace(['\n', '\t'], " ")),
            "tab" => out.push('\t'),
            "br" | "cr" if matches!(k.attr("type"), None | Some("textWrapping")) => out.push('\n'),
            "noBreakHyphen" => out.push('\u{2011}'),
            "footnoteReference" | "endnoteReference" => left.feet += 1,
            "commentReference" => left.comments += 1,
            "drawing" | "pict" | "object" | "AlternateContent" => {
                if k.count("txbxContent") > 0 { left.boxes += 1 } else { left.pictures += 1 }
            }
            "del" | "moveFrom" => left.deleted += 1,
            "r" => {
                let on = |e: &str| k.one("rPr").and_then(|p| p.one(e)).is_some_and(|x| !matches!(x.attr("val"), Some("0" | "false" | "off" | "none")));
                if on("vanish") {
                    left.hidden += 1;
                    continue;
                }
                left.formatted += usize::from(on("b") || on("i") || on("u"));
                inline(k, out, left);
            }
            "ins" | "moveTo" | "hyperlink" | "smartTag" | "sdt" | "sdtContent" | "fldSimple" | "customXml" | "dir" | "bdo" => inline(k, out, left),
            _ => {}
        }
    }
}

// ---- the project

/// One project from one transcript or several: a source for each, and a case for each speaker. The same name in two
/// transcripts makes two cases, since "Interviewer" and "P1" need not be the same person.
pub fn project(list: &[Transcript], name: &str) -> Project {
    let mut p = Project { qde: "project.qde".into(), ..Default::default() };
    let mut seen: BTreeMap<String, HashSet<usize>> = BTreeMap::new();
    for (i, t) in list.iter().enumerate() {
        for w in t.turns.iter().filter_map(|t| t.speaker.as_ref()) {
            seen.entry(w.to_lowercase()).or_default().insert(i);
        }
    }
    let shared = seen.values().filter(|v| v.len() > 1).count();
    let mut sources = Vec::new();
    let mut cases: Vec<Node> = Vec::new();
    for (i, t) in list.iter().enumerate() {
        let n = i.to_string();
        let id = guid(&["transcript", &n, &t.name, &t.text]);
        let mut s = Node::new("TextSource").with("guid", id.clone()).with("name", xml::clean(&t.name)).with("plainTextPath", format!("internal://{id}.txt"));
        p.files.insert(format!("{id}.txt"), t.text.clone().into_bytes());
        let chars: Vec<char> = t.text.chars().collect();
        let mut of: Vec<(String, Vec<Node>)> = Vec::new();
        for (k, turn) in t.turns.iter().enumerate() {
            let g = guid(&["turn", &id, &k.to_string()]);
            let words: String = chars[turn.start..turn.end.min(turn.start + 60)].iter().collect();
            let label = words.split_whitespace().collect::<Vec<_>>().join(" ");
            let mut sel = Node::new("PlainTextSelection").with("guid", g.clone()).with("name", xml::clean(&label)).with("startPosition", turn.start.to_string()).with("endPosition", turn.end.to_string());
            sel.kids.extend(turn.time.as_ref().map(|t| Node::text("Description", format!("Time: {t}"))));
            s.kids.push(sel);
            if let Some(w) = &turn.speaker {
                let r = Node::to("SelectionRef", &g);
                match of.iter_mut().find(|o| o.0 == *w) {
                    Some(o) => o.1.push(r),
                    None => of.push((w.clone(), vec![r])),
                }
            }
        }
        for (w, refs) in of {
            let both = seen.get(&w.to_lowercase()).is_some_and(|v| v.len() > 1);
            let shown = if both { format!("{w} ({})", t.name) } else { w.clone() };
            cases.push(Node::new("Case").with("guid", guid(&["speaker", &id, &w])).with("name", xml::clean(&shown)).holding(refs));
        }
        sources.push(s);
        p.notes.extend(t.notes.iter().map(|f| Finding { subject: if list.len() > 1 { Some(t.name.clone()) } else { None }, ..f.clone() }));
    }
    p.root = Node::new("Project").with("name", xml::clean(name)).with("origin", ORIGIN);
    if !cases.is_empty() {
        p.notes.push(Finding::kept(Topic::Cases, "Each speaker is a case that holds their turns", cases.len()));
        p.root.kids.push(Node::new("Cases").holding(cases));
    }
    p.root.kids.push(Node::new("Sources").holding(sources));
    if p.first_code() {
        p.notes.push(Finding::kept(Topic::Codes, "The project has one code to start with, \"New code\", because some programs cannot open a project without any. You can rename or delete it", 1));
    }
    if shared > 0 {
        p.notes.push(Finding::kept(Topic::Cases, "Speaker names found in several transcripts are a case for each transcript, since they may be different people", shared));
    }
    p
}

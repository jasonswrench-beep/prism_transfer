//! What the REFI-QDA standard allows, as a table, and the pass that brings a tree in line with it: elements in order,
//! values of the right kind, no pointer to something that is not there. Whatever is taken out is counted.

use crate::guid;
use crate::xml::Node;
use std::collections::{BTreeMap, HashSet};
use transfer_model::{Finding, Topic};

/// An element's children in order (`?` at most one, `*` any number, `+` the element goes when it has none, `!` the same,
/// and at most one) and its attributes (`:g` identifier, `:u` a user, `:r` a pointer, `:t` date and time, `:i` whole number,
/// `:b` true or false, `:c` color, `:w` one of the listed words; `!` when it has to be there).
struct Rule {
    kids: &'static str,
    attrs: &'static str,
}

const TEXT_KIDS: &str = "Description? PlainTextContent? PlainTextSelection* Coding* NoteRef* VariableValue*";
const TEXT_ATTRS: &str = "guid!:g name richTextPath plainTextPath creatingUser:u creationDateTime:t modifyingUser:u modifiedDateTime:t";
const FILE_ATTRS: &str = "guid!:g name path currentPath creatingUser:u creationDateTime:t modifyingUser:u modifiedDateTime:t";
const DIRECTION: &str = "Associative OneWay Bidirectional";
const TYPES: &str = "Text Boolean Integer Float Date DateTime";
const SHAPES: &str = "Person Oval Rectangle RoundedRectangle Star LeftTriangle RightTriangle UpTriangle DownTriangle Note";
const LINES: &str = "dotted dashed solid";
const VALUES: &[&str] = &["TextValue", "BooleanValue", "IntegerValue", "FloatValue", "DateValue", "DateTimeValue"];
pub const SOURCES: &[&str] = &["TextSource", "PictureSource", "PDFSource", "AudioSource", "VideoSource"];
/// Elements that are a text with its own selections.
pub const TEXTS: &[&str] = &["TextSource", "Note", "Representation", "TextDescription", "Transcript"];
pub const SELECTIONS: &[&str] = &["PlainTextSelection", "PictureSelection", "PDFSelection", "AudioSelection", "VideoSelection", "TranscriptSelection"];

fn rule(name: &str) -> Option<Rule> {
    let r = |kids, attrs| Some(Rule { kids, attrs });
    match name {
        "Project" => r(
            "Users? CodeBook? Variables? Cases? Sources? Notes? Links? Sets? Graphs? Description? NoteRef*",
            "name! origin creatingUserGUID:u creationDateTime:t modifyingUserGUID:u modifiedDateTime:t basePath",
        ),
        "Users" => r("User+", ""),
        "User" => r("", "guid!:g name id"),
        "CodeBook" => r("Codes!", ""),
        // The first element of a codebook file, which is not the element of that name in a project.
        "CodeBook file" => r("Codes! Sets?", "origin"),
        "Codes" => r("Code+", ""),
        "Code" => r("Description? NoteRef* Code*", "guid!:g name! isCodable!:b color:c"),
        "Cases" => r("Case+", ""),
        "Case" => r("Description? CodeRef* VariableValue* SourceRef* SelectionRef*", "guid!:g name"),
        "Variables" => r("Variable+", ""),
        "Variable" => r("Description?", "guid!:g name! typeOfVariable!:w"),
        "VariableValue" => r("VariableRef! TextValue? BooleanValue? IntegerValue? FloatValue? DateValue? DateTimeValue?", ""),
        "Sets" => r("Set+", ""),
        "Set" => r("Description? MemberCode* MemberSource* MemberNote*", "guid!:g name!"),
        "Sources" => r("TextSource+ PictureSource+ PDFSource+ AudioSource+ VideoSource+", ""),
        "TextSource" | "Note" | "Representation" | "TextDescription" => r(TEXT_KIDS, TEXT_ATTRS),
        "PlainTextSelection" => r("Description? Coding* NoteRef*", "guid!:g name startPosition!:i endPosition!:i creatingUser:u creationDateTime:t modifyingUser:u modifiedDateTime:t"),
        "PictureSource" => r("Description? TextDescription? PictureSelection* Coding* NoteRef* VariableValue*", FILE_ATTRS),
        "PictureSelection" => r("Description? Coding* NoteRef*", "guid!:g name firstX!:i firstY!:i secondX!:i secondY!:i creatingUser:u creationDateTime:t modifyingUser:u modifiedDateTime:t"),
        "PDFSource" => r("Description? PDFSelection* Representation? Coding* NoteRef* VariableValue*", FILE_ATTRS),
        "PDFSelection" => r("Description? Representation? Coding* NoteRef*", "guid!:g name page!:i firstX!:i firstY!:i secondX!:i secondY!:i creatingUser:u creationDateTime:t modifyingUser:u modifiedDateTime:t"),
        "AudioSource" => r("Description? Transcript* AudioSelection* Coding* NoteRef* VariableValue*", FILE_ATTRS),
        "VideoSource" => r("Description? Transcript* VideoSelection* Coding* NoteRef* VariableValue*", FILE_ATTRS),
        "AudioSelection" | "VideoSelection" => r("Description? Coding* NoteRef*", "guid!:g name begin!:i end!:i creatingUser:u creationDateTime:t modifyingUser:u modifiedDateTime:t"),
        "Transcript" => r("Description? PlainTextContent? SyncPoint* TranscriptSelection* NoteRef*", TEXT_ATTRS),
        "TranscriptSelection" => r("Description? Coding* NoteRef*", "guid!:g name fromSyncPoint:r toSyncPoint:r creatingUser:u creationDateTime:t modifyingUser:u modifiedDateTime:t"),
        "SyncPoint" => r("", "guid!:g timeStamp:i position:i"),
        "Coding" => r("CodeRef! NoteRef*", "guid!:g creatingUser:u creationDateTime:t"),
        "Notes" => r("Note+", ""),
        "Links" => r("Link+", ""),
        "Link" => r("NoteRef*", "guid!:g name direction:w color:c originGUID:r targetGUID:r"),
        "Graphs" => r("Graph+", ""),
        "Graph" => r("Vertex* Edge*", "guid!:g name"),
        "Vertex" => r("", "guid!:g representedGUID:r name firstX!:i firstY!:i secondX:i secondY:i shape:w color:c"),
        "Edge" => r("", "guid!:g representedGUID:r name sourceVertex!:r targetVertex!:r color:c direction:w lineStyle:w"),
        "NoteRef" | "CodeRef" | "SourceRef" | "SelectionRef" | "VariableRef" | "MemberCode" | "MemberSource" | "MemberNote" => r("", "targetGUID!:r"),
        "Description" | "PlainTextContent" => r("", ""),
        n if VALUES.contains(&n) => r("", ""),
        _ => None,
    }
}

fn holds_text(name: &str) -> bool {
    matches!(name, "Description" | "PlainTextContent") || VALUES.contains(&name)
}

fn words(attr: &str) -> &'static str {
    match attr {
        "typeOfVariable" => TYPES,
        "shape" => SHAPES,
        "lineStyle" => LINES,
        _ => DIRECTION,
    }
}

pub fn is_guid(s: &str) -> bool {
    let s = s.strip_prefix('{').and_then(|s| s.strip_suffix('}')).unwrap_or(s);
    s.len() == 36 && s.char_indices().all(|(i, c)| if [8, 13, 18, 23].contains(&i) { c == '-' } else { c.is_ascii_hexdigit() })
}

/// Identifiers are the same whatever their case and with or without braces.
pub fn key(g: &str) -> String {
    g.trim().trim_start_matches('{').trim_end_matches('}').to_ascii_lowercase()
}

fn zone(s: &str) -> bool {
    let b = s.as_bytes();
    s.is_empty() || s == "Z" || (b.len() == 6 && (b[0] == b'+' || b[0] == b'-') && b[3] == b':' && [1, 2, 4, 5].iter().all(|i| b[*i].is_ascii_digit()))
}

/// A date as XML writes one, without its time zone.
pub fn date_part(s: &str) -> Option<&str> {
    let d = s.get(..10)?;
    (transfer_model::dates::parse_date(d).is_some() && d.as_bytes()[4] == b'-' && zone(&s[10..])).then_some(d)
}

/// A date and time as XML writes one, without its time zone.
pub fn moment_part(s: &str) -> Option<&str> {
    let b = s.as_bytes();
    if b.len() < 19 || !s.is_ascii() || b[10] != b'T' || b[13] != b':' || b[16] != b':' || date_part(&s[..10]).is_none() {
        return None;
    }
    let mut end = 19;
    if b.get(19) == Some(&b'.') {
        end = 20 + b[20..].iter().take_while(|c| c.is_ascii_digit()).count();
        if end == 20 {
            return None;
        }
    }
    let n = |i: usize| s[i..i + 2].parse::<u32>().ok().filter(|_| b[i].is_ascii_digit());
    (n(11)? < 24 && n(14)? < 60 && n(17)? < 60 && zone(&s[end..])).then_some(&s[..end])
}

fn decimal(s: &str) -> bool {
    let t = s.strip_prefix(['+', '-']).unwrap_or(s);
    t.bytes().any(|c| c.is_ascii_digit()) && t.bytes().all(|c| c.is_ascii_digit() || c == b'.') && t.matches('.').count() < 2
}

fn whole(s: &str) -> Option<String> {
    if s.parse::<i64>().is_ok() {
        return Some(s.to_string());
    }
    let x: f64 = s.parse().ok()?;
    (x.is_finite() && x.abs() < 9e15).then(|| (x.round() as i64).to_string())
}

/// The value in the form the standard wants, or nothing when it is not of that kind.
fn fit(name: &str, kind: &str, v: &str) -> Option<String> {
    let t = v.trim();
    match kind {
        "g" | "u" | "r" => Some(if is_guid(t) { t.into() } else { guid(&["id", t]) }).filter(|_| !t.is_empty()),
        "i" => whole(t),
        "b" => match t.to_ascii_lowercase().as_str() {
            "true" | "1" => Some("true".into()),
            "false" | "0" => Some("false".into()),
            _ => None,
        },
        "t" => {
            let s = if t.as_bytes().get(10) == Some(&b' ') { format!("{}T{}", &t[..10], &t[11..]) } else { t.to_string() };
            moment_part(&s).is_some().then_some(s)
        }
        "c" => {
            let h = t.strip_prefix('#')?;
            ((h.len() == 3 || h.len() == 6) && h.bytes().all(|c| c.is_ascii_hexdigit())).then(|| t.to_string())
        }
        "w" => words(name).split(' ').find(|w| w.eq_ignore_ascii_case(t)).map(str::to_string),
        _ => Some(v.into()),
    }
}

#[derive(Default)]
struct Tally {
    unknown: BTreeMap<String, usize>,
    unread: BTreeMap<String, usize>,
    dangling: BTreeMap<String, usize>,
    extra: BTreeMap<String, usize>,
    as_text: usize,
    made: usize,
}

fn bump(m: &mut BTreeMap<String, usize>, k: impl Into<String>) {
    *m.entry(k.into()).or_default() += 1;
}

fn shape(n: &mut Node, as_name: &str, path: &str, t: &mut Tally) {
    let Some(r) = rule(as_name) else { return };
    // attributes
    let given = std::mem::take(&mut n.attrs);
    for spec in r.attrs.split(' ').filter(|s| !s.is_empty()) {
        let (a, kind) = spec.split_once(':').unwrap_or((spec, "s"));
        let must = a.ends_with('!');
        let a = a.trim_end_matches('!');
        let was = given.iter().find(|g| g.0 == a).map(|g| g.1.as_str());
        let v = was.and_then(|v| fit(a, kind, v));
        if v.is_none() && was.is_some_and(|w| !w.trim().is_empty()) {
            bump(&mut t.unread, format!("{as_name} {a}"));
        }
        let v = v.or_else(|| {
            must.then(|| match (a, kind) {
                (_, "g") => {
                    t.made += 1;
                    guid(&["made", path])
                }
                ("isCodable", _) => "true".into(),
                ("typeOfVariable", _) => "Text".into(),
                ("name", _) => "Untitled".into(),
                _ => String::new(),
            })
        });
        if let Some(v) = v {
            n.attrs.push((a.into(), v));
        }
    }
    for (a, _) in given.iter().filter(|g| !r.attrs.split(' ').any(|s| s.split([':', '!']).next() == Some(&g.0))) {
        bump(&mut t.unknown, format!("{} attribute of {}", a, as_name));
    }
    // children
    let allowed: Vec<(&str, char)> = r.kids.split(' ').filter(|s| !s.is_empty()).map(|s| (&s[..s.len() - 1], s.chars().last().unwrap_or('*'))).collect();
    let mut seen: HashSet<String> = HashSet::new();
    n.kids.retain(|k| match allowed.iter().find(|a| a.0 == k.name) {
        None => {
            bump(&mut t.unknown, k.name.clone());
            false
        }
        Some((_, '?' | '!')) if !seen.insert(k.name.clone()) => {
            bump(&mut t.extra, format!("{} in {}", k.name, as_name));
            false
        }
        _ => true,
    });
    if n.name != "Sources" {
        n.kids.sort_by_key(|k| allowed.iter().position(|a| a.0 == k.name));
    }
    if !holds_text(&n.name) {
        if !n.text.trim().is_empty() {
            bump(&mut t.unknown, format!("Loose text in {as_name}"));
        }
        n.text.clear();
    }
    if n.name == "VariableValue" {
        value(n, t);
    }
    for (i, k) in n.kids.iter_mut().enumerate() {
        let name = k.name.clone();
        shape(k, &name, &format!("{path}/{name}{i}"), t);
    }
    // A selection without its place is of no use.
    n.kids.retain(|k| {
        let placed = rule(&k.name).is_none_or(|r| r.attrs.split(' ').filter_map(|s| s.strip_suffix("!:i")).all(|a| k.attr(a).is_some_and(|v| !v.is_empty())));
        if !placed {
            bump(&mut t.unread, format!("{} without a place", k.name));
        }
        placed
    });
}

fn value(n: &mut Node, t: &mut Tally) {
    let mut first = true;
    n.kids.retain(|k| {
        let v = VALUES.contains(&k.name.as_str());
        let keep = !v || first;
        first &= !v;
        if !keep {
            bump(&mut t.extra, "Second value of one variable");
        }
        keep
    });
    let Some(k) = n.kids.iter_mut().find(|k| VALUES.contains(&k.name.as_str())) else { return };
    let s = k.text.trim().to_string();
    let ok = match k.name.as_str() {
        "TextValue" => return,
        "BooleanValue" => fit("", "b", &s),
        "IntegerValue" => s.parse::<i128>().is_ok().then_some(s.clone()),
        "FloatValue" if decimal(&s) => Some(s.clone()),
        "FloatValue" => s.parse::<f64>().ok().filter(|x| x.is_finite()).map(transfer_model::fmt_num),
        "DateValue" => date_part(&s).map(|_| s.clone()),
        _ => fit("", "t", &s),
    };
    match ok {
        Some(v) => k.text = v,
        None if s.is_empty() => n.kids.retain(|k| !VALUES.contains(&k.name.as_str())),
        None => {
            k.name = "TextValue".into();
            t.as_text += 1;
        }
    }
}

/// Takes out pointers to things that are not there, and what is left empty by it. True when something went.
fn point(n: &mut Node, known: &HashSet<String>, users: &HashSet<String>, t: &mut Tally) -> bool {
    let mut changed = false;
    let r = rule(&n.name);
    if let Some(r) = &r {
        for spec in r.attrs.split(' ') {
            let Some((a, kind @ ("u" | "r"))) = spec.split_once(':') else { continue };
            let set = if kind == "u" { users } else { known };
            // An element whose pointer has to be there goes whole, below.
            if !a.ends_with('!') && n.attr(a).is_some_and(|v| !set.contains(&key(v))) {
                n.unset(a);
                bump(&mut t.dangling, if kind == "u" { "User".to_string() } else { format!("{} {a}", n.name) });
                changed = true;
            }
        }
    }
    for k in &mut n.kids {
        changed |= point(k, known, users, t);
    }
    let before = n.kids.len();
    n.kids.retain(|k| {
        let Some(r) = rule(&k.name) else { return true };
        let whole = r.attrs.split(' ').filter_map(|s| s.strip_suffix("!:r")).all(|a| k.attr(a).is_some_and(|v| known.contains(&key(v))))
            && !(k.name == "Link" && (k.attr("originGUID").is_none() || k.attr("targetGUID").is_none()));
        if !whole {
            bump(&mut t.dangling, k.name.clone());
        }
        whole && !hollow(k)
    });
    changed || n.kids.len() != before
}

/// An element that has to hold something and does not.
fn hollow(n: &Node) -> bool {
    let Some(r) = rule(&n.name) else { return false };
    let need: Vec<&str> = r.kids.split(' ').filter(|s| s.ends_with(['+', '!'])).map(|s| &s[..s.len() - 1]).collect();
    !need.is_empty() && !n.kids.iter().any(|k| need.contains(&k.name.as_str()))
}

fn plain(k: &str) -> String {
    let s = match k {
        "NoteRef" | "MemberNote" => "Links to notes",
        "CodeRef" | "MemberCode" => "Codings and set entries of codes",
        "SourceRef" | "MemberSource" => "Case and set entries of sources",
        "SelectionRef" => "Case entries of selections",
        "VariableRef" => "Values of variables",
        "User" => "Names of users on items",
        "Link" => "Links between items",
        "Edge" => "Lines of a diagram",
        _ => return format!("Pointers ({k})"),
    };
    s.into()
}

/// Brings a project or a codebook in line with the standard. The findings say what went.
pub fn tidy(root: &mut Node) -> Vec<Finding> {
    let mut t = Tally::default();
    let book = root.name == "CodeBook";
    let top = if book { "CodeBook file" } else { "Project" };
    shape(root, top, "", &mut t);
    root.kids.retain(|k| !hollow(k));
    loop {
        let (mut known, mut users) = (HashSet::new(), HashSet::new());
        root.each(&mut |n| {
            if let Some(g) = n.attr("guid") {
                known.insert(key(g));
                if n.name == "User" {
                    users.insert(key(g));
                }
            }
        });
        // The first element of a codebook has the name of another element, and no pointers.
        let name = std::mem::take(&mut root.name);
        root.name = if book { String::new() } else { name.clone() };
        let again = point(root, &known, &users, &mut t);
        root.name = name;
        if !again {
            break;
        }
    }
    let mut out = Vec::new();
    for (k, n) in t.unknown {
        out.push(Finding::lost_all(Topic::Structure, format!("Items the REFI-QDA standard has no place for: {k}"), n));
    }
    for (k, n) in t.unread {
        out.push(Finding::lost_all(Topic::Structure, format!("Details that are not in the form the standard asks for: {k}"), n));
    }
    for (k, n) in t.extra {
        out.push(Finding::lost_all(Topic::Structure, format!("Repeated items where the standard allows one: {k}"), n));
    }
    for (k, n) in t.dangling {
        out.push(Finding::lost_all(Topic::Structure, format!("{} that point to something the file does not hold", plain(&k)), n));
    }
    if t.as_text > 0 {
        out.push(Finding::changed_all(Topic::Cases, "Values of variables that did not fit their type were kept as text", t.as_text));
    }
    if t.made > 0 {
        out.push(Finding::changed_all(Topic::Fixes, "Items without an identifier were given one", t.made));
    }
    out
}

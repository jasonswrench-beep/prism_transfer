//! One row per case: its variables, how many sources it holds, and for each code whether and how often it was used.

use crate::codebook::{codes, paths, SEP};
use crate::project::Project;
use crate::schema::{self, key};
use crate::xml::Node;
use std::collections::{BTreeMap, HashMap, HashSet};
use transfer_model::*;

/// Where a coding or a selection is, inside its source. `Text` is a stretch of one text; `Area` a rectangle on a page.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Place {
    Whole,
    Text(String, i64, i64),
    Area(i64, i64, i64, i64, i64),
    Time(i64, i64),
}

impl Place {
    fn holds(&self, o: &Place) -> bool {
        match (self, o) {
            (Place::Whole, _) => true,
            (Place::Text(t, a, b), Place::Text(u, c, d)) => t == u && a <= c && d <= b,
            (Place::Area(p, a, b, c, d), Place::Area(q, e, f, g, h)) => p == q && a <= e && b <= f && g <= c && h <= d,
            (Place::Time(a, b), Place::Time(c, d)) => a <= c && d <= b,
            _ => false,
        }
    }
}

struct Coded {
    code: usize,
    source: usize,
    place: Place,
}

#[derive(Default)]
struct Found {
    codings: Vec<Coded>,
    selections: HashMap<String, (usize, Place)>,
    unplaced: usize,
    unknown: usize,
}

fn place(s: &Node, text: &str, sync: &HashMap<String, (Option<i64>, Option<i64>)>) -> Option<Place> {
    let area = |page| {
        let v = [s.int("firstX")?, s.int("firstY")?, s.int("secondX")?, s.int("secondY")?];
        Some(Place::Area(page, v[0].min(v[2]), v[1].min(v[3]), v[0].max(v[2]), v[1].max(v[3])))
    };
    match s.name.as_str() {
        "PlainTextSelection" => Some(Place::Text(text.into(), s.int("startPosition")?, s.int("endPosition")?)),
        "PictureSelection" => area(0),
        "PDFSelection" => area(s.int("page")?),
        "AudioSelection" | "VideoSelection" => Some(Place::Time(s.int("begin")?, s.int("end")?)),
        "TranscriptSelection" => {
            let of = |a: &str| s.attr(a).and_then(|g| sync.get(&key(g))).copied();
            let (a, b) = (of("fromSyncPoint")?, of("toSyncPoint")?);
            match (a.0, b.0, a.1, b.1) {
                (Some(x), Some(y), ..) => Some(Place::Text(text.into(), x.min(y), x.max(y))),
                (_, _, Some(x), Some(y)) => Some(Place::Time(x.min(y), x.max(y))),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Goes through a source, or a text inside one.
fn walk(n: &Node, source: usize, by: &HashMap<String, usize>, f: &mut Found) {
    let sync: HashMap<String, (Option<i64>, Option<i64>)> = n.all("SyncPoint").map(|s| (key(s.id()), (s.int("position"), s.int("timeStamp")))).collect();
    let text = key(n.id());
    let take = |c: &Node, p: Option<Place>, f: &mut Found| match (c.one("CodeRef").and_then(|r| by.get(&key(r.target()))), p) {
        (Some(&code), Some(place)) => f.codings.push(Coded { code, source, place }),
        (None, _) => f.unknown += 1,
        (_, None) => f.unplaced += 1,
    };
    for k in &n.kids {
        if k.name == "Coding" {
            take(k, Some(Place::Whole), f);
        } else if schema::SELECTIONS.contains(&k.name.as_str()) {
            let p = place(k, &text, &sync);
            if let Some(p) = &p {
                f.selections.insert(key(k.id()), (source, p.clone()));
            }
            for c in k.all("Coding") {
                take(c, p.clone(), f);
            }
            for t in k.all("Representation") {
                walk(t, source, by, f);
            }
        } else if schema::TEXTS.contains(&k.name.as_str()) {
            walk(k, source, by, f);
        }
    }
}

struct Row {
    id: String,
    name: String,
    sources: Vec<usize>,
    parts: Vec<(usize, Place)>,
    values: HashMap<String, String>,
}

/// The value of a variable on a case or a source, by the variable.
fn values(n: &Node, lost: &mut usize) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for v in n.all("VariableValue") {
        let Some(var) = v.one("VariableRef").map(|r| key(r.target())) else { continue };
        let Some(x) = v.kids.iter().find(|k| k.name != "VariableRef").map(|k| k.text.clone()).filter(|t| !t.is_empty()) else { continue };
        if out.iter().any(|o| o.0 == var) {
            *lost += 1;
        } else {
            out.push((var, x));
        }
    }
    out
}

/// The column of a variable, by its type in the project. One that does not fit its type is text.
fn column(v: &Node, cells: Vec<Option<String>>, notes: &mut Vec<Finding>) -> Column {
    let name = v.attr("name").unwrap_or("").trim();
    let kind = v.attr("typeOfVariable").unwrap_or("Text");
    let read = |s: &str| -> Option<f64> {
        let s = s.trim();
        match kind {
            "Boolean" => match s.to_ascii_lowercase().as_str() {
                "true" | "1" => Some(1.0),
                "false" | "0" => Some(0.0),
                _ => None,
            },
            "Integer" | "Float" => s.parse().ok().filter(|x: &f64| x.is_finite()),
            "Date" => dates::parse_date(schema::date_part(s)?),
            "DateTime" => dates::parse_datetime(schema::moment_part(s)?),
            _ => None,
        }
    };
    let nums: Option<Vec<f64>> = if kind == "Text" { None } else { cells.iter().map(|c| c.as_deref().map_or(Some(f64::NAN), read)).collect() };
    let mut col = match nums {
        Some(v) => {
            if matches!(kind, "Date" | "DateTime") {
                let zones = cells.iter().flatten().filter(|s| s.ends_with('Z') || s.get(10..).is_some_and(|t| t.contains(['+', '-']))).count();
                notes.extend((zones > 0).then(|| Finding::lost(Topic::Dates, name, "Time zones. The dates and times are as the project wrote them", zones)));
            }
            let mut c = Column::num(name, v);
            match kind {
                "Boolean" => {
                    c.var.level = Some(Level::Nominal);
                    c.var.value_labels = vec![ValueLabel { value: Scalar::Num(0.0), label: "No".into() }, ValueLabel { value: Scalar::Num(1.0), label: "Yes".into() }];
                }
                "Date" => c.var.var_type = VarType::Date,
                "DateTime" => c.var.var_type = VarType::DateTime,
                _ => c.var.level = Some(Level::Scale),
            }
            let big = c.nums().map_or(0, |v| v.iter().filter(|x| x.abs() > 9_007_199_254_740_992.0).count());
            notes.extend((big > 0 && kind == "Integer").then(|| Finding::lost(Topic::Numbers, name, "Whole numbers past 9,007,199,254,740,992 may lose their last digits", big)));
            c
        }
        None => {
            if kind != "Text" {
                notes.push(Finding::changed(Topic::Cases, name, "Kept as text, because some values do not fit the type the project gives it", 1));
            }
            Column::text(name, cells)
        }
    };
    col.var.label = v.one("Description").map(|d| d.text.split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default();
    col
}

pub fn table(p: &Project, name: &str) -> Result<Dataset> {
    let root = &p.root;
    let codes = codes(root);
    let full = paths(&codes);
    let by: HashMap<String, usize> = codes.iter().enumerate().map(|(i, c)| (c.guid.clone(), i)).collect();
    let sources = p.sources();
    let index: HashMap<String, usize> = sources.iter().enumerate().map(|(i, s)| (key(s.id()), i)).collect();
    let mut f = Found::default();
    for (i, s) in sources.iter().enumerate() {
        walk(s, i, &by, &mut f);
    }
    let mut notes = p.notes.clone();
    let mut second = 0;
    let of_source: Vec<Vec<(String, String)>> = sources.iter().map(|s| values(s, &mut second)).collect();
    let cases: Vec<&Node> = root.one("Cases").map_or(Vec::new(), |c| c.all("Case").collect());
    // NVivo keeps the text of a case as a code with the identifier of the case. Its codings say what the case holds.
    let doubles: HashSet<usize> = cases.iter().filter_map(|c| by.get(&key(c.id()))).copied().collect();
    let (text_of_cases, codings): (Vec<Coded>, Vec<Coded>) = std::mem::take(&mut f.codings).into_iter().partition(|c| doubles.contains(&c.code));
    f.codings = codings;
    let mut own: HashMap<usize, Vec<Coded>> = HashMap::new();
    for c in text_of_cases {
        own.entry(c.code).or_default().push(c);
    }
    notes.extend((!doubles.is_empty()).then(|| Finding::kept(Topic::Cases, "Codes that hold the text of a case, as NVivo writes them, are used as the case and not as a code", doubles.len())));
    let mut rows: Vec<Row> = Vec::new();
    let mut unused: HashSet<usize> = HashSet::new();
    for c in &cases {
        let mut held: Vec<usize> = c.all("SourceRef").filter_map(|r| index.get(&key(r.target()))).copied().collect();
        let mut parts: Vec<(usize, Place)> = c.all("SelectionRef").filter_map(|r| f.selections.get(&key(r.target()))).cloned().collect();
        for t in by.get(&key(c.id())).and_then(|i| own.get(i)).into_iter().flatten() {
            match &t.place {
                Place::Whole => held.push(t.source),
                p => parts.push((t.source, p.clone())),
            }
        }
        let mut row = Row { id: c.id().into(), name: c.attr("name").unwrap_or("").into(), sources: held, parts, values: values(c, &mut second).into_iter().collect() };
        // What a project says of a document holds for the case, when all the documents of the case agree.
        let mut from: BTreeMap<&str, Vec<(usize, &str)>> = BTreeMap::new();
        for &s in &row.sources {
            for (var, v) in &of_source[s] {
                from.entry(var).or_default().push((s, v));
            }
        }
        for (var, v) in from {
            if v.iter().all(|x| x.1 == v[0].1) && row.values.get(var).is_none_or(|own| own == v[0].1) {
                row.values.insert(var.into(), v[0].1.into());
            } else {
                unused.extend(v.iter().map(|x| x.0));
            }
        }
        rows.push(row);
    }
    if cases.is_empty() {
        rows = sources.iter().enumerate().map(|(i, s)| Row { id: s.id().into(), name: s.attr("name").unwrap_or("").into(), sources: vec![i], parts: Vec::new(), values: of_source[i].iter().cloned().collect() }).collect();
        if !rows.is_empty() {
            notes.push(Finding::kept(Topic::Cases, "This project has no cases, so there is one row for each document", 1));
        }
    } else {
        let held: HashSet<usize> = rows.iter().flat_map(|r| r.sources.iter().copied().chain(r.parts.iter().map(|p| p.0))).collect();
        let alone = of_source.iter().enumerate().filter(|(i, v)| !v.is_empty() && !held.contains(i)).map(|x| x.0);
        unused.extend(alone);
        let free = sources.len() - held.len();
        notes.extend((free > 0).then(|| Finding::lost_all(Topic::Sources, "Documents that belong to no case, with their codings", free)));
    }
    if rows.is_empty() {
        return Err(Error::unsupported("This project has no cases and no documents, so there are no rows to write."));
    }

    // Our own columns keep their names, so they come first when names are made different.
    let used: Vec<usize> = (0..codes.len()).filter(|i| !doubles.contains(i)).filter(|i| codes[*i].codable || f.codings.iter().any(|c| c.code == *i)).collect();
    let digits = used.len().to_string().len();
    let mut ours = vec!["case_id".to_string(), "case_name".into(), "documents".into()];
    for k in 1..=used.len() {
        ours.extend([format!("code_{k:0digits$}_present"), format!("code_{k:0digits$}_count")]);
    }
    let vars: Vec<&Node> = root.one("Variables").map_or(Vec::new(), |v| v.all("Variable").collect());
    let mut names = ours.clone();
    names.extend(vars.iter().map(|v| v.attr("name").unwrap_or("").to_string()));
    let (names, _) = transfer_model::names::unique(&names);

    let mut cols = vec![Column::text("case_id", rows.iter().map(|r| Some(r.id.clone())).collect()), Column::text("case_name", rows.iter().map(|r| Some(r.name.clone())).collect())];
    cols[0].var.label = "Identifier of the case".into();
    cols[1].var.label = "Case".into();
    for (v, name) in vars.iter().zip(&names[ours.len()..]) {
        let k = key(v.id());
        let mut c = column(v, rows.iter().map(|r| r.values.get(&k).cloned()).collect(), &mut notes);
        let was = v.attr("name").unwrap_or("").trim().to_string();
        if *name != was {
            notes.push(Finding::changed(Topic::Names, &was, format!("Renamed to {name}, because the name was taken or empty"), 1));
            if c.var.label.is_empty() {
                c.var.label = was;
            }
        }
        c.var.name = name.clone();
        c.var.original_name = name.clone();
        cols.push(c);
    }
    let documents = rows.iter().map(|r| r.sources.iter().copied().chain(r.parts.iter().map(|p| p.0)).collect::<HashSet<_>>().len());
    let documents: Vec<f64> = documents.map(|n| n as f64).collect();

    // For each row, the different places each code was used.
    let mut of: Vec<Vec<&Coded>> = (0..sources.len()).map(|_| Vec::new()).collect();
    for c in &f.codings {
        of[c.source].push(c);
    }
    let mut counts = vec![vec![0.0f64; rows.len()]; codes.len()];
    for (r, row) in rows.iter().enumerate() {
        if documents[r] == 0.0 {
            for c in &mut counts {
                c[r] = f64::NAN;
            }
            continue;
        }
        let mut seen: HashSet<(usize, usize, &Place)> = HashSet::new();
        let whole: HashSet<usize> = row.sources.iter().copied().collect();
        for &s in &whole {
            seen.extend(of[s].iter().map(|c| (c.code, s, &c.place)));
        }
        for (s, part) in row.parts.iter().filter(|p| !whole.contains(&p.0)) {
            seen.extend(of[*s].iter().filter(|c| part.holds(&c.place)).map(|c| (c.code, *s, &c.place)));
        }
        for (code, ..) in seen {
            counts[code][r] += 1.0;
        }
    }
    let mut d = Column::num("documents", documents);
    d.var.label = "Documents of the case".into();
    d.var.level = Some(Level::Scale);
    cols.push(d);
    for (k, &i) in used.iter().enumerate() {
        let count = std::mem::take(&mut counts[i]);
        let mut a = Column::num(&ours[3 + 2 * k], count.iter().map(|x| if x.is_nan() { *x } else { f64::from(u8::from(*x > 0.0)) }).collect());
        let mut b = Column::num(&ours[4 + 2 * k], count);
        a.var.level = Some(Level::Nominal);
        b.var.level = Some(Level::Scale);
        a.var.label = xml_line(&full[i]);
        b.var.label = a.var.label.clone();
        cols.extend([a, b]);
    }
    check_cells(rows.len(), cols.len())?;

    if codes.iter().any(|c| c.parent.is_some()) {
        notes.push(Finding::kept(Topic::Codes, format!("Each code counts its own codings only. Codings of the codes under it (as in \"Barriers{SEP}Cost\" under \"Barriers\") are not added to it"), 1));
    }
    let empty = rows.iter().filter(|r| r.sources.is_empty() && r.parts.is_empty()).count();
    notes.extend((empty > 0).then(|| Finding::kept(Topic::Cases, "Cases without a document have empty cells for the codes, not 0", empty)));
    let mut lost = |topic, what: &str, n: usize| notes.extend((n > 0).then(|| Finding::lost_all(topic, what, n)));
    let n = |k: &str| root.count(k);
    lost(Topic::Codes, "Codes that only group others, which have no counts of their own", codes.len() - doubles.len() - used.len());
    lost(Topic::Sources, "The documents themselves: a table holds only the counts", sources.len());
    lost(Topic::Codings, "Where each coding is and who made it: a table holds only the counts", f.codings.len());
    lost(Topic::Codings, "Codings whose place could not be told, which are not counted", f.unplaced + f.unknown);
    lost(Topic::Codings, "Codes put on a case itself and not on its documents, which are not counted", cases.iter().map(|c| c.all("CodeRef").count()).sum());
    lost(Topic::Codes, "Definitions and colors of codes", codes.iter().enumerate().filter(|(i, c)| !doubles.contains(i) && (!c.definition.trim().is_empty() || !c.color.is_empty())).count());
    lost(Topic::Cases, "Descriptions of cases", cases.iter().filter(|c| c.one("Description").is_some_and(|d| !d.text.trim().is_empty())).count());
    lost(Topic::Cases, "Second values of one variable", second);
    lost(Topic::Cases, "Documents whose own variables could not be given to a case", unused.len());
    lost(Topic::Other, "Notes", n("Note"));
    lost(Topic::Other, "Sets", n("Set"));
    lost(Topic::Other, "Links", n("Link"));
    lost(Topic::Other, "Diagrams", n("Graph"));
    lost(Topic::Other, "The description of the project", usize::from(root.one("Description").is_some_and(|d| !d.text.trim().is_empty())));

    let mut ds = Dataset::new(name, cols);
    ds.label = xml_line(root.attr("name").unwrap_or(""));
    ds.notes = notes;
    Ok(ds)
}

/// A name on one line.
fn xml_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

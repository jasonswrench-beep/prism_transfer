//! Codebooks: the exchange file (.qdc) and a table with one row per code.

use crate::xml::{self, Node};
use crate::{guid, schema, ORIGIN};
use std::collections::HashMap;
use transfer_model::finding::plural;
use transfer_model::*;

const NAMESPACE: &str = "urn:QDA-XML:codebook:1.0";
pub const SEP: &str = " > ";

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Codebook {
    pub root: Node,
    pub notes: Vec<Finding>,
}

/// One code of a tree, in the order of the tree.
#[derive(Debug, Clone, PartialEq)]
pub struct Code {
    pub guid: String,
    pub name: String,
    pub parent: Option<usize>,
    pub definition: String,
    pub color: String,
    pub codable: bool,
}

/// The codes of a project or a codebook, each after the one it belongs to.
pub fn codes(root: &Node) -> Vec<Code> {
    fn walk(n: &Node, parent: Option<usize>, out: &mut Vec<Code>) {
        for c in n.all("Code") {
            out.push(Code {
                guid: schema::key(c.id()),
                name: c.attr("name").unwrap_or("").into(),
                parent,
                definition: c.one("Description").map(|d| d.text.clone()).unwrap_or_default(),
                color: c.attr("color").unwrap_or("").into(),
                codable: c.attr("isCodable") != Some("false"),
            });
            let at = out.len() - 1;
            walk(c, Some(at), out);
        }
    }
    let mut out = Vec::new();
    let book = if root.name == "CodeBook" { Some(root) } else { root.one("CodeBook") };
    if let Some(c) = book.and_then(|b| b.one("Codes")) {
        walk(c, None, &mut out);
    }
    out
}

/// "Barriers > Cost" for each code.
pub fn paths(codes: &[Code]) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(codes.len());
    for c in codes {
        out.push(match c.parent {
            Some(p) => format!("{}{SEP}{}", out[p], c.name),
            None => c.name.clone(),
        });
    }
    out
}

/// The columns of a table that hold a codebook.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Columns {
    pub code: Option<String>,
    pub parent: Option<String>,
    pub definition: Option<String>,
    pub color: Option<String>,
}

impl Columns {
    /// The columns by their usual names.
    pub fn guess(ds: &Dataset) -> Columns {
        let find = |names: &[&str]| {
            names.iter().find_map(|n| ds.columns.iter().find(|c| c.var.name.trim().to_lowercase().replace(['_', '-'], " ") == *n)).map(|c| c.var.name.clone())
        };
        Columns {
            code: find(&["code", "codes", "code name", "name", "node", "theme"]).filter(|n| holds_names(ds, n)),
            parent: find(&["parent", "parent code", "parent name", "belongs to", "category", "group"]),
            definition: find(&["definition", "description", "meaning", "memo"]),
            color: find(&["color", "colour", "code color", "code colour"]),
        }
    }
    /// These choices, with the usual names for the columns not chosen.
    pub fn or_guess(&self, ds: &Dataset) -> Columns {
        let g = Columns::guess(ds);
        let or = |a: &Option<String>, b: Option<String>| a.clone().or(b);
        Columns { code: or(&self.code, g.code), parent: or(&self.parent, g.parent), definition: or(&self.definition, g.definition), color: or(&self.color, g.color) }
    }
}

/// Whether a column could hold the names of codes: text, short, and most of them different.
pub fn holds_names(ds: &Dataset, name: &str) -> bool {
    let Some(v) = ds.col(name).and_then(Column::texts) else { return false };
    let full: Vec<&str> = v.iter().flatten().map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
    let different: std::collections::HashSet<&str> = full.iter().copied().collect();
    !full.is_empty() && different.len() * 2 >= full.len() && full.iter().filter(|s| s.chars().count() <= 200).count() * 10 >= full.len() * 9
}

impl Codebook {
    pub fn read(b: &[u8]) -> Result<Codebook> {
        let mut root = xml::parse(b)?;
        if root.name != "CodeBook" {
            return Err(Error::unsupported("This XML file is not a REFI-QDA codebook."));
        }
        let mut notes = schema::tidy(&mut root);
        if root.one("Codes").is_none() {
            notes.push(Finding::kept(Topic::Codes, "This codebook holds no codes", 1));
        }
        Ok(Codebook { root, notes })
    }

    pub fn size(&self) -> String {
        plural(self.root.count("Code") as u64, "code", "codes")
    }

    pub fn prepare(&self) -> Result<(Codebook, Vec<Finding>)> {
        if self.root.one("Codes").is_none() {
            return Err(Error::unsupported("There are no codes here, so there is no codebook to write."));
        }
        let mut c = Codebook { root: self.root.clone(), notes: Vec::new() };
        let mut out = self.notes.clone();
        if let Some(o) = c.root.attr("origin").filter(|o| *o != ORIGIN && !o.is_empty()) {
            out.push(Finding::kept(Topic::Other, format!("The codebook came from {o}. The new file says Prism Transfer made it"), 1));
        }
        c.root.set("origin", ORIGIN);
        Ok((c, out))
    }

    pub fn write(&self) -> Vec<u8> {
        xml::write(&self.root, NAMESPACE).into_bytes()
    }

    pub fn verify(&self, b: &[u8]) -> Result<Vec<String>> {
        let got = Codebook::read(b)?;
        Ok(if got.root == self.root && got.notes.is_empty() { Vec::new() } else { vec!["the codes differ".into()] })
    }

    /// One row per code. The parent is a name, or the whole path when several codes have that name.
    pub fn table(&self, name: &str) -> Dataset {
        let codes = codes(&self.root);
        let full = paths(&codes);
        let mut same: HashMap<&str, usize> = HashMap::new();
        for c in &codes {
            *same.entry(&c.name).or_default() += 1;
        }
        let some = |s: &str| (!s.is_empty()).then(|| s.to_string());
        let mut cols = vec![
            Column::text("code", codes.iter().map(|c| Some(c.name.clone())).collect()),
            Column::text("parent", codes.iter().map(|c| c.parent.map(|p| if same[codes[p].name.as_str()] > 1 { full[p].clone() } else { codes[p].name.clone() })).collect()),
            Column::text("definition", codes.iter().map(|c| some(&c.definition)).collect()),
            Column::text("color", codes.iter().map(|c| some(&c.color)).collect()),
        ];
        let groups = codes.iter().filter(|c| !c.codable).count();
        if groups > 0 {
            let mut c = Column::num("can_be_applied", codes.iter().map(|c| f64::from(u8::from(c.codable))).collect());
            c.var.level = Some(Level::Nominal);
            cols.push(c);
        }
        let mut ds = Dataset::new(name, cols);
        ds.n_rows = codes.len();
        ds.notes = self.notes.clone();
        let mut lost = |what: &str, n: usize| ds.notes.extend((n > 0).then(|| Finding::lost_all(Topic::Codes, what, n)));
        lost("The hidden identifiers of the codes: a table has no use for them, and a new codebook gets new ones", codes.len());
        lost("Sets of codes: a table of codes has no place for them", self.root.count("Set"));
        if groups > 0 {
            ds.notes.push(Finding::kept(Topic::Codes, "Codes that only group others have 0 in the column can_be_applied", groups));
        }
        // The names have to lead back to the same tree.
        if let Ok(back) = Codebook::from_table(&ds, &Columns::guess(&ds)) {
            let b = codes_of(&back);
            let n = codes.iter().zip(&b).filter(|(x, y)| x.parent != y.parent || x.name != y.name).count() + codes.len().abs_diff(b.len());
            ds.notes.extend((n > 0).then(|| Finding::changed_all(Topic::Codes, "Codes whose place in the tree cannot be told from the table, because of how they are named", n)));
        }
        ds
    }

    /// A codebook from a table. Rows are found by the name of the code, and the parent by its name or its path.
    pub fn from_table(ds: &Dataset, cols: &Columns) -> Result<Codebook> {
        let col = |n: &Option<String>| -> Result<Option<Vec<String>>> {
            let Some(n) = n else { return Ok(None) };
            let c = ds.col(n).ok_or_else(|| Error::settings(format!("There is no column named {n}.")))?;
            Ok(Some((0..ds.n_rows).map(|r| c.cell(r).unwrap_or_default()).collect()))
        };
        let names = col(&cols.code)?.ok_or_else(|| Error::settings("Say which column holds the names of the codes."))?;
        let (parents, defs, colors) = (col(&cols.parent)?, col(&cols.definition)?, col(&cols.color)?);
        let applied = ds.columns.iter().find(|c| ["can_be_applied", "codable", "iscodable"].contains(&c.var.name.to_lowercase().as_str())).map(|c| (0..ds.n_rows).map(|r| c.cell(r).unwrap_or_default()).collect::<Vec<_>>());
        let at = |v: &Option<Vec<String>>, r: usize| v.as_ref().map_or(String::new(), |v| v[r].clone());
        let mut notes = Vec::new();
        let (mut list, mut wants): (Vec<Code>, Vec<String>) = Default::default();
        let (mut blank, mut colors_lost) = (0, 0);
        for (r, name) in names.iter().enumerate() {
            let name = name.trim();
            if name.is_empty() {
                blank += 1;
                continue;
            }
            let raw = at(&colors, r).trim().to_string();
            let h = raw.trim_start_matches('#');
            let color = if (h.len() == 3 || h.len() == 6) && h.bytes().all(|c| c.is_ascii_hexdigit()) { format!("#{h}") } else { String::new() };
            colors_lost += usize::from(color.is_empty() && !raw.is_empty());
            let codable = !matches!(at(&applied, r).trim().to_lowercase().as_str(), "0" | "false" | "no");
            list.push(Code { guid: String::new(), name: name.into(), parent: None, definition: at(&defs, r), color, codable });
            wants.push(at(&parents, r).trim().to_string());
        }
        if list.is_empty() {
            return Err(Error::settings(format!("The column {} holds no names, so there are no codes to write.", cols.code.as_deref().unwrap_or_default())));
        }
        let rows = list.len();
        let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, c) in list.iter().enumerate() {
            by_name.entry(c.name.clone()).or_default().push(i);
        }
        let mut made = 0;
        for i in 0..rows {
            if wants[i].is_empty() {
                continue;
            }
            let p = match find(&list, &by_name, &wants[i], i) {
                Some(p) => p,
                None => {
                    // A parent with no row of its own becomes a group.
                    list.push(Code { guid: String::new(), name: wants[i].clone(), parent: None, definition: String::new(), color: String::new(), codable: false });
                    by_name.entry(wants[i].clone()).or_default().push(list.len() - 1);
                    made += 1;
                    list.len() - 1
                }
            };
            list[i].parent = Some(p);
        }
        let mut loops = 0;
        for i in 0..rows {
            let (mut p, mut steps) = (list[i].parent, 0);
            while let Some(q) = p {
                steps += 1;
                if q == i || steps > list.len() {
                    list[i].parent = None;
                    loops += 1;
                    break;
                }
                p = list[q].parent;
            }
        }
        let deep = |mut i: usize| {
            let mut n = 0;
            while let Some(p) = list[i].parent {
                n += 1;
                i = p;
            }
            n
        };
        if (0..list.len()).any(|i| deep(i) > limits::XML_DEPTH - 20) {
            return Err(Error::unsupported("These codes nest more deeply than a codebook file can hold."));
        }
        let mut say = |f: Finding| notes.extend((f.count > 0).then_some(f));
        say(Finding::kept(Topic::Codes, "Rows without the name of a code were passed over", blank));
        say(Finding::lost_all(Topic::Codes, "Colors not written as #rrggbb", colors_lost));
        say(Finding::changed_all(Topic::Codes, "Parents without a row of their own became groups that cannot be applied", made));
        say(Finding::changed_all(Topic::Codes, "Codes that were their own parent, directly or through others, are at the top", loops));
        let used: Vec<&String> = [&cols.code, &cols.parent, &cols.definition, &cols.color].into_iter().flatten().collect();
        for c in ds.columns.iter().filter(|c| !used.contains(&&c.var.name) && !["can_be_applied", "codable", "iscodable"].contains(&c.var.name.to_lowercase().as_str())) {
            say(Finding::lost(Topic::Codes, &c.var.name, "A codebook has no place for this column", 1));
        }
        let mut kids: Vec<Vec<usize>> = vec![Vec::new(); list.len()];
        let mut top = Vec::new();
        for (i, c) in list.iter().enumerate() {
            match c.parent {
                Some(p) => kids[p].push(i),
                None => top.push(i),
            }
        }
        let tree = build(&list, &kids, &top, "");
        let root = Node::new("CodeBook").with("origin", ORIGIN).holding([Node::new("Codes").holding(tree)]);
        Ok(Codebook { root, notes })
    }
}

fn codes_of(c: &Codebook) -> Vec<Code> {
    codes(&c.root)
}

/// The row a parent's name means: the only one with the name, or the nearest one above whose path fits.
fn find(list: &[Code], by: &HashMap<String, Vec<usize>>, want: &str, child: usize) -> Option<usize> {
    let near = |v: Vec<usize>| v.iter().rev().find(|p| **p < child).or(v.iter().find(|p| **p != child)).copied();
    let exact = by.get(want).cloned().unwrap_or_default();
    if exact.len() == 1 && exact[0] != child {
        return Some(exact[0]);
    }
    let parts: Vec<&str> = want.split(SEP).map(str::trim).collect();
    let fits = |mut i: usize, whole: bool| {
        for (k, part) in parts.iter().enumerate().rev() {
            if list[i].name != *part {
                return false;
            }
            match list[i].parent {
                Some(p) if k > 0 => i = p,
                None if k == 0 => return true,
                Some(_) => return !whole,
                None => return false,
            }
        }
        true
    };
    let last: Vec<usize> = by.get(*parts.last()?).cloned().unwrap_or_default();
    let of = |whole| near(last.iter().copied().filter(|i| fits(*i, whole)).collect());
    of(true).or_else(|| of(false)).or_else(|| near(exact))
}

fn build(list: &[Code], kids: &[Vec<usize>], at: &[usize], path: &str) -> Vec<Node> {
    let mut seen: HashMap<&str, usize> = HashMap::new();
    at.iter()
        .map(|&i| {
            let c = &list[i];
            let k = seen.entry(&c.name).or_default();
            *k += 1;
            let path = format!("{path}\n{}\n{k}", c.name);
            let mut n = Node::new("Code").with("guid", guid(&["code", &path])).with("name", xml::clean(&c.name)).with("isCodable", if c.codable { "true" } else { "false" });
            if !c.color.is_empty() {
                n.set("color", c.color.clone());
            }
            if !c.definition.is_empty() {
                n.kids.push(Node::text("Description", xml::clean(&c.definition)));
            }
            n.kids.extend(build(list, kids, &kids[i], &path));
            n
        })
        .collect()
}

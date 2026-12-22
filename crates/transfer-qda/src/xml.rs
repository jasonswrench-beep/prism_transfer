//! A small tree of XML elements. No document type is loaded and no entity of a file's own is ever expanded.

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use transfer_model::{limits, Error, Result};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Node {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub kids: Vec<Node>,
    pub text: String,
}

impl Node {
    pub fn new(name: &str) -> Self {
        Node { name: name.into(), ..Default::default() }
    }
    /// An element that holds only text.
    pub fn text(name: &str, text: impl Into<String>) -> Self {
        Node { name: name.into(), text: text.into(), ..Default::default() }
    }
    /// An element that only points at another.
    pub fn to(name: &str, guid: &str) -> Self {
        Node::new(name).with("targetGUID", guid)
    }
    pub fn with(mut self, k: &str, v: impl Into<String>) -> Self {
        self.set(k, v);
        self
    }
    pub fn holding(mut self, kids: impl IntoIterator<Item = Node>) -> Self {
        self.kids.extend(kids);
        self
    }
    pub fn attr(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|a| a.0 == k).map(|a| a.1.as_str())
    }
    pub fn set(&mut self, k: &str, v: impl Into<String>) {
        match self.attrs.iter_mut().find(|a| a.0 == k) {
            Some(a) => a.1 = v.into(),
            None => self.attrs.push((k.into(), v.into())),
        }
    }
    pub fn unset(&mut self, k: &str) {
        self.attrs.retain(|a| a.0 != k);
    }
    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> {
        self.kids.iter().filter(move |c| c.name == name)
    }
    pub fn one(&self, name: &str) -> Option<&Node> {
        self.kids.iter().find(|c| c.name == name)
    }
    pub fn one_mut(&mut self, name: &str) -> Option<&mut Node> {
        self.kids.iter_mut().find(|c| c.name == name)
    }
    pub fn id(&self) -> &str {
        self.attr("guid").unwrap_or("")
    }
    pub fn target(&self) -> &str {
        self.attr("targetGUID").unwrap_or("")
    }
    pub fn int(&self, k: &str) -> Option<i64> {
        self.attr(k)?.parse().ok()
    }
    /// Every element under this one and itself, parents first.
    pub fn each<'a>(&'a self, f: &mut dyn FnMut(&'a Node)) {
        f(self);
        for k in &self.kids {
            k.each(f);
        }
    }
    pub fn each_mut(&mut self, f: &mut dyn FnMut(&mut Node)) {
        f(self);
        for k in &mut self.kids {
            k.each_mut(f);
        }
    }
    pub fn count(&self, name: &str) -> usize {
        let mut n = 0;
        self.each(&mut |x| n += usize::from(x.name == name));
        n
    }
}

/// Characters XML cannot hold at all.
fn legal(c: char) -> bool {
    c >= ' ' && !('\u{fffe}'..='\u{ffff}').contains(&c) || matches!(c, '\t' | '\n' | '\r')
}

/// The text without the few control characters XML cannot hold.
pub fn clean(s: &str) -> String {
    s.chars().filter(|c| legal(*c)).collect()
}

fn start(e: &BytesStart) -> Result<Node> {
    let mut n = Node::new(e.local_name().as_ref());
    for a in e.attributes() {
        let a = a.map_err(|_| damaged())?;
        let k: &str = a.key.as_ref();
        if k.starts_with("xmlns") || k.starts_with("xsi:") || k.starts_with("xml:") {
            continue;
        }
        let v = a.normalized_value(quick_xml::XmlVersion::Implicit1_0).map_err(|_| damaged())?;
        n.attrs.push((a.key.local_name().as_ref().to_string(), clean(&v)));
    }
    Ok(n)
}

fn damaged() -> Error {
    Error::damaged("The project description in this file is damaged: it is not well-formed XML. Export the file again from its own program.")
}

/// The bytes as text, by their byte order mark, or as UTF-8.
pub fn decode(b: &[u8]) -> (String, usize) {
    let (s, _, bad) = encoding_rs::UTF_8.decode(b);
    let n = if bad { s.matches('\u{fffd}').count() } else { 0 };
    (s.into_owned(), n)
}

pub fn parse(b: &[u8]) -> Result<Node> {
    let (src, _) = decode(b);
    let mut r = Reader::from_str(&src);
    let mut stack: Vec<Node> = Vec::new();
    let mut root = None;
    let mut close = |n: Node, stack: &mut Vec<Node>| match stack.last_mut() {
        Some(p) => p.kids.push(n),
        None if root.is_none() => root = Some(n),
        None => {}
    };
    loop {
        let put = |stack: &mut Vec<Node>, s: &str| {
            if let Some(t) = stack.last_mut() {
                // A line break written into XML counts as one character, whatever made it.
                t.text.push_str(&s.replace("\r\n", "\n").replace('\r', "\n"));
            }
        };
        match r.read_event().map_err(|_| damaged())? {
            Event::Start(e) => {
                if stack.len() >= limits::XML_DEPTH {
                    return Err(Error::damaged("The project description in this file nests too deeply to be sound."));
                }
                stack.push(start(&e)?);
            }
            Event::Empty(e) => close(start(&e)?, &mut stack),
            Event::End(_) => {
                let n = stack.pop().ok_or_else(damaged)?;
                close(n, &mut stack);
            }
            Event::Text(t) => put(&mut stack, &t),
            Event::CData(t) => put(&mut stack, &t),
            Event::GeneralRef(e) => {
                let c = match e.resolve_char_ref().map_err(|_| damaged())? {
                    Some(c) => c,
                    None => match &*e {
                        "amp" => '&',
                        "lt" => '<',
                        "gt" => '>',
                        "quot" => '"',
                        "apos" => '\'',
                        _ => return Err(Error::damaged("This file defines words of its own (XML entities), which this program does not open, for safety.")),
                    },
                };
                if let Some(t) = stack.last_mut().filter(|_| legal(c)) {
                    t.text.push(c);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !stack.is_empty() {
        return Err(damaged());
    }
    root.ok_or_else(damaged)
}

fn escape(out: &mut String, s: &str, attr: bool) {
    for c in s.chars().filter(|c| legal(*c)) {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attr => out.push_str("&quot;"),
            '\n' if attr => out.push_str("&#10;"),
            '\t' if attr => out.push_str("&#9;"),
            '\r' => out.push_str("&#13;"),
            c => out.push(c),
        }
    }
}

fn put(out: &mut String, n: &Node, depth: usize) {
    let pad = "  ".repeat(depth);
    out.push_str(&pad);
    out.push('<');
    out.push_str(&n.name);
    for (k, v) in &n.attrs {
        out.push_str(&format!(" {k}=\""));
        escape(out, v, true);
        out.push('"');
    }
    if n.kids.is_empty() && n.text.is_empty() {
        out.push_str("/>\n");
    } else if n.kids.is_empty() {
        out.push('>');
        escape(out, &n.text, false);
        out.push_str(&format!("</{}>\n", n.name));
    } else {
        out.push_str(">\n");
        for k in &n.kids {
            put(out, k, depth + 1);
        }
        out.push_str(&format!("{pad}</{}>\n", n.name));
    }
}

/// The tree as a file, with its namespace on the first element.
pub fn write(root: &Node, namespace: &str) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
    let mut top = root.clone();
    top.attrs.insert(0, ("xmlns".into(), namespace.into()));
    put(&mut out, &top, 0);
    out
}

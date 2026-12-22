//! The case filter: `age >= 18 and not missing(trust)`. It is read here and never run as code.
//!
//! A comparison with a missing value is neither true nor false, and a case is kept only when the whole filter is true.
//! A code declared missing counts as missing, except when the filter names it: `q1 = -99` finds the refusals.

use transfer_model::{dates, Column, Dataset, Error, Result, Scalar, VarType};

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Name(String),
    Text(String),
    Num(f64),
    Op(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Cmp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Debug, Clone, PartialEq)]
enum Node {
    And(Box<Node>, Box<Node>),
    Or(Box<Node>, Box<Node>),
    Not(Box<Node>),
    Missing(usize),
    Is(usize, Cmp, Side),
    In(usize, Vec<Scalar>),
}

#[derive(Debug, Clone, PartialEq)]
enum Side {
    Value(Scalar),
    Column(usize),
}

pub struct Filter(Node);

fn bad(m: impl Into<String>) -> Error {
    Error::settings(format!("The filter cannot be used: {}", m.into()))
}

fn tokens(s: &str) -> Result<Vec<Tok>> {
    let c: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() {
            i += 1;
        } else if matches!(ch, '"' | '\'' | '`' | '\u{201c}' | '\u{2018}') {
            // Text in quotes, or a name in backticks. A quote is doubled to mean itself.
            let end = match ch {
                '\u{201c}' => '\u{201d}',
                '\u{2018}' => '\u{2019}',
                q => q,
            };
            let mut t = String::new();
            i += 1;
            loop {
                match c.get(i) {
                    None => return Err(bad("a quotation mark is not closed.")),
                    Some(q) if *q == end && c.get(i + 1) == Some(&end) => {
                        t.push(end);
                        i += 2;
                    }
                    Some(q) if *q == end => break,
                    Some(q) => {
                        t.push(*q);
                        i += 1;
                    }
                }
            }
            i += 1;
            out.push(if ch == '`' { Tok::Name(t) } else { Tok::Text(t) });
        } else if ch.is_ascii_digit() || (matches!(ch, '-' | '.' | '+') && c.get(i + 1).is_some_and(|d| d.is_ascii_digit() || *d == '.')) {
            let from = i;
            i += 1;
            while i < c.len() && (c[i].is_ascii_alphanumeric() || c[i] == '.' || (matches!(c[i], '-' | '+') && matches!(c[i - 1], 'e' | 'E'))) {
                i += 1;
            }
            let t: String = c[from..i].iter().collect();
            out.push(Tok::Num(t.parse().map_err(|_| bad(format!("\"{t}\" is not a number. Put text and dates in quotation marks.")))?));
        } else if ch.is_alphabetic() || matches!(ch, '_' | '$' | '@' | '#') {
            let from = i;
            while i < c.len() && (c[i].is_alphanumeric() || matches!(c[i], '_' | '$' | '@' | '#' | '.')) {
                i += 1;
            }
            let t: String = c[from..i].iter().collect();
            out.push(match t.to_ascii_lowercase().as_str() {
                "and" => Tok::Op("and"),
                "or" => Tok::Op("or"),
                "not" => Tok::Op("not"),
                "in" => Tok::Op("in"),
                _ => Tok::Name(t),
            });
        } else {
            let two: String = c[i..(i + 2).min(c.len())].iter().collect();
            let (op, n) = match (two.as_str(), ch) {
                ("==", _) => ("=", 2),
                ("!=" | "<>" | "~=", _) => ("!=", 2),
                ("<=", _) => ("<=", 2),
                (">=", _) => (">=", 2),
                ("&&", _) => ("and", 2),
                ("||", _) => ("or", 2),
                (_, '=') => ("=", 1),
                (_, '<') => ("<", 1),
                (_, '>') => (">", 1),
                (_, '&') => ("and", 1),
                (_, '|') => ("or", 1),
                (_, '!') => ("not", 1),
                (_, '(') => ("(", 1),
                (_, ')') => (")", 1),
                (_, ',') => (",", 1),
                _ => return Err(bad(format!("\"{ch}\" does not belong in a filter."))),
            };
            out.push(Tok::Op(op));
            i += n;
        }
    }
    Ok(out)
}

struct P<'a> {
    t: Vec<Tok>,
    at: usize,
    ds: &'a Dataset,
    depth: usize,
}

/// A column by name: exactly, or ignoring case when only one fits.
pub fn find(ds: &Dataset, name: &str) -> Option<usize> {
    ds.columns.iter().position(|c| c.var.name == name).or_else(|| {
        let mut hits = ds.columns.iter().enumerate().filter(|(_, c)| c.var.name.eq_ignore_ascii_case(name));
        hits.next().filter(|_| hits.next().is_none()).map(|h| h.0)
    })
}

impl P<'_> {
    fn eat(&mut self, op: &str) -> bool {
        let hit = matches!(self.t.get(self.at), Some(Tok::Op(o)) if *o == op);
        self.at += usize::from(hit);
        hit
    }
    fn need(&mut self, op: &str) -> Result<()> {
        if self.eat(op) { Ok(()) } else { Err(bad(format!("a \"{op}\" is missing."))) }
    }
    fn or(&mut self) -> Result<Node> {
        self.depth += 1;
        if self.depth > 100 {
            return Err(bad("it has too many brackets."));
        }
        let mut a = self.and()?;
        while self.eat("or") {
            a = Node::Or(Box::new(a), Box::new(self.and()?));
        }
        self.depth -= 1;
        Ok(a)
    }
    fn and(&mut self) -> Result<Node> {
        let mut a = self.not()?;
        while self.eat("and") {
            a = Node::And(Box::new(a), Box::new(self.not()?));
        }
        Ok(a)
    }
    fn not(&mut self) -> Result<Node> {
        let mut turned = false;
        while self.eat("not") {
            turned = !turned;
        }
        let n = self.one()?;
        Ok(if turned { Node::Not(Box::new(n)) } else { n })
    }
    fn column(&mut self) -> Result<usize> {
        match self.t.get(self.at) {
            Some(Tok::Name(n)) => {
                let k = find(self.ds, n).ok_or_else(|| bad(format!("there is no variable named \"{n}\". Put text in quotation marks.")))?;
                self.at += 1;
                Ok(k)
            }
            _ => Err(bad("a variable name is missing. A comparison starts with a variable, as in age >= 18.")),
        }
    }
    fn value(&mut self, k: usize) -> Result<Scalar> {
        let v = &self.ds.columns[k].var;
        let wrong = |what: &str| Err(bad(format!("{} holds {what}.", v.name)));
        let r = match (self.t.get(self.at), v.var_type) {
            (Some(Tok::Num(x)), VarType::Number) => Scalar::Num(*x),
            (Some(Tok::Num(_)), VarType::Text) => return wrong("text, so put the value in quotation marks"),
            (Some(Tok::Text(t)), VarType::Text) => Scalar::Text(t.clone()),
            (Some(Tok::Text(t)), VarType::Number) => match v.value_labels.iter().find(|l| l.label.eq_ignore_ascii_case(t)) {
                Some(l) => l.value.clone(),
                None => return wrong("numbers, and none has that label"),
            },
            (Some(Tok::Text(t)), VarType::Date) => Scalar::Num(dates::parse_date(t).ok_or_else(|| bad(format!("\"{t}\" is not a date. Write dates as 2026-12-21.")))?),
            (Some(Tok::Text(t)), VarType::DateTime) => Scalar::Num(dates::parse_datetime(t).or_else(|| dates::parse_date(t).map(|d| d * dates::DAY)).ok_or_else(|| bad(format!("\"{t}\" is not a date and time. Write 2026-12-21 14:30:00.")))?),
            (Some(Tok::Text(t)), VarType::Time) => Scalar::Num(dates::parse_time(t).ok_or_else(|| bad(format!("\"{t}\" is not a time. Write 14:30:00.")))?),
            (Some(Tok::Num(_)), _) => return wrong("dates or times. Put them in quotation marks, as in \"2026-12-21\""),
            _ => return Err(bad(format!("the value to compare {} with is missing.", v.name))),
        };
        self.at += 1;
        Ok(r)
    }
    fn one(&mut self) -> Result<Node> {
        if self.eat("(") {
            let n = self.or()?;
            self.need(")")?;
            return Ok(n);
        }
        if let (Some(Tok::Name(n)), Some(Tok::Op("("))) = (self.t.get(self.at), self.t.get(self.at + 1)) {
            if !n.eq_ignore_ascii_case("missing") {
                return Err(bad(format!("\"{n}\" is not something a filter can do. The only one is missing(variable).")));
            }
            self.at += 2;
            let k = self.column()?;
            self.need(")")?;
            return Ok(Node::Missing(k));
        }
        let k = self.column()?;
        let negated = matches!((self.t.get(self.at), self.t.get(self.at + 1)), (Some(Tok::Op("not")), Some(Tok::Op("in"))));
        self.at += usize::from(negated);
        if self.eat("in") {
            self.need("(")?;
            let mut v = vec![self.value(k)?];
            while self.eat(",") {
                v.push(self.value(k)?);
            }
            self.need(")")?;
            let n = Node::In(k, v);
            return Ok(if negated { Node::Not(Box::new(n)) } else { n });
        }
        let op = match self.t.get(self.at) {
            Some(Tok::Op("=")) => Cmp::Eq,
            Some(Tok::Op("!=")) => Cmp::Ne,
            Some(Tok::Op("<")) => Cmp::Lt,
            Some(Tok::Op("<=")) => Cmp::Le,
            Some(Tok::Op(">")) => Cmp::Gt,
            Some(Tok::Op(">=")) => Cmp::Ge,
            _ => return Err(bad(format!("after {} it needs =, !=, <, <=, >, >= or in.", self.ds.columns[k].var.name))),
        };
        self.at += 1;
        if let Some(Tok::Name(_)) = self.t.get(self.at) {
            let other = self.column()?;
            let (a, b) = (&self.ds.columns[k].var, &self.ds.columns[other].var);
            if a.var_type != b.var_type {
                return Err(bad(format!("{} and {} hold different kinds of values.", a.name, b.name)));
            }
            return Ok(Node::Is(k, op, Side::Column(other)));
        }
        Ok(Node::Is(k, op, Side::Value(self.value(k)?)))
    }
}

fn missing(c: &Column, r: usize) -> bool {
    if let Some(x) = c.nums() {
        x[r].is_nan() || c.var.missing.declares(x[r])
    } else {
        c.texts().and_then(|t| t[r].as_deref()).is_none_or(|t| c.var.missing.codes.iter().any(|m| m.text() == Some(t)))
    }
}

fn order(a: &Column, r: usize, b: &Side, ds: &Dataset) -> Option<std::cmp::Ordering> {
    match (b, a.nums()) {
        (Side::Value(Scalar::Num(y)), Some(x)) => x[r].partial_cmp(y),
        (Side::Value(Scalar::Text(y)), None) => Some(a.texts()?[r].as_deref().unwrap_or("").cmp(y.as_str())),
        (Side::Column(k), Some(x)) => x[r].partial_cmp(&ds.columns[*k].nums()?[r]),
        (Side::Column(k), None) => Some(a.texts()?[r].as_deref().unwrap_or("").cmp(ds.columns[*k].texts()?[r].as_deref().unwrap_or(""))),
        _ => None,
    }
}

impl Filter {
    pub fn new(s: &str, ds: &Dataset) -> Result<Filter> {
        let mut p = P { t: tokens(s)?, at: 0, ds, depth: 0 };
        if p.t.is_empty() {
            return Err(bad("it is empty."));
        }
        let n = p.or()?;
        match p.t.get(p.at) {
            None => Ok(Filter(n)),
            Some(Tok::Op(")")) => Err(bad("it has a \")\" too many.")),
            Some(_) => Err(bad("two parts have no \"and\" or \"or\" between them.")),
        }
    }

    pub fn keeps(&self, ds: &Dataset, row: usize) -> bool {
        truth(&self.0, ds, row) == Some(true)
    }
}

/// True, false, or `None` for not known.
fn truth(n: &Node, ds: &Dataset, r: usize) -> Option<bool> {
    use std::cmp::Ordering::*;
    match n {
        Node::And(a, b) => match (truth(a, ds, r), truth(b, ds, r)) {
            (Some(false), _) | (_, Some(false)) => Some(false),
            (Some(true), Some(true)) => Some(true),
            _ => None,
        },
        Node::Or(a, b) => match (truth(a, ds, r), truth(b, ds, r)) {
            (Some(true), _) | (_, Some(true)) => Some(true),
            (Some(false), Some(false)) => Some(false),
            _ => None,
        },
        Node::Not(a) => truth(a, ds, r).map(|t| !t),
        Node::Missing(k) => Some(missing(&ds.columns[*k], r)),
        Node::Is(k, op, side) => {
            let c = &ds.columns[*k];
            let o = order(c, r, side, ds);
            let named = matches!(side, Side::Value(_)) && matches!(op, Cmp::Eq | Cmp::Ne);
            let gap = missing(c, r) || matches!(side, Side::Column(j) if missing(&ds.columns[*j], r));
            if gap && !(named && o == Some(Equal)) {
                return None;
            }
            let o = o?;
            Some(match op {
                Cmp::Eq => o == Equal,
                Cmp::Ne => o != Equal,
                Cmp::Lt => o == Less,
                Cmp::Le => o != Greater,
                Cmp::Gt => o == Greater,
                Cmp::Ge => o != Less,
            })
        }
        Node::In(k, vals) => {
            let c = &ds.columns[*k];
            let hit = vals.iter().any(|v| order(c, r, &Side::Value(v.clone()), ds) == Some(Equal));
            if hit { Some(true) } else if missing(c, r) { None } else { Some(false) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use transfer_model::ValueLabel;

    fn ds() -> Dataset {
        let mut age = Column::num("age", vec![17.0, 30.0, f64::NAN, -99.0, 45.0]);
        age.var.missing.codes.push(Scalar::Num(-99.0));
        let mut sex = Column::text("sex", ["f", "m", "f", "m"].iter().map(|s| Some(s.to_string())).chain([None]).collect());
        sex.var.label = "Sex".into();
        let mut day = Column::num("day.in", vec![0.0, 1.0, 2.0, 3.0, 4.0]);
        day.var.var_type = VarType::Date;
        let mut q = Column::num("Q one", vec![1.0, 2.0, 1.0, 2.0, 1.0]);
        q.var.value_labels.push(ValueLabel { value: Scalar::Num(1.0), label: "Yes".into() });
        Dataset::new("t", vec![age, sex, day, q])
    }

    fn keep(s: &str) -> String {
        let d = ds();
        match Filter::new(s, &d) {
            Ok(f) => (0..5).filter(|r| f.keeps(&d, *r)).map(|r| r.to_string()).collect(),
            Err(e) => e.to_string(),
        }
    }

    #[test]
    fn filters() {
        for (s, want) in [
            ("age >= 18", "14"),
            ("not age >= 18", "0"),
            ("age < 100", "014"),
            ("age = -99", "3"),
            ("age != 17", "14"),
            ("missing(age)", "23"),
            ("not missing(AGE) and sex = 'm'", "1"),
            ("sex in ('f', \"x\") or age == 45", "024"),
            ("sex not in ('f')", "13"),
            ("missing(sex)", "4"),
            ("day.in >= '1970-01-03'", "234"),
            ("`Q one` = \"yes\" and (age > 40 or age < 20)", "04"),
            ("age > day.in", "holds"),
            ("age > -1e2 & age < 1.8e1", "0"),
        ] {
            let got = keep(s);
            assert!(got == want || (want == "holds" && got.contains("different kinds")), "{s}: {got}");
        }
        for s in ["", "age", "age >", "age > 'x'", "(age > 1", "age > 1)", "age > 1 sex = 'f'", "who = 1", "sum(age) > 1", "sex = 1", "age ; 1", "day.in > 3", "sex = 'f", "age = 1.2.3", &"(".repeat(5000)] {
            assert!(keep(s).starts_with("The filter cannot be used: "), "{s}: {}", keep(s));
        }
    }
}

//! R data files, .rds: one data frame. The layout is R's serialization format, described in the manual "R Internals"
//! (section 1.8): a tree of values, each with a flag word that names its type and says whether attributes follow.
//!
//! Labels travel the way R's haven package keeps them: the variable label in `label`, value labels as a named vector in
//! `labels`, declared missing codes in `na_values` and `na_range`, and missing letters as tagged NAs. The writer makes
//! version 2 files, which every R since 2.3 reads.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use transfer_model::dates::DAY;
use transfer_model::prep::Prep;
use transfer_model::*;

/// R's NA for numbers: a NaN with 1954 in its low half. A tagged NA has its letter in the byte above.
const NA_REAL: u64 = 0x7FF0_0000_0000_07A2;
const NA_INT: i32 = i32::MIN;

fn damaged() -> Error {
    Error::damaged("This R file ends early or is damaged. In R, save the data again with saveRDS().")
}

fn letter(bits: u64) -> Option<char> {
    let c = ((bits >> 32) & 0xff) as u8;
    (bits & 0xffff_ffff == 1954 && (c.is_ascii_alphabetic() || c == b'_')).then(|| c.to_ascii_lowercase() as char)
}

// ---------------------------------------------------------------- reading

type Attrs = Vec<(String, V)>;

/// An R value. What a data frame cannot be made of is `Other`.
#[derive(Debug, Clone)]
enum V {
    Null,
    Sym(String),
    Real(Vec<f64>, Attrs),
    Int(Vec<i32>, Attrs),
    Bool(Vec<i32>, Attrs),
    Str(Vec<Option<String>>, Attrs),
    List(Vec<V>, Attrs),
    /// A pairlist: tags and values.
    Pairs(Vec<(String, V)>),
    Other(&'static str),
}

impl V {
    fn attrs(&self) -> &[(String, V)] {
        match self {
            V::Real(_, a) | V::Int(_, a) | V::Bool(_, a) | V::Str(_, a) | V::List(_, a) => a,
            _ => &[],
        }
    }
    fn attr(&self, name: &str) -> Option<&V> {
        self.attrs().iter().find(|a| a.0 == name).map(|a| &a.1)
    }
    fn strs(&self) -> Vec<String> {
        if let V::Str(v, _) = self { v.iter().map(|s| s.clone().unwrap_or_default()).collect() } else { Vec::new() }
    }
    fn is(&self, class: &str) -> bool {
        self.attr("class").is_some_and(|c| c.strs().iter().any(|s| s == class))
    }
    fn nums(&self) -> Option<Vec<f64>> {
        match self {
            V::Real(v, _) => Some(v.clone()),
            V::Int(v, _) | V::Bool(v, _) => Some(v.iter().map(|x| if *x == NA_INT { f64::NAN } else { f64::from(*x) }).collect()),
            _ => None,
        }
    }
    fn len(&self) -> usize {
        match self {
            V::Real(v, _) => v.len(),
            V::Int(v, _) | V::Bool(v, _) => v.len(),
            V::Str(v, _) => v.len(),
            V::List(v, _) => v.len(),
            _ => 0,
        }
    }
    fn with(self, more: Attrs) -> V {
        match self {
            V::Real(v, _) => V::Real(v, more),
            V::Int(v, _) => V::Int(v, more),
            V::Bool(v, _) => V::Bool(v, more),
            V::Str(v, _) => V::Str(v, more),
            V::List(v, _) => V::List(v, more),
            v => v,
        }
    }
}

struct Rd<'a> {
    b: &'a [u8],
    pos: usize,
    /// Symbols and environments seen so far, which later parts name by number.
    refs: Vec<String>,
    native: Option<&'static encoding_rs::Encoding>,
    bad: usize,
    depth: usize,
    ctl: Ctl,
}

impl<'a> Rd<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.pos.checked_add(n).filter(|e| *e <= self.b.len()).ok_or_else(damaged)?;
        let s = &self.b[self.pos..end];
        self.pos = end;
        Ok(s)
    }
    fn int(&mut self) -> Result<i32> {
        Ok(i32::from_be_bytes(self.take(4)?.try_into().expect("four bytes")))
    }
    /// A length, checked against what is left: each item takes at least `size` bytes.
    fn len(&mut self, size: usize) -> Result<usize> {
        let n = match self.int()? {
            -1 => {
                let hi = i64::from(self.int()?);
                (hi << 32) | i64::from(self.int()? as u32)
            }
            n => i64::from(n),
        };
        usize::try_from(n).ok().filter(|n| n.checked_mul(size).is_some_and(|b| b <= self.b.len() - self.pos)).ok_or_else(damaged)
    }
    fn chars(&mut self) -> Result<Option<String>> {
        let flags = self.int()?;
        if flags & 0xff != 9 {
            return Err(damaged());
        }
        let n = self.int()?;
        if n < 0 {
            return Ok(None);
        }
        let b = self.take(n as usize)?;
        let level = flags >> 12;
        let enc = if level & 4 != 0 { encoding_rs::WINDOWS_1252 } else { self.native.filter(|_| level & 8 == 0).unwrap_or(encoding_rs::UTF_8) };
        Ok(Some(match std::str::from_utf8(b) {
            Ok(s) if enc == encoding_rs::UTF_8 || b.is_ascii() => s.to_string(),
            _ => {
                let enc = if enc == encoding_rs::UTF_8 { encoding_rs::WINDOWS_1252 } else { enc };
                let (s, bad) = enc.decode_without_bom_handling(b);
                self.bad += usize::from(bad);
                s.into_owned()
            }
        }))
    }
    fn attributes(&mut self, has: bool) -> Result<Attrs> {
        if !has {
            return Ok(Vec::new());
        }
        Ok(if let V::Pairs(p) = self.item()? { p } else { Vec::new() })
    }
    fn item(&mut self) -> Result<V> {
        self.ctl.check()?;
        self.depth += 1;
        if self.depth > 200 {
            return Err(Error::unsupported("This R file is nested too deeply to be a data frame."));
        }
        let v = self.item_at();
        self.depth -= 1;
        v
    }
    fn item_at(&mut self) -> Result<V> {
        let flags = self.int()?;
        let has = flags & 0x200 != 0;
        Ok(match flags & 0xff {
            254 | 242 | 241 | 253 | 252 | 251 => V::Null,
            1 => {
                let s = self.chars()?.unwrap_or_default();
                self.refs.push(s.clone());
                V::Sym(s)
            }
            255 => {
                let i = match flags >> 8 {
                    0 => self.int()?,
                    i => i,
                };
                V::Sym(self.refs.get((i as usize).wrapping_sub(1)).cloned().ok_or_else(damaged)?)
            }
            // A pairlist, read along its length rather than by nesting.
            2 | 6 | 239 | 240 => {
                let mut out = Vec::new();
                let mut f = flags;
                loop {
                    if f & 0x200 != 0 {
                        self.item()?;
                    }
                    let tag = if f & 0x400 != 0 { if let V::Sym(s) = self.item()? { s } else { String::new() } } else { String::new() };
                    out.push((tag, self.item()?));
                    let at = self.pos;
                    f = self.int()?;
                    if !matches!(f & 0xff, 2 | 6 | 239 | 240) {
                        if f & 0xff != 254 {
                            self.pos = at;
                            self.item()?;
                        }
                        break;
                    }
                }
                V::Pairs(out)
            }
            10 => {
                let n = self.len(4)?;
                let v = self.take(n * 4)?.chunks_exact(4).map(|c| i32::from_be_bytes(c.try_into().expect("four bytes"))).collect();
                V::Bool(v, self.attributes(has)?)
            }
            13 => {
                let n = self.len(4)?;
                let v = self.take(n * 4)?.chunks_exact(4).map(|c| i32::from_be_bytes(c.try_into().expect("four bytes"))).collect();
                V::Int(v, self.attributes(has)?)
            }
            14 => {
                let n = self.len(8)?;
                let v = self.take(n * 8)?.chunks_exact(8).map(|c| f64::from_be_bytes(c.try_into().expect("eight bytes"))).collect();
                V::Real(v, self.attributes(has)?)
            }
            15 => {
                let n = self.len(16)?;
                self.take(n * 16)?;
                self.attributes(has)?;
                V::Other("complex numbers")
            }
            16 => {
                let n = self.len(8)?;
                let v = (0..n).map(|_| self.chars()).collect::<Result<_>>()?;
                V::Str(v, self.attributes(has)?)
            }
            19 | 20 => {
                let n = self.len(4)?;
                let v = (0..n).map(|_| self.item()).collect::<Result<_>>()?;
                V::List(v, self.attributes(has)?)
            }
            24 => {
                let n = self.len(1)?;
                self.take(n)?;
                self.attributes(has)?;
                V::Other("raw bytes")
            }
            3 | 5 => {
                if has {
                    self.item()?;
                }
                for _ in 0..3 {
                    self.item()?;
                }
                V::Other("functions")
            }
            4 => {
                self.int()?;
                self.refs.push(String::new());
                for _ in 0..4 {
                    self.item()?;
                }
                V::Other("environments")
            }
            7 | 8 => {
                let n = self.len(1)?;
                self.take(n)?;
                V::Other("functions")
            }
            22 => {
                self.refs.push(String::new());
                self.item()?;
                self.item()?;
                self.attributes(has)?;
                V::Other("pointers")
            }
            23 => {
                self.refs.push(String::new());
                self.attributes(has)?;
                V::Other("pointers")
            }
            25 => {
                self.attributes(has)?;
                V::Other("S4 objects")
            }
            247 | 249 | 250 => {
                self.int()?;
                let n = self.len(8)?;
                for _ in 0..n {
                    self.chars()?;
                }
                self.refs.push(String::new());
                V::Other("environments")
            }
            // A value stored in a compact form: its class, its state, its attributes.
            238 => {
                let class = if let V::Pairs(p) = self.item()? { p.into_iter().next().map(|p| p.1) } else { None };
                let state = self.item()?;
                let attrs = if let V::Pairs(p) = self.item()? { p } else { Vec::new() };
                compact(if let Some(V::Sym(s)) = &class { s } else { "" }, state)?.with(attrs)
            }
            _ => return Err(Error::unsupported("This R file holds something this program does not read. In R, save just the data frame with saveRDS().")),
        })
    }
}

fn compact(class: &str, state: V) -> Result<V> {
    let first = |v: V| match v {
        V::Pairs(p) => p.into_iter().next().map(|p| p.1),
        V::List(l, _) => l.into_iter().next(),
        _ => None,
    };
    Ok(match class {
        "compact_intseq" | "compact_realseq" => {
            let s = state.nums().filter(|s| s.len() == 3).ok_or_else(damaged)?;
            let n = s[0];
            if !(0.0..=limits::CELLS as f64).contains(&n) {
                return Err(damaged());
            }
            let v = (0..n as usize).map(|i| s[1] + s[2] * i as f64);
            if class == "compact_intseq" { V::Int(v.map(|x| x as i32).collect(), Vec::new()) } else { V::Real(v.collect(), Vec::new()) }
        }
        // Numbers waiting to be turned into text.
        "deferred_string" => match first(state).ok_or_else(damaged)? {
            V::Int(v, _) => V::Str(v.into_iter().map(|x| (x != NA_INT).then(|| x.to_string())).collect(), Vec::new()),
            v => {
                let v = v.nums().ok_or_else(damaged)?;
                V::Str(v.into_iter().map(|x| if x.is_nan() { None } else { Some(r_number(x)) }).collect(), Vec::new())
            }
        },
        c if c.starts_with("wrap_") => first(state).ok_or_else(damaged)?,
        _ => return Err(Error::unsupported("This R file stores a column in a way this program does not know. In R, save the data again with saveRDS(data, file, version = 2).")),
    })
}

/// A number as R writes it when it turns it into text: 15 digits, and 1e+05 for a long round number.
fn r_number(x: f64) -> String {
    let short: f64 = format!("{x:.14e}").parse().unwrap_or(x);
    let plain = fmt_num(short);
    if short == 0.0 || !short.is_finite() {
        return plain;
    }
    let e = format!("{short:e}");
    let (m, p) = e.split_once('e').unwrap_or((&e, "0"));
    let p: i32 = p.parse().unwrap_or(0);
    let sci = format!("{m}e{}{:02}", if p < 0 { '-' } else { '+' }, p.abs());
    if sci.len() < plain.len() { sci } else { plain }
}

struct Capped(Vec<u8>);

impl Write for Capped {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        if (self.0.len() + b.len()) as u64 > limits::UNPACKED {
            return Err(std::io::ErrorKind::FileTooLarge.into());
        }
        self.0.extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Takes off a gzip, bzip2 or xz layer.
pub fn unpack(b: &[u8]) -> Result<std::borrow::Cow<'_, [u8]>> {
    let mut out = Capped(Vec::new());
    let mut r: Box<dyn Read + '_> = if b.starts_with(&[0x1f, 0x8b]) {
        Box::new(flate2::read::MultiGzDecoder::new(b))
    } else if b.starts_with(b"BZh") {
        Box::new(bzip2_rs::DecoderReader::new(b))
    } else if b.starts_with(&[0xfd, b'7', b'z', b'X', b'Z', 0]) {
        let mut input = std::io::BufReader::new(b);
        let r = lzma_rs::xz_decompress(&mut input, &mut out);
        return if r.is_ok() { Ok(out.0.into()) } else { Err(if out.0.len() as u64 > limits::UNPACKED - (1 << 20) { too_big() } else { damaged() }) };
    } else if b.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
        return Err(Error::unsupported("This R file is packed with zstd, which this program does not read. In R, save it again with saveRDS(data, file)."));
    } else {
        return Ok(b.into());
    };
    match std::io::copy(&mut r, &mut out) {
        Ok(_) => Ok(out.0.into()),
        Err(e) if e.kind() == std::io::ErrorKind::FileTooLarge => Err(too_big()),
        Err(_) => Err(damaged()),
    }
}

fn too_big() -> Error {
    Error::too_large("This file unpacks to more than 4 GB, more than this release can work with.")
}

pub fn read(b: &[u8], o: &ReadOptions) -> Result<Dataset> {
    let b = unpack(b)?;
    if b.starts_with(b"RDX") || b.starts_with(b"RDA") {
        return Err(Error::unsupported("This is an .RData file, which can hold many things. In R, load it, then save the one data frame you need: saveRDS(mydata, \"mydata.rds\")."));
    }
    if b.starts_with(b"A\n") || b.starts_with(b"B\n") {
        return Err(Error::unsupported("This R file was saved in an unusual form (text, or not portable). In R, save it again with saveRDS(data, file)."));
    }
    if !b.starts_with(b"X\n") {
        return Err(Error::damaged("This is not an R data file, or it is damaged."));
    }
    let mut r = Rd { b: &b, pos: 2, refs: Vec::new(), native: None, bad: 0, depth: 0, ctl: o.ctl.clone() };
    let version = r.int()?;
    r.take(8)?;
    match version {
        2 => {}
        3 => {
            let n = r.len(1)?;
            r.native = std::str::from_utf8(r.take(n)?).ok().and_then(|s| encoding_rs::Encoding::for_label(s.as_bytes()));
        }
        _ => return Err(Error::unsupported("This R file is in a newer form than this program knows. In R, save it again with saveRDS(data, file, version = 2).")),
    }
    if let Some(n) = &o.encoding {
        r.native = encoding_rs::Encoding::for_label(n.as_bytes());
    }
    let top = r.item()?;
    let bad = r.bad;
    if !top.is("data.frame") {
        let what = match &top {
            V::List(..) => "a list",
            V::Other(w) => w,
            V::Null | V::Sym(_) | V::Pairs(_) => "no data",
            _ => "one vector or matrix",
        };
        return Err(Error::unsupported(format!("This R file holds {what}, not a data frame. In R, save one data frame: saveRDS(mydata, \"mydata.rds\").")));
    }
    let names = top.attr("names").map(V::strs).unwrap_or_default();
    let label = top.attr("label").map(V::strs).and_then(|s| s.into_iter().next()).unwrap_or_default();
    let row_names = top.attr("row.names").cloned();
    let V::List(cols, _) = top else { return Err(damaged()) };
    if cols.len() != names.len() {
        return Err(damaged());
    }
    let n = match &row_names {
        Some(V::Int(v, _)) if v.len() == 2 && v[0] == NA_INT => v[1].unsigned_abs() as usize,
        Some(v) => v.len(),
        None => cols.first().map_or(0, V::len),
    };
    check_cells(n, cols.len())?;
    let mut ds = Dataset { label, n_rows: n, ..Default::default() };
    if let Some(V::Str(v, _)) = row_names {
        if !v.iter().enumerate().all(|(i, s)| s.as_deref() == Some(&(i + 1).to_string())) {
            let mut name = "row_name".to_string();
            while names.contains(&name) {
                name.push('_');
            }
            ds.notes.push(Finding::changed_all(Topic::Structure, format!("The names of the rows became a text variable, {name}"), 1));
            ds.columns.push(Column::text(&name, v));
        }
    }
    let mut left: Vec<(String, &str)> = Vec::new();
    for (name, v) in names.into_iter().zip(cols) {
        match column(&name, v, n, &mut ds.notes) {
            Ok(c) => ds.columns.push(c),
            Err(w) => left.push((name, w)),
        }
    }
    for (name, what) in left {
        ds.notes.push(Finding::lost(Topic::Structure, &name, format!("The whole variable: it holds {what}, not one value for each case"), 1));
    }
    if bad > 0 {
        ds.notes.push(text::unreadable(bad, "R"));
    }
    Ok(ds)
}

fn column(name: &str, v: V, n: usize, notes: &mut Vec<Finding>) -> std::result::Result<Column, &'static str> {
    match &v {
        V::Other(w) => return Err(w),
        V::List(..) if v.is("POSIXlt") => return Err("times kept as lists (POSIXlt)"),
        V::List(..) => return Err("lists"),
        V::Null | V::Sym(_) | V::Pairs(_) => return Err("nothing"),
        _ => {}
    }
    if v.len() != n {
        return Err(if v.attr("dim").is_some() { "a matrix" } else { "a different number of values" });
    }
    let mut var = Variable::new(name, VarType::Number);
    let one = |a: &str| v.attr(a).map(V::strs).and_then(|s| s.into_iter().next());
    var.label = one("label").unwrap_or_default();
    var.level = one("measurement_level").and_then(|s| Level::from_word(&s));
    var.extras.stata_format = one("format.stata");
    var.extras.sas_format = one("format.sas");
    if let V::Int(codes, _) = &v {
        if v.is("factor") {
            let levels = v.attr("levels").map(V::strs).unwrap_or_default();
            var.value_labels = levels.into_iter().enumerate().map(|(i, label)| ValueLabel { value: Scalar::Num(i as f64 + 1.0), label }).collect();
            var.level.get_or_insert(if v.is("ordered") { Level::Ordinal } else { Level::Nominal });
            var.extras.r_factor = true;
            let x = codes.iter().map(|c| if *c == NA_INT { f64::NAN } else { f64::from(*c) }).collect();
            return Ok(Column::new(var, ColumnData::Num(x)));
        }
    }
    // Labels, in the units the values are stored in; shifted below for dates.
    let keys: Option<(Vec<Option<Scalar>>, Vec<Option<char>>)> = v.attr("labels").map(|l| match l {
        V::Str(s, _) => (s.iter().map(|s| s.clone().map(Scalar::Text)).collect(), vec![None; s.len()]),
        l => {
            let x = l.nums().unwrap_or_default();
            (x.iter().map(|x| (!x.is_nan()).then_some(Scalar::Num(*x))).collect(), x.iter().map(|x| if x.is_nan() { letter(x.to_bits()) } else { None }).collect())
        }
    });
    let words = v.attr("labels").and_then(|l| l.attr("names")).map(V::strs).unwrap_or_default();
    if let Some((vals, tags)) = keys {
        for ((value, tag), label) in vals.into_iter().zip(tags).zip(words) {
            match (value, tag) {
                (Some(value), _) => var.value_labels.push(ValueLabel { value, label }),
                (None, Some(t)) => drop(var.reason_labels.insert(t, label)),
                _ => {}
            }
        }
    }
    if let Some(m) = v.attr("na_values") {
        var.missing.codes = match m {
            V::Str(s, _) => s.iter().flatten().cloned().map(Scalar::Text).collect(),
            m => m.nums().unwrap_or_default().into_iter().filter(|x| !x.is_nan()).map(Scalar::Num).collect(),
        };
    }
    if let Some(&[a, b]) = v.attr("na_range").and_then(V::nums).as_deref() {
        var.missing.range = Some((a, b));
    }
    if let V::Str(s, _) = v {
        var.var_type = VarType::Text;
        var.missing.range = None;
        return Ok(Column::new(var, ColumnData::Text(s)));
    }
    if matches!(v, V::Bool(..)) {
        var.value_labels = crate::yes_no();
        var.level.get_or_insert(Level::Nominal);
        notes.push(Finding::changed(Topic::Other, name, "TRUE and FALSE became 1 and 0 with labels", 1));
    }
    let mut reasons = Reasons::new();
    let mut x = v.nums().unwrap_or_default();
    if v.is("integer64") {
        let mut far = 0;
        for y in &mut x {
            let i = y.to_bits() as i64;
            far += usize::from(i != i64::MIN && i.unsigned_abs() > 1 << 53);
            *y = if i == i64::MIN { f64::NAN } else { i as f64 };
        }
        if far > 0 {
            notes.push(Finding::lost(Topic::Numbers, name, "The last digits of whole numbers too long for an ordinary number", far));
        }
    }
    for (r, y) in x.iter_mut().enumerate().filter(|(_, y)| y.is_nan()) {
        if let Some(l) = letter(y.to_bits()) {
            reasons.insert(r as u32, l);
        }
        *y = f64::NAN;
    }
    if v.is("Date") {
        var.var_type = VarType::Date;
        notes.extend(crate::whole_days(name, &mut x));
    } else if v.is("POSIXct") {
        var.var_type = VarType::DateTime;
        if let Some(z) = one("tzone").filter(|z| !z.is_empty() && !["UTC", "GMT", "Etc/UTC"].contains(&z.as_str())) {
            notes.push(Finding::changed(Topic::Dates, name, format!("Times shown in the zone {z} in R are given in universal time (UTC)"), 1));
        }
    } else if v.is("difftime") {
        let unit = one("units").unwrap_or_default();
        let by = match unit.as_str() {
            "secs" => 1.0,
            "mins" => 60.0,
            "hours" => 3600.0,
            "days" => DAY,
            "weeks" => 7.0 * DAY,
            _ => return Err("time in units this program does not know"),
        };
        var.var_type = VarType::Time;
        x.iter_mut().for_each(|y| *y *= by);
    }
    Ok(Column { var, data: ColumnData::Num(x), reasons })
}

// ---------------------------------------------------------------- writing

pub fn prepare(ds: &Dataset, o: &WriteOptions) -> Prep {
    let mut p = Prep::new(ds, "R", o.choices);
    p.list_extras(false);
    // R dates cannot be declared missing, and can carry letters.
    p.letters_for(true, |v| v.var_type.is_time());
    p.drop_date_labels(false);
    p.findings.sort_by_key(|f| f.kind);
    p
}

struct W(Vec<u8>);

/// What the writer needs of R's values.
enum R<'a> {
    Real(&'a mut dyn Iterator<Item = u64>, usize),
    Int(Vec<i32>),
    Str(&'a mut dyn Iterator<Item = Option<&'a str>>, usize),
}

impl W {
    fn int(&mut self, x: i32) {
        self.0.extend_from_slice(&x.to_be_bytes());
    }
    fn chars(&mut self, s: Option<&str>) {
        let Some(s) = s else {
            self.int(9);
            return self.int(-1);
        };
        self.int(9 | if s.is_ascii() { 64 << 12 } else { 8 << 12 });
        self.int(s.len() as i32);
        self.0.extend_from_slice(s.as_bytes());
    }
    fn head(&mut self, t: i32, n: usize, attrs: &BTreeMap<&str, Vec<u8>>) {
        let object = if attrs.contains_key("class") { 0x100 } else { 0 };
        self.int(t | object | if attrs.is_empty() { 0 } else { 0x200 });
        self.int(n as i32);
    }
    fn tail(&mut self, attrs: &BTreeMap<&str, Vec<u8>>) {
        if attrs.is_empty() {
            return;
        }
        for (name, v) in attrs {
            self.int(0x402);
            self.int(1);
            self.chars(Some(name));
            self.0.extend_from_slice(v);
        }
        self.int(254);
    }
    fn value(&mut self, v: R<'_>, attrs: &BTreeMap<&str, Vec<u8>>) {
        match v {
            R::Real(x, n) => {
                self.head(14, n, attrs);
                x.for_each(|b| self.0.extend_from_slice(&b.to_be_bytes()));
            }
            R::Int(x) => {
                self.head(13, x.len(), attrs);
                x.iter().for_each(|i| self.int(*i));
            }
            R::Str(x, n) => {
                self.head(16, n, attrs);
                x.for_each(|s| self.chars(s));
            }
        }
        self.tail(attrs);
    }
}

fn strs(v: &[&str]) -> Vec<u8> {
    let mut w = W(Vec::new());
    w.value(R::Str(&mut v.iter().map(|s| Some(*s)), v.len()), &BTreeMap::new());
    w.0
}

fn reals(v: &[u64], names: Option<&[&str]>) -> Vec<u8> {
    let mut w = W(Vec::new());
    let a = names.map(|n| BTreeMap::from([("names", strs(n))])).unwrap_or_default();
    w.value(R::Real(&mut v.iter().copied(), v.len()), &a);
    w.0
}

fn tagged(l: char) -> u64 {
    NA_REAL | (u64::from(l as u8) << 32)
}

fn is_factor(c: &Column) -> bool {
    let v = &c.var;
    v.extras.r_factor
        && v.missing.is_empty()
        && c.reasons.is_empty()
        && v.value_labels.iter().enumerate().all(|(i, l)| l.value.num() == Some(i as f64 + 1.0))
        && c.nums().is_some_and(|x| x.iter().all(|x| x.is_nan() || (x.fract() == 0.0 && *x >= 1.0 && *x <= v.value_labels.len() as f64)))
}

pub fn write(ds: &Dataset, o: &WriteOptions) -> Result<Vec<u8>> {
    let mut w = W(b"X\n".to_vec());
    w.int(2);
    w.int((4 << 16) | (6 << 8) | 1);
    w.int((2 << 16) | (3 << 8));
    let n = ds.n_rows;
    let mut frame = BTreeMap::from([("class", strs(&["data.frame"])), ("names", strs(&ds.columns.iter().map(|c| c.var.name.as_str()).collect::<Vec<_>>()))]);
    let mut rows = W(Vec::new());
    rows.value(R::Int(vec![NA_INT, -(n as i32)]), &BTreeMap::new());
    frame.insert("row.names", rows.0);
    if !ds.label.is_empty() {
        frame.insert("label", strs(&[&ds.label]));
    }
    w.head(19, ds.columns.len(), &frame);
    for (k, c) in ds.columns.iter().enumerate() {
        o.ctl.step(k * 1024, ds.columns.len() * 1024)?;
        let v = &c.var;
        let mut a: BTreeMap<&str, Vec<u8>> = BTreeMap::new();
        if !v.label.is_empty() {
            a.insert("label", strs(&[&v.label]));
        }
        if is_factor(c) {
            let ordered = v.level == Some(Level::Ordinal);
            if !ordered && v.level != Some(Level::Nominal) {
                a.insert("measurement_level", strs(&[v.level.map_or("", Level::word)]));
            }
            a.insert("levels", strs(&v.value_labels.iter().map(|l| l.label.as_str()).collect::<Vec<_>>()));
            a.insert("class", if ordered { strs(&["ordered", "factor"]) } else { strs(&["factor"]) });
            w.value(R::Int(c.nums().unwrap_or(&[]).iter().map(|x| if x.is_nan() { NA_INT } else { *x as i32 }).collect()), &a);
            continue;
        }
        if let Some(l) = v.level {
            a.insert("measurement_level", strs(&[l.word()]));
        }
        let text = c.is_text();
        let words: Vec<&str> = v.value_labels.iter().map(|l| l.label.as_str()).chain(v.reason_labels.values().map(String::as_str)).collect();
        let codes: Vec<String> = v.missing.codes.iter().map(Scalar::display).collect();
        if !words.is_empty() && !v.var_type.is_time() {
            let labels = if text {
                let mut x = W(Vec::new());
                let vals: Vec<&str> = v.value_labels.iter().filter_map(|l| l.value.text()).collect();
                x.value(R::Str(&mut vals.iter().map(|s| Some(*s)), vals.len()), &BTreeMap::from([("names", strs(&words))]));
                x.0
            } else {
                let vals: Vec<u64> = v.value_labels.iter().filter_map(|l| l.value.num()).map(f64::to_bits).chain(v.reason_labels.keys().map(|l| tagged(*l))).collect();
                reals(&vals, Some(&words))
            };
            a.insert("labels", labels);
        }
        if !codes.is_empty() {
            let nums: Vec<u64> = v.missing.codes.iter().filter_map(Scalar::num).map(f64::to_bits).collect();
            a.insert("na_values", if text { strs(&codes.iter().map(String::as_str).collect::<Vec<_>>()) } else { reals(&nums, None) });
        }
        if let Some((lo, hi)) = v.missing.range {
            a.insert("na_range", reals(&[lo.to_bits(), hi.to_bits()], None));
        }
        let base = if text { "character" } else { "double" };
        match v.var_type {
            VarType::Date => drop(a.insert("class", strs(&["Date"]))),
            VarType::DateTime => {
                a.insert("class", strs(&["POSIXct", "POSIXt"]));
                a.insert("tzone", strs(&["UTC"]));
            }
            VarType::Time => {
                a.insert("class", strs(&["hms", "difftime"]));
                a.insert("units", strs(&["secs"]));
            }
            _ if !v.missing.is_empty() => drop(a.insert("class", strs(&["haven_labelled_spss", "haven_labelled", "vctrs_vctr", base]))),
            _ if a.contains_key("labels") => drop(a.insert("class", strs(&["haven_labelled", "vctrs_vctr", base]))),
            _ => {}
        }
        match &c.data {
            ColumnData::Text(t) => w.value(R::Str(&mut t.iter().map(Option::as_deref), n), &a),
            ColumnData::Num(x) => {
                let mut bits = x.iter().enumerate().map(|(r, y)| if y.is_nan() { c.reasons.get(&(r as u32)).map_or(NA_REAL, |l| tagged(*l)) } else { y.to_bits() });
                w.value(R::Real(&mut bits, n), &a);
            }
        }
    }
    w.tail(&frame);
    // Packed as saveRDS() packs, with no time or name inside, so the same data give the same file.
    let mut z = flate2::GzBuilder::new().write(Vec::new(), flate2::Compression::new(6));
    let io = |e| Error::io("The R file could not be written", e);
    z.write_all(&w.0).map_err(io)?;
    z.finish().map_err(io)
}

#[cfg(test)]
mod tests {
    #[test]
    fn numbers_as_r_writes_them() {
        for (x, s) in [(100_000.0, "1e+05"), (123_456.0, "123456"), (0.1, "0.1"), (1e-5, "1e-05"), (1e15, "1e+15"), (0.1 + 0.2, "0.3"), (-2.5, "-2.5")] {
            assert_eq!(super::r_number(x), s);
        }
    }
}

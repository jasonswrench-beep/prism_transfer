//! Stata data files, .dta. Reads formats 113 to 115 and 117 to 119, in either byte order; writes 118, or 119 past
//! 32,767 variables. From Prism Codebook's reader and writer, with times, notes and dates with missing letters added.
//!
//! When a declared code becomes a letter (99 becomes `.a`), a Stata note on the variable says so in plain words
//! ("Missing .a was 99, Refused"), and a file with such a note gets its number back when it is read. A measurement
//! level travels as a note too ("Measurement level: ordinal").

use std::collections::{BTreeMap, HashMap};
use transfer_model::dates::{days_from_civil, DAY, DAYS_1960};
use transfer_model::names::NameRule;
use transfer_model::prep::{Prep, Unit};
use transfer_model::text::Decoder;
use transfer_model::*;

/// The first missing value of each integer type (`.`); `.a` is one more, and so on to `.z`.
const BYTE_MISS: i64 = 101;
const INT_MISS: i64 = 32_741;
const LONG_MISS: i64 = 2_147_483_621;
const FLOAT_MISS: u32 = 0x7f00_0000;
const DOUBLE_MISS: u64 = 0x7fe0_0000_0000_0000;

fn damaged() -> Error {
    Error::damaged("This Stata file ends early or is damaged. Ask for a new copy, or open it in Stata and save it again.")
}

fn letter(k: u8) -> char {
    (b'a' + k - 1) as char
}

// ---------------------------------------------------------------- storage types

#[derive(Debug, Clone, Copy, PartialEq)]
enum Ty {
    Str(usize),
    StrL,
    Byte,
    Int,
    Long,
    Float,
    Double,
}

impl Ty {
    fn width(self) -> usize {
        match self {
            Ty::Str(n) => n,
            Ty::StrL | Ty::Double => 8,
            Ty::Byte => 1,
            Ty::Int => 2,
            Ty::Long | Ty::Float => 4,
        }
    }
    fn from_new(c: u16) -> Result<Ty> {
        Ok(match c {
            1..=2045 => Ty::Str(c as usize),
            32768 => Ty::StrL,
            65526 => Ty::Double,
            65527 => Ty::Float,
            65528 => Ty::Long,
            65529 => Ty::Int,
            65530 => Ty::Byte,
            _ => return Err(damaged()),
        })
    }
    fn from_old(c: u8) -> Result<Ty> {
        Ok(match c {
            1..=244 => Ty::Str(c as usize),
            251 => Ty::Byte,
            252 => Ty::Int,
            253 => Ty::Long,
            254 => Ty::Float,
            255 => Ty::Double,
            _ => return Err(damaged()),
        })
    }
    fn new_code(self) -> u16 {
        match self {
            Ty::Str(n) => n as u16,
            Ty::StrL => 32768,
            Ty::Double => 65526,
            Ty::Float => 65527,
            Ty::Long => 65528,
            Ty::Int => 65529,
            Ty::Byte => 65530,
        }
    }
}

/// A numeric cell: a number, or a missing value (0 is `.`, 1 to 26 are `.a` to `.z`).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Val {
    Num(f64),
    Miss(u8),
}

fn miss(k: i64) -> Val {
    Val::Miss(k.clamp(0, 26) as u8)
}

fn num_val(ty: Ty, b: &[u8], be: bool) -> Val {
    macro_rules! get {
        ($t:ty, $n:expr) => {{
            let a: [u8; $n] = b[..$n].try_into().unwrap();
            if be {
                <$t>::from_be_bytes(a)
            } else {
                <$t>::from_le_bytes(a)
            }
        }};
    }
    match ty {
        Ty::Byte => {
            let v = b[0] as i8 as i64;
            if v > 100 {
                miss(v - BYTE_MISS)
            } else if v < -127 {
                Val::Miss(0)
            } else {
                Val::Num(v as f64)
            }
        }
        Ty::Int => {
            let v = get!(i16, 2) as i64;
            if v > 32_740 {
                miss(v - INT_MISS)
            } else if v < -32_767 {
                Val::Miss(0)
            } else {
                Val::Num(v as f64)
            }
        }
        Ty::Long => {
            let v = get!(i32, 4) as i64;
            if v > 2_147_483_620 {
                miss(v - LONG_MISS)
            } else if v < -2_147_483_647 {
                Val::Miss(0)
            } else {
                Val::Num(v as f64)
            }
        }
        Ty::Float => {
            let bits = get!(u32, 4);
            if (FLOAT_MISS..0x8000_0000).contains(&bits) {
                miss(((bits - FLOAT_MISS) >> 11) as i64)
            } else {
                let x = f32::from_bits(bits);
                if x.is_finite() {
                    Val::Num(x as f64)
                } else {
                    Val::Miss(0)
                }
            }
        }
        Ty::Double => {
            let bits = get!(u64, 8);
            if (DOUBLE_MISS..0x8000_0000_0000_0000).contains(&bits) {
                miss(((bits - DOUBLE_MISS) >> 40) as i64)
            } else {
                let x = f64::from_bits(bits);
                if x.is_finite() {
                    Val::Num(x)
                } else {
                    Val::Miss(0)
                }
            }
        }
        Ty::Str(_) | Ty::StrL => Val::Miss(0),
    }
}
// ---------------------------------------------------------------- dates

/// What a display format says about the numbers. `None` is an ordinary number.
#[derive(Debug, Clone, Copy, PartialEq)]
enum TimeKind {
    None,
    Date,
    DateTime { leap: bool },
    Time,
    /// Weeks, months, quarters, half years, years and business calendars, kept as their numbers.
    Other,
}

fn time_kind(fmt: &str) -> TimeKind {
    let f = fmt.trim_start_matches('%').trim_start_matches('-');
    if f.starts_with("td") || f.starts_with('d') {
        TimeKind::Date
    } else if let Some(rest) = f.strip_prefix("tc") {
        // A format that shows only hours, minutes and seconds is a time of day.
        if !rest.is_empty() && rest.chars().all(|c| "HhMmSs:. 0".contains(c)) { TimeKind::Time } else { TimeKind::DateTime { leap: false } }
    } else if f.starts_with("tC") {
        TimeKind::DateTime { leap: true }
    } else if f.starts_with('t') {
        TimeKind::Other
    } else {
        TimeKind::None
    }
}

fn fmt_decimals(fmt: &str) -> Option<u8> {
    let (_, rest) = fmt.split_once('.')?;
    rest.trim_end_matches('c').strip_suffix('f')?.parse().ok()
}

/// The days that ended with a leap second, which `%tC` counts and `%tc` does not.
const LEAP_DAYS: [(i64, i64, i64); 27] = [
    (1972, 6, 30),
    (1972, 12, 31),
    (1973, 12, 31),
    (1974, 12, 31),
    (1975, 12, 31),
    (1976, 12, 31),
    (1977, 12, 31),
    (1978, 12, 31),
    (1979, 12, 31),
    (1981, 6, 30),
    (1982, 6, 30),
    (1983, 6, 30),
    (1985, 6, 30),
    (1987, 12, 31),
    (1989, 12, 31),
    (1990, 12, 31),
    (1992, 6, 30),
    (1993, 6, 30),
    (1994, 6, 30),
    (1995, 12, 31),
    (1997, 6, 30),
    (1998, 12, 31),
    (2005, 12, 31),
    (2008, 12, 31),
    (2012, 6, 30),
    (2015, 6, 30),
    (2016, 12, 31),
];

/// The leap seconds counted in a `%tC` value before the second `secs` (since 1960).
fn leap_seconds(secs: f64) -> f64 {
    let start = |i: usize, (y, m, d): (i64, i64, i64)| (days_from_civil(y, m, d) as f64 + 1.0 + DAYS_1960) * DAY + i as f64;
    LEAP_DAYS.iter().enumerate().take_while(|(i, d)| secs >= start(*i, **d)).count() as f64
}

/// A stored number in the model's unit.
fn from_stata(k: TimeKind, x: f64) -> f64 {
    match k {
        TimeKind::Date => x - DAYS_1960,
        TimeKind::DateTime { leap } => {
            let s = x / 1000.0;
            s - if leap { leap_seconds(s) } else { 0.0 } - DAYS_1960 * DAY
        }
        TimeKind::Time => x / 1000.0,
        _ => x,
    }
}

fn to_stata(t: VarType, x: f64) -> f64 {
    match t {
        VarType::Date => x + DAYS_1960,
        VarType::DateTime => ((x + DAYS_1960 * DAY) * 1000.0).round(),
        VarType::Time => (x * 1000.0).round(),
        _ => x,
    }
}

// ---------------------------------------------------------------- reading

struct Rd<'a> {
    b: &'a [u8],
    pos: usize,
    be: bool,
}

impl<'a> Rd<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.pos.checked_add(n).filter(|e| *e <= self.b.len()).ok_or_else(damaged)?;
        let s = &self.b[self.pos..end];
        self.pos = end;
        Ok(s)
    }
    fn uint(&mut self, n: usize) -> Result<u64> {
        Ok(uint_of(self.take(n)?, self.be))
    }
    fn size(&mut self, n: usize) -> Result<usize> {
        usize::try_from(self.uint(n)?).map_err(|_| damaged())
    }
    fn peek(&self, t: &str) -> bool {
        self.b[self.pos..].starts_with(t.as_bytes())
    }
    fn tag(&mut self, t: &str) -> Result<()> {
        if self.peek(t) { self.take(t.len()).map(|_| ()) } else { Err(damaged()) }
    }
}

fn uint_of(s: &[u8], be: bool) -> u64 {
    let add = |v: u64, b: &u8| (v << 8) | u64::from(*b);
    if be { s.iter().fold(0, add) } else { s.iter().rev().fold(0, add) }
}

struct Var {
    name: String,
    ty: Ty,
    fmt: String,
    vlab: String,
    label: String,
}

struct Parsed<'a> {
    release: u16,
    be: bool,
    enc: Decoder,
    vars: Vec<Var>,
    n: usize,
    data: &'a [u8],
    label: String,
    /// (variable or `_dta`, name, contents)
    chars: Vec<(String, String, String)>,
    strls: HashMap<(u64, u64), String>,
    vlabels: HashMap<String, Vec<(i32, String)>>,
}

fn decoder(release: u16, opts: &ReadOptions) -> Result<Decoder> {
    let enc = match &opts.encoding {
        _ if release >= 118 => encoding_rs::UTF_8,
        Some(n) => encoding_rs::Encoding::for_label(n.as_bytes()).ok_or_else(|| Error::settings(format!("\"{n}\" is not an encoding this program knows. Try UTF-8 or windows-1252.")))?,
        None => encoding_rs::WINDOWS_1252,
    };
    Ok(Decoder::new(enc))
}

fn label_table(t: &[u8], be: bool, enc: &Decoder) -> Result<Vec<(i32, String)>> {
    let mut r = Rd { b: t, pos: 0, be };
    let (n, txtlen) = (r.size(4)?, r.size(4)?);
    let off = r.take(n.checked_mul(4).ok_or_else(damaged)?)?;
    let val = r.take(n * 4)?;
    let txt = r.take(txtlen)?;
    let at = |s: &[u8]| uint_of(s, be) as u32;
    Ok(off.chunks_exact(4).zip(val.chunks_exact(4)).map(|(o, v)| (at(v) as i32, enc.cstr(txt.get(at(o) as usize..).unwrap_or(&[])))).collect())
}

fn data_part<'a>(r: &mut Rd<'a>, vars: &[Var], n: usize) -> Result<&'a [u8]> {
    check_cells(n, vars.len())?;
    let width: usize = vars.iter().map(|v| v.ty.width()).sum();
    r.take(width.checked_mul(n).ok_or_else(damaged)?)
}

fn zip_vars(names: Vec<String>, types: Vec<Ty>, fmts: Vec<String>, vlabs: Vec<String>, labels: Vec<String>) -> Vec<Var> {
    names.into_iter().zip(types).zip(fmts).zip(vlabs).zip(labels).map(|((((name, ty), fmt), vlab), label)| Var { name, ty, fmt, vlab, label }).collect()
}

fn read_old<'a>(b: &'a [u8], opts: &ReadOptions) -> Result<Parsed<'a>> {
    let release = u16::from(b[0]);
    let be = match b[1] {
        1 => true,
        2 => false,
        _ => return Err(damaged()),
    };
    let enc = decoder(release, opts)?;
    let mut r = Rd { b, pos: 4, be };
    let k = r.size(2)?;
    let n = r.size(4)?;
    let label = enc.cstr(r.take(81)?);
    r.take(18)?;
    let types = r.take(k)?.iter().map(|c| Ty::from_old(*c)).collect::<Result<_>>()?;
    let field = |r: &mut Rd<'a>, len: usize| -> Result<Vec<String>> { (0..k).map(|_| r.take(len).map(|s| enc.cstr(s))).collect() };
    let names = field(&mut r, 33)?;
    r.take(2 * (k + 1))?;
    let fmts = field(&mut r, if release == 113 { 12 } else { 49 })?;
    let vlabs = field(&mut r, 33)?;
    let labels = field(&mut r, 81)?;
    let mut chars = Vec::new();
    loop {
        let t = r.take(1)?[0];
        let len = r.size(4)?;
        if t == 0 && len == 0 {
            break;
        }
        let c = r.take(len)?;
        if t == 1 && len >= 66 {
            chars.push((enc.cstr(&c[..33]), enc.cstr(&c[33..66]), enc.cstr(&c[66..])));
        }
    }
    let vars = zip_vars(names, types, fmts, vlabs, labels);
    let data = data_part(&mut r, &vars, n)?;
    let mut vlabels = HashMap::new();
    while r.pos + 40 <= b.len() {
        let len = r.size(4)?;
        let name = enc.cstr(r.take(33)?);
        r.take(3)?;
        vlabels.insert(name, label_table(r.take(len)?, be, &enc)?);
    }
    Ok(Parsed { release, be, enc, vars, n, data, label, chars, strls: HashMap::new(), vlabels })
}

fn read_new<'a>(b: &'a [u8], opts: &ReadOptions) -> Result<Parsed<'a>> {
    let mut r = Rd { b, pos: 0, be: false };
    r.tag("<stata_dta><header><release>")?;
    let release: u16 = std::str::from_utf8(r.take(3)?).ok().and_then(|s| s.parse().ok()).ok_or_else(damaged)?;
    match release {
        117..=119 => {}
        120 | 121 => return Err(Error::unsupported("This Stata file has alias variables, which this program does not read. In Stata, turn them into ordinary variables (or drop them), save the file again, then open it here.")),
        _ => return Err(Error::unsupported(format!("This file is in Stata format {release}, which this program does not know. In Stata, use File, Save as, and choose Stata 18 or earlier."))),
    }
    r.tag("</release><byteorder>")?;
    r.be = match r.take(3)? {
        b"MSF" => true,
        b"LSF" => false,
        _ => return Err(damaged()),
    };
    r.tag("</byteorder><K>")?;
    let enc = decoder(release, opts)?;
    let k = r.size(if release >= 119 { 4 } else { 2 })?;
    r.tag("</K><N>")?;
    let n = r.size(if release == 117 { 4 } else { 8 })?;
    r.tag("</N><label>")?;
    let ll = r.size(if release == 117 { 1 } else { 2 })?;
    let label = enc.cstr(r.take(ll)?);
    r.tag("</label><timestamp>")?;
    let tl = r.size(1)?;
    r.take(tl)?;
    r.tag("</timestamp></header><map>")?;
    r.take(14 * 8)?;
    r.tag("</map><variable_types>")?;
    let be = r.be;
    let types = r.take(k.checked_mul(2).ok_or_else(damaged)?)?.chunks_exact(2).map(|c| Ty::from_new(uint_of(c, be) as u16)).collect::<Result<_>>()?;
    r.tag("</variable_types>")?;
    let nlen = if release >= 118 { 129 } else { 33 };
    let field = |r: &mut Rd<'a>, tag: &str, len: usize| -> Result<Vec<String>> {
        r.tag(&format!("<{tag}>"))?;
        let v = (0..k).map(|_| r.take(len).map(|s| enc.cstr(s))).collect::<Result<_>>()?;
        r.tag(&format!("</{tag}>"))?;
        Ok(v)
    };
    let names = field(&mut r, "varnames", nlen)?;
    r.tag("<sortlist>")?;
    r.take((k + 1) * if release >= 119 { 4 } else { 2 })?;
    r.tag("</sortlist>")?;
    let fmts = field(&mut r, "formats", if release >= 118 { 57 } else { 49 })?;
    let vlabs = field(&mut r, "value_label_names", nlen)?;
    let labels = field(&mut r, "variable_labels", if release >= 118 { 321 } else { 81 })?;
    r.tag("<characteristics>")?;
    let mut chars = Vec::new();
    while r.peek("<ch>") {
        r.tag("<ch>")?;
        let len = r.size(4)?;
        let c = r.take(len)?;
        if c.len() >= 2 * nlen {
            chars.push((enc.cstr(&c[..nlen]), enc.cstr(&c[nlen..2 * nlen]), enc.cstr(&c[2 * nlen..])));
        }
        r.tag("</ch>")?;
    }
    r.tag("</characteristics><data>")?;
    let vars = zip_vars(names, types, fmts, vlabs, labels);
    let data = data_part(&mut r, &vars, n)?;
    r.tag("</data><strls>")?;
    let mut strls = HashMap::new();
    while r.peek("GSO") {
        r.take(3)?;
        let key = (r.uint(4)?, r.uint(if release == 117 { 4 } else { 8 })?);
        r.take(1)?;
        let len = r.size(4)?;
        strls.insert(key, enc.cstr(r.take(len)?));
    }
    r.tag("</strls><value_labels>")?;
    let mut vlabels = HashMap::new();
    while r.peek("<lbl>") {
        r.tag("<lbl>")?;
        let len = r.size(4)?;
        let name = enc.cstr(r.take(nlen)?);
        r.take(3)?;
        vlabels.insert(name, label_table(r.take(len)?, r.be, &enc)?);
        r.tag("</lbl>")?;
    }
    r.tag("</value_labels>")?;
    Ok(Parsed { release, be, enc, vars, n, data, label, chars, strls, vlabels })
}

/// What a note this program wrote says. Any other note is left alone.
enum Note {
    Code(char, f64),
    Range(f64, f64),
    Level(Level),
}

fn end_word(x: f64) -> String {
    if x == f64::NEG_INFINITY { "the lowest".into() } else if x == f64::INFINITY { "the highest".into() } else { fmt_num(x) }
}

fn parse_note(s: &str) -> Option<Note> {
    if let Some(l) = s.strip_prefix("Measurement level: ") {
        return Level::from_word(l).map(Note::Level);
    }
    let num = |s: &str| match s {
        "the lowest" => Some(f64::NEG_INFINITY),
        "the highest" => Some(f64::INFINITY),
        s => s.parse::<f64>().ok().filter(|x| x.is_finite()),
    };
    if let Some(r) = s.strip_prefix("Missing range was ") {
        let (a, b) = r.split_once(" to ")?;
        return Some(Note::Range(num(a)?, num(b)?));
    }
    let r = s.strip_prefix("Missing .")?;
    let l = r.chars().next().filter(char::is_ascii_lowercase)?;
    let r = r[1..].strip_prefix(" was ")?;
    Some(Note::Code(l, num(r.split_once(", ").map_or(r, |(n, _)| n))?))
}

pub fn read(b: &[u8], opts: &ReadOptions) -> Result<Dataset> {
    let p = if b.starts_with(b"<stata_dta>") {
        read_new(b, opts)?
    } else if b.len() >= 109 && (113..=115).contains(&b[0]) {
        read_old(b, opts)?
    } else if b.len() >= 60 && (102..=112).contains(&b[0]) && matches!(b[1], 1 | 2) {
        return Err(Error::unsupported("This file was saved by a Stata older than version 8. Open it in a newer Stata and save it again, then open it here."));
    } else {
        return Err(Error::damaged("This is not a Stata data file, or it is damaged."));
    };
    let rec: usize = p.vars.iter().map(|v| v.ty.width()).sum();
    let mut ds = Dataset { label: p.label.clone(), n_rows: p.n, ..Default::default() };
    let mut chars: HashMap<&str, Vec<(&str, &str)>> = HashMap::new();
    let mut private = 0;
    for (v, n, c) in &p.chars {
        // Another program's own settings do not travel, apart from the codes read below.
        if n.starts_with("prismcodebook_") {
            private += usize::from(!matches!(n.as_str(), "prismcodebook_id" | "prismcodebook_missing"));
        }
        chars.entry(v).or_default().push((n, c));
    }
    let own = |n: &str| n.starts_with("prismcodebook_") || n == "note0";
    ds.stata_chars = chars.get("_dta").into_iter().flatten().filter(|(n, _)| !own(n)).map(|(n, c)| (n.to_string(), c.to_string())).collect();
    let mut off = 0;
    for (k, v) in p.vars.iter().enumerate() {
        opts.ctl.step(k * 1024, p.vars.len() * 1024)?;
        let w = v.ty.width();
        let at = |row: usize| &p.data[row * rec + off..row * rec + off + w];
        let kind = if matches!(v.ty, Ty::Str(_) | Ty::StrL) { TimeKind::None } else { time_kind(&v.fmt) };
        let mut var = Variable::new(&v.name, VarType::Number);
        var.label = v.label.clone();
        var.extras.stata_format = Some(v.fmt.clone());
        let mut codes: Vec<(char, f64)> = Vec::new();
        let mut range = None;
        for (n, c) in chars.get(v.name.as_str()).into_iter().flatten() {
            if *n == "prismcodebook_missing" {
                if opts.raw {
                    continue;
                }
                codes.extend(c.split(';').filter_map(|e| e.split_once('=')).filter_map(|(l, x)| Some((l.trim().chars().next()?, x.split('|').next()?.trim().parse().ok()?))));
                continue;
            }
            match n.strip_prefix("note").filter(|d| d.parse::<u32>().is_ok()).and_then(|_| parse_note(c)) {
                Some(Note::Code(..) | Note::Range(..)) if opts.raw => {}
                Some(Note::Code(l, x)) => codes.push((l, x)),
                Some(Note::Range(a, z)) => range = Some((a, z)),
                Some(Note::Level(l)) => var.level = Some(l),
                None if !own(n) => var.extras.stata_chars.push((n.to_string(), c.to_string())),
                None => {}
            }
        }
        let text = |t: Option<String>| t.filter(|t| !t.is_empty());
        let mut reasons = Reasons::new();
        let data = match v.ty {
            Ty::Str(_) => ColumnData::Text((0..p.n).map(|r| text(Some(p.enc.cstr(at(r))))).collect()),
            Ty::StrL => {
                let vl = [4, 2, 3][usize::from(p.release - 117)];
                ColumnData::Text((0..p.n).map(|r| text(p.strls.get(&(uint_of(&at(r)[..vl], p.be), uint_of(&at(r)[vl..], p.be))).cloned())).collect())
            }
            ty => {
                var.var_type = match kind {
                    TimeKind::Date => VarType::Date,
                    TimeKind::DateTime { .. } => VarType::DateTime,
                    TimeKind::Time => VarType::Time,
                    _ => VarType::Number,
                };
                if var.var_type == VarType::Number {
                    var.extras.decimals = fmt_decimals(&v.fmt);
                }
                let mut xs = Vec::with_capacity(p.n);
                for r in 0..p.n {
                    xs.push(match num_val(ty, at(r), p.be) {
                        Val::Num(x) => from_stata(kind, x),
                        Val::Miss(0) => f64::NAN,
                        Val::Miss(m) => {
                            let l = letter(m);
                            match codes.iter().find(|c| c.0 == l) {
                                Some(c) => c.1,
                                None => {
                                    reasons.insert(r as u32, l);
                                    f64::NAN
                                }
                            }
                        }
                    });
                }
                if kind == TimeKind::Date {
                    ds.notes.extend(crate::whole_days(&v.name, &mut xs));
                }
                if kind == (TimeKind::DateTime { leap: true }) {
                    var.extras.stata_format = None;
                    ds.notes.push(Finding::changed(Topic::Dates, &v.name, "Times that count leap seconds (%tC) became ordinary times", 1));
                }
                for (x, l) in p.vlabels.get(&v.vlab).into_iter().flatten() {
                    let m = i64::from(*x) - LONG_MISS;
                    if (1..=26).contains(&m) {
                        let c = letter(m as u8);
                        match codes.iter().find(|k| k.0 == c) {
                            // A label that only repeats the number was put there by the writer.
                            Some((_, y)) if *l == fmt_num(*y) => {}
                            Some((_, y)) => var.value_labels.push(ValueLabel { value: Scalar::Num(*y), label: l.clone() }),
                            None => {
                                var.reason_labels.insert(c, l.clone());
                            }
                        }
                    } else if m < 0 {
                        var.value_labels.push(ValueLabel { value: Scalar::Num(from_stata(kind, f64::from(*x))), label: l.clone() });
                    }
                }
                var.missing.range = range;
                var.missing.codes = codes.iter().filter(|(_, x)| !range.is_some_and(|(a, z)| *x >= a && *x <= z)).map(|(_, x)| Scalar::Num(*x)).collect();
                var.extras.letters = codes;
                ColumnData::Num(xs)
            }
        };
        if matches!(data, ColumnData::Text(_)) {
            var.var_type = VarType::Text;
        }
        off += w;
        ds.columns.push(Column { var, data, reasons });
    }
    let used: std::collections::HashSet<&str> = p.vars.iter().map(|v| v.vlab.as_str()).collect();
    let loose = p.vlabels.keys().filter(|n| !used.contains(n.as_str())).count();
    if loose > 0 {
        ds.notes.push(Finding::lost_all(Topic::ValueLabels, "Sets of value labels that no variable uses", loose));
    }
    if private > 0 {
        ds.notes.push(Finding::lost_all(Topic::Other, "Prism Codebook's own settings (such as scale membership)", private));
    }
    ds.notes.extend(p.enc.finding());
    Ok(ds)
}

// ---------------------------------------------------------------- writing

fn reserved(s: &str) -> bool {
    const WORDS: &[&str] = &["_all", "_b", "byte", "_coef", "_cons", "double", "float", "if", "in", "int", "long", "_n", "_N", "_pi", "_pred", "_rc", "_skip", "strL", "using", "with", "alias"];
    WORDS.contains(&s) || s.strip_prefix("str").is_some_and(|n| !n.starts_with('0') && n.parse::<u32>().is_ok_and(|n| (1..=2045).contains(&n)))
}

const NAMES: NameRule = NameRule {
    max_chars: 32,
    max_bytes: 128,
    first: |c| c.is_ascii_alphabetic() || c == '_' || (!c.is_ascii() && c.is_alphabetic()),
    rest: |c| c.is_ascii_alphanumeric() || c == '_' || (!c.is_ascii() && c.is_alphabetic()),
    reserved,
    ignore_case: false,
};

fn labelable(t: VarType, x: f64) -> bool {
    let y = to_stata(t, x);
    y.fract() == 0.0 && (-2_147_483_647.0..=2_147_483_620.0).contains(&y)
}

pub fn prepare(ds: &Dataset, o: &WriteOptions) -> Prep {
    let mut p = Prep::new(ds, "Stata", o.choices);
    p.list_extras(true);
    p.names(&NAMES);
    p.numbers(f64::from_bits(DOUBLE_MISS).next_down());
    p.blank_text(false);
    p.text_labels();
    p.long_text(2_000_000_000, Unit::Bytes);
    p.codes_to_letters(false);
    // `._` is a SAS missing value; Stata has the letters only.
    let mut under = 0;
    for c in &mut p.ds.columns {
        under += c.reasons.values().filter(|l| **l == '_').count();
        c.reasons.retain(|_, l| *l != '_');
        c.var.reason_labels.remove(&'_');
    }
    if under > 0 {
        p.findings.push(Finding::lost_all(Topic::Missing, "The SAS missing value ._ became an ordinary missing value: Stata has the letters .a to .z only", under));
    }
    p.file_label(80, Unit::Chars);
    p.labels(80, 32_000, Unit::Bytes);
    for c in &mut p.ds.columns {
        let v = &mut c.var;
        let ColumnData::Num(x) = &mut c.data else { continue };
        if v.var_type == VarType::Time && x.iter().any(|y| *y < 0.0 || *y >= DAY) {
            v.var_type = VarType::Number;
            v.extras = Extras { letters: std::mem::take(&mut v.extras.letters), ..Default::default() };
            p.findings.push(Finding::changed(Topic::Dates, &v.name, "Lengths of time became a number of seconds: Stata's times stay within one day", 1));
        }
        if matches!(v.var_type, VarType::DateTime | VarType::Time) {
            let n = x.iter().filter(|y| !y.is_nan() && (*y * 1000.0 - (*y * 1000.0).round()).abs() > 0.02).count();
            x.iter_mut().for_each(|y| *y = (*y * 1000.0).round() / 1000.0);
            if n > 0 {
                p.findings.push(Finding::lost(Topic::Dates, &v.name, "Parts of a second finer than a thousandth", n));
            }
        }
        let before = v.value_labels.len();
        v.value_labels.retain(|l| l.value.num().is_some_and(|y| labelable(v.var_type, y)));
        if v.value_labels.len() < before {
            p.findings.push(Finding::lost(Topic::ValueLabels, &v.name, "Value labels on numbers that are not whole: Stata labels whole numbers only. The values stay", before - v.value_labels.len()));
        }
    }
    p
}

struct W(Vec<u8>);

impl W {
    fn tag(&mut self, s: &str) {
        self.0.extend_from_slice(s.as_bytes());
    }
    fn uint(&mut self, v: u64, n: usize) {
        self.0.extend_from_slice(&v.to_le_bytes()[..n]);
    }
    /// A null-padded field that keeps at least one null.
    fn fixed(&mut self, s: &str, n: usize) {
        let s = text::cut_bytes(s, n - 1);
        self.tag(s);
        self.0.resize(self.0.len() + n - s.len(), 0);
    }
}

fn put_num(w: &mut W, ty: Ty, v: Val) {
    let whole = |x: f64, m: i64| if let Val::Miss(k) = v { m + i64::from(k) } else { x as i64 };
    let x = if let Val::Num(x) = v { x } else { 0.0 };
    match ty {
        Ty::Byte => w.uint(whole(x, BYTE_MISS) as u64, 1),
        Ty::Int => w.uint(whole(x, INT_MISS) as u64, 2),
        Ty::Long => w.uint(whole(x, LONG_MISS) as u64, 4),
        _ => w.uint(if let Val::Miss(k) = v { DOUBLE_MISS + (u64::from(k) << 40) } else { x.to_bits() }, 8),
    }
}

fn storage(c: &Column) -> Ty {
    match &c.data {
        ColumnData::Text(v) => match v.iter().flatten().map(String::len).max().unwrap_or(1).max(1) {
            n if n > 2045 => Ty::StrL,
            n => Ty::Str(n),
        },
        ColumnData::Num(v) => {
            let (mut lo, mut hi) = (0.0f64, 0.0f64);
            for x in v.iter().filter(|x| !x.is_nan()) {
                let x = to_stata(c.var.var_type, *x);
                if x.fract() != 0.0 {
                    return Ty::Double;
                }
                (lo, hi) = (lo.min(x), hi.max(x));
            }
            if lo >= -127.0 && hi <= 100.0 {
                Ty::Byte
            } else if lo >= -32_767.0 && hi <= 32_740.0 {
                Ty::Int
            } else if lo >= -2_147_483_647.0 && hi <= 2_147_483_620.0 {
                Ty::Long
            } else {
                Ty::Double
            }
        }
    }
}

fn format_for(c: &Column, ty: Ty) -> String {
    let want = match c.var.var_type {
        VarType::Date => TimeKind::Date,
        VarType::DateTime => TimeKind::DateTime { leap: false },
        VarType::Time => TimeKind::Time,
        _ => TimeKind::None,
    };
    if let Some(f) = c.var.extras.stata_format.as_ref().filter(|f| f.ends_with('s') == c.is_text() || want != TimeKind::None) {
        let k = time_kind(f);
        if k == want || (k == TimeKind::Other && want == TimeKind::None) {
            return f.clone();
        }
    }
    match (want, ty) {
        (TimeKind::Date, _) => "%td".into(),
        (TimeKind::DateTime { .. }, _) => "%tc".into(),
        (TimeKind::Time, _) => "%tcHH:MM:SS".into(),
        (_, Ty::Str(n)) => format!("%{}s", n.max(9)),
        (_, Ty::StrL) => "%9s".into(),
        (_, Ty::Double) => match c.var.extras.decimals.filter(|d| (1..=16).contains(d)) {
            Some(d) => format!("%{}.{d}f", d + 9),
            None => "%10.0g".into(),
        },
        _ => "%8.0g".into(),
    }
}

/// The notes that carry what Stata has no other place for, before the variable's own notes.
fn notes_of(v: &Variable, had: Option<&Missing>) -> Vec<String> {
    let mut n: Vec<String> = v
        .extras
        .letters
        .iter()
        .map(|(l, x)| match v.reason_labels.get(l).filter(|m| **m != fmt_num(*x)) {
            Some(m) => format!("Missing .{l} was {}, {m}", fmt_num(*x)),
            None => format!("Missing .{l} was {}", fmt_num(*x)),
        })
        .collect();
    if let Some((a, b)) = had.and_then(|m| m.range) {
        n.push(format!("Missing range was {} to {}", end_word(a), end_word(b)));
    }
    if let Some(l) = v.level {
        n.push(format!("Measurement level: {}", l.word()));
    }
    n
}

/// Writes the prepared dataset. `source` is the dataset before preparing, for the ranges its variables declared.
pub fn write(ds: &Dataset, source: &Dataset, o: &WriteOptions) -> Result<Vec<u8>> {
    let k = ds.columns.len();
    let release: u16 = if k > 32_767 { 119 } else { 118 };
    let kn = if release == 119 { 4 } else { 2 };
    let types: Vec<Ty> = ds.columns.iter().map(storage).collect();
    let mut w = W(Vec::new());
    let mut map = [0u64; 14];
    w.tag(&format!("<stata_dta><header><release>{release}</release><byteorder>LSF</byteorder><K>"));
    w.uint(k as u64, kn);
    w.tag("</K><N>");
    w.uint(ds.n_rows as u64, 8);
    w.tag("</N><label>");
    w.uint(ds.label.len() as u64, 2);
    w.tag(&ds.label);
    w.tag("</label><timestamp>");
    let (y, m, d) = dates::civil_from_days((o.stamp / DAY).floor() as i64);
    let t = dates::show(VarType::DateTime, o.stamp.floor());
    let stamp = format!("{d:02} {} {y:04} {}", crate::MONTHS[(m - 1) as usize], t.get(11..16).unwrap_or("00:00"));
    w.uint(stamp.len() as u64, 1);
    w.tag(&stamp);
    w.tag("</timestamp></header>");
    map[1] = w.0.len() as u64;
    w.tag("<map>");
    let map_at = w.0.len();
    w.0.resize(map_at + 14 * 8, 0);
    w.tag("</map>");
    let mut section = |w: &mut W, i: usize, name: &str, body: &mut dyn FnMut(&mut W) -> Result<()>| -> Result<()> {
        map[i] = w.0.len() as u64;
        w.tag(&format!("<{name}>"));
        body(w)?;
        w.tag(&format!("</{name}>"));
        Ok(())
    };
    let each = |w: &mut W, f: &dyn Fn(&mut W, usize, &Column)| -> Result<()> {
        ds.columns.iter().enumerate().for_each(|(j, c)| f(w, j, c));
        Ok(())
    };
    let labelled = |c: &Column| !(c.var.value_labels.is_empty() && c.var.reason_labels.is_empty());
    section(&mut w, 2, "variable_types", &mut |w| each(w, &|w, j, _| w.uint(u64::from(types[j].new_code()), 2)))?;
    section(&mut w, 3, "varnames", &mut |w| each(w, &|w, _, c| w.fixed(&c.var.name, 129)))?;
    section(&mut w, 4, "sortlist", &mut |w| {
        w.0.resize(w.0.len() + (k + 1) * kn, 0);
        Ok(())
    })?;
    section(&mut w, 5, "formats", &mut |w| each(w, &|w, j, c| w.fixed(&format_for(c, types[j]), 57)))?;
    section(&mut w, 6, "value_label_names", &mut |w| each(w, &|w, _, c| w.fixed(if labelled(c) { &c.var.name } else { "" }, 129)))?;
    section(&mut w, 7, "variable_labels", &mut |w| each(w, &|w, _, c| w.fixed(&c.var.label, 321)))?;
    section(&mut w, 8, "characteristics", &mut |w| {
        let put = |w: &mut W, var: &str, own: Vec<String>, chars: &[(String, String)]| {
            let is_note = |n: &str| n.strip_prefix("note").is_some_and(|d| d.parse::<u32>().is_ok());
            let notes: Vec<&str> = own.iter().map(String::as_str).chain(chars.iter().filter(|c| is_note(&c.0)).map(|c| c.1.as_str())).collect();
            let mut all: Vec<(String, String)> = chars.iter().filter(|c| !is_note(&c.0)).cloned().collect();
            if !notes.is_empty() {
                all.push(("note0".into(), notes.len().to_string()));
                all.extend(notes.iter().enumerate().map(|(i, n)| (format!("note{}", i + 1), text::cut_bytes(n, 67_783).to_string())));
            }
            for (name, text) in all {
                w.tag("<ch>");
                w.uint((2 * 129 + text.len() + 1) as u64, 4);
                w.fixed(var, 129);
                w.fixed(&name, 129);
                w.tag(&text);
                w.0.push(0);
                w.tag("</ch>");
            }
        };
        put(w, "_dta", Vec::new(), &ds.stata_chars);
        for (j, c) in ds.columns.iter().enumerate() {
            let had = source.columns.get(j).filter(|s| !s.is_text()).map(|s| &s.var.missing).filter(|_| !c.var.extras.letters.is_empty());
            put(w, &c.var.name, notes_of(&c.var, had), &c.var.extras.stata_chars);
        }
        Ok(())
    })?;
    let mut gsos: Vec<(usize, usize)> = Vec::new();
    section(&mut w, 9, "data", &mut |w| {
        let vl = if release == 118 { 2 } else { 3 };
        for r in 0..ds.n_rows {
            o.ctl.step(r, ds.n_rows)?;
            for (j, c) in ds.columns.iter().enumerate() {
                match &c.data {
                    ColumnData::Num(v) => {
                        let x = to_stata(c.var.var_type, v[r]);
                        let miss = || c.reasons.get(&(r as u32)).map_or(0, |l| *l as u8 - b'a' + 1);
                        put_num(w, types[j], if x.is_nan() { Val::Miss(miss()) } else { Val::Num(x) });
                    }
                    ColumnData::Text(v) => {
                        let t = v[r].as_deref().unwrap_or("");
                        if let Ty::Str(n) = types[j] {
                            w.tag(t);
                            w.0.resize(w.0.len() + n - t.len(), 0);
                        } else if t.is_empty() {
                            w.uint(0, 8);
                        } else {
                            gsos.push((j, r));
                            w.uint(j as u64 + 1, vl);
                            w.uint(r as u64 + 1, 8 - vl);
                        }
                    }
                }
            }
        }
        Ok(())
    })?;
    section(&mut w, 10, "strls", &mut |w| {
        for (j, r) in &gsos {
            let t = ds.columns[*j].texts().and_then(|v| v[*r].as_deref()).unwrap_or("");
            w.tag("GSO");
            w.uint(*j as u64 + 1, 4);
            w.uint(*r as u64 + 1, 8);
            w.0.push(130);
            w.uint(t.len() as u64 + 1, 4);
            w.tag(t);
            w.0.push(0);
        }
        Ok(())
    })?;
    section(&mut w, 11, "value_labels", &mut |w| {
        for c in ds.columns.iter().filter(|c| labelled(c)) {
            let mut set: BTreeMap<i64, &str> = BTreeMap::new();
            for l in &c.var.value_labels {
                set.entry(to_stata(c.var.var_type, l.value.num().unwrap_or(0.0)) as i64).or_insert(&l.label);
            }
            for (l, t) in &c.var.reason_labels {
                set.insert(LONG_MISS + i64::from(*l as u8 - b'a' + 1), t);
            }
            let txt: usize = set.values().map(|t| t.len() + 1).sum();
            w.tag("<lbl>");
            w.uint((8 + 8 * set.len() + txt) as u64, 4);
            w.fixed(&c.var.name, 129);
            w.0.extend_from_slice(&[0; 3]);
            w.uint(set.len() as u64, 4);
            w.uint(txt as u64, 4);
            let mut at = 0;
            for t in set.values() {
                w.uint(at as u64, 4);
                at += t.len() + 1;
            }
            set.keys().for_each(|x| w.uint(*x as u64, 4));
            for t in set.values() {
                w.tag(t);
                w.0.push(0);
            }
            w.tag("</lbl>");
        }
        Ok(())
    })?;
    map[12] = w.0.len() as u64;
    w.tag("</stata_dta>");
    map[13] = w.0.len() as u64;
    for (i, m) in map.iter().enumerate() {
        w.0[map_at + i * 8..map_at + i * 8 + 8].copy_from_slice(&m.to_le_bytes());
    }
    Ok(w.0)
}

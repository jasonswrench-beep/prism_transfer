//! SPSS system files, .sav and .zsav. Reads both; writes .sav (compressed, UTF-8). From Prism Codebook's reader and
//! writer, with times, dates with declared codes, print formats and what is left out added.

use std::collections::{BTreeMap, HashMap};
use transfer_model::dates::{DAY, SPSS_DAYS};
use transfer_model::names::NameRule;
use transfer_model::prep::{Prep, Unit};
use transfer_model::text::{cut_bytes, Decoder};
use transfer_model::*;

const SYSMIS: f64 = -f64::MAX;
const EARLY: &str = "This SPSS file ends early or is damaged. Ask for a new copy, or open it in the program that made it and save it again.";

fn damaged() -> Error {
    Error::damaged(EARLY)
}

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
    fn eight(&mut self) -> Result<[u8; 8]> {
        Ok(self.take(8)?.try_into().expect("eight bytes"))
    }
    fn i32(&mut self) -> Result<i32> {
        let s: [u8; 4] = self.take(4)?.try_into().expect("four bytes");
        Ok(if self.be { i32::from_be_bytes(s) } else { i32::from_le_bytes(s) })
    }
    fn i64(&mut self) -> Result<i64> {
        let s = self.eight()?;
        Ok(if self.be { i64::from_be_bytes(s) } else { i64::from_le_bytes(s) })
    }
    fn f64(&mut self) -> Result<f64> {
        let s = self.eight()?;
        Ok(self.num(s))
    }
    fn num(&self, s: [u8; 8]) -> f64 {
        if self.be { f64::from_be_bytes(s) } else { f64::from_le_bytes(s) }
    }
    fn count(&mut self) -> Result<usize> {
        usize::try_from(self.i32()?).ok().filter(|n| *n <= self.b.len()).ok_or_else(damaged)
    }
}

struct VarRec {
    width: usize,
    short: String,
    label: Option<Vec<u8>>,
    n_missing: i32,
    missing: Vec<[u8; 8]>,
    print: i32,
    slot: usize,
}

fn time_type(f: i32) -> VarType {
    match (f >> 16) & 0xff {
        20 | 23 | 24 | 28 | 29 | 30 | 38 | 39 => VarType::Date,
        22 | 41 => VarType::DateTime,
        21 | 25 | 40 => VarType::Time,
        _ => VarType::Number,
    }
}

/// A stored number in the model's unit.
fn from_spss(t: VarType, x: f64) -> f64 {
    match t {
        VarType::Date => x / DAY - SPSS_DAYS,
        VarType::DateTime => x - SPSS_DAYS * DAY,
        _ => x,
    }
}

fn to_spss(t: VarType, x: f64) -> f64 {
    match t {
        VarType::Date => (x + SPSS_DAYS) * DAY,
        VarType::DateTime => x + SPSS_DAYS * DAY,
        _ => x,
    }
}

fn codepage(cp: i32) -> &'static encoding_rs::Encoding {
    if cp == 65001 {
        return encoding_rs::UTF_8;
    }
    for l in [format!("windows-{cp}"), format!("cp{cp}")] {
        if let Some(e) = encoding_rs::Encoding::for_label(l.as_bytes()) {
            return e;
        }
    }
    match cp {
        932 => encoding_rs::SHIFT_JIS,
        936 => encoding_rs::GBK,
        949 => encoding_rs::EUC_KR,
        950 => encoding_rs::BIG5,
        28591..=28606 => encoding_rs::Encoding::for_label(format!("iso-8859-{}", cp - 28590).as_bytes()).unwrap_or(encoding_rs::WINDOWS_1252),
        _ => encoding_rs::WINDOWS_1252,
    }
}

pub fn read(b: &[u8], opts: &ReadOptions) -> Result<Dataset> {
    if b.len() < 176 || !(b.starts_with(b"$FL2") || b.starts_with(b"$FL3")) {
        return Err(Error::damaged("This is not an SPSS data file, or it is damaged."));
    }
    let le = i32::from_le_bytes(b[64..68].try_into().expect("four bytes"));
    let mut r = Rd { b, pos: 68, be: !(le == 2 || le == 3) };
    r.i32()?;
    let compression = r.i32()?;
    let weight = r.i32()?;
    let ncases = r.i32()?;
    let bias = r.f64()?;
    r.take(17)?;
    let file_label = r.take(64)?;
    r.take(3)?;

    let mut vars: Vec<VarRec> = Vec::new();
    let mut slots = 0usize;
    type LabelSet<'a> = (Vec<([u8; 8], &'a [u8])>, Vec<usize>);
    let mut vlabels: Vec<LabelSet> = Vec::new();
    let (mut enc_name, mut charcode) = (None, None);
    let (mut sysmis, mut highest, mut lowest) = (SYSMIS, f64::MAX, -f64::MAX);
    let mut display: (Vec<i32>, usize) = (Vec::new(), 0);
    let (mut long_names, mut very_long, mut long_labels, mut long_missing, mut attributes): (Option<&[u8]>, Option<&[u8]>, Option<&[u8]>, Option<&[u8]>, Option<&[u8]>) = Default::default();
    let (mut documents, mut sets) = (0usize, 0usize);
    loop {
        opts.ctl.check()?;
        match r.i32()? {
            2 => {
                let width = r.i32()?;
                let has_label = r.i32()?;
                let n_missing = r.i32()?;
                let print = r.i32()?;
                r.i32()?;
                let short = String::from_utf8_lossy(r.take(8)?).trim_end().to_string();
                let label = if has_label == 1 {
                    let n = r.count()?;
                    let l = r.take(n)?.to_vec();
                    r.take((4 - n % 4) % 4)?;
                    Some(l)
                } else {
                    None
                };
                if n_missing.unsigned_abs() > 3 || !(-1..=255).contains(&width) {
                    return Err(damaged());
                }
                let missing = (0..n_missing.unsigned_abs()).map(|_| r.eight()).collect::<Result<_>>()?;
                if width >= 0 {
                    vars.push(VarRec { width: width as usize, short, label, n_missing, missing, print, slot: slots });
                }
                slots += 1;
            }
            3 => {
                let n = r.count()?;
                let mut labels = Vec::new();
                for _ in 0..n {
                    let v = r.eight()?;
                    let len = r.take(1)?[0] as usize;
                    labels.push((v, r.take(len)?));
                    r.take((8 - (len + 1) % 8) % 8)?;
                }
                if r.i32()? != 4 {
                    return Err(damaged());
                }
                let m = r.count()?;
                vlabels.push((labels, (0..m).map(|_| r.i32().map(|x| x as usize)).collect::<Result<_>>()?));
            }
            6 => {
                documents = r.count()?;
                r.take(documents.saturating_mul(80))?;
            }
            7 => {
                let sub = r.i32()?;
                let (size, cnt) = (r.count()?, r.count()?);
                let data = r.take(size.checked_mul(cnt).ok_or_else(damaged)?)?;
                let mut d = Rd { b: data, pos: 0, be: r.be };
                match sub {
                    3 if data.len() >= 32 => {
                        d.pos = 28;
                        charcode = Some(d.i32()?);
                    }
                    4 if data.len() >= 24 => (sysmis, highest, lowest) = (d.f64()?, d.f64()?, d.f64()?),
                    7 | 19 => sets += data.iter().filter(|c| **c == b'\n').count(),
                    11 if size == 4 => display = ((0..cnt).map(|_| d.i32()).collect::<Result<_>>()?, cnt),
                    13 => long_names = Some(data),
                    14 => very_long = Some(data),
                    18 => attributes = Some(data),
                    20 => enc_name = Some(String::from_utf8_lossy(data).trim().to_string()),
                    21 => long_labels = Some(data),
                    22 => long_missing = Some(data),
                    _ => {}
                }
            }
            999 => {
                r.i32()?;
                break;
            }
            _ => return Err(damaged()),
        }
    }
    let enc = match (&opts.encoding, &enc_name, charcode) {
        (Some(n), _, _) => encoding_rs::Encoding::for_label(n.as_bytes()).ok_or_else(|| Error::settings(format!("\"{n}\" is not an encoding this program knows. Try UTF-8 or windows-1252.")))?,
        (_, Some(n), _) => encoding_rs::Encoding::for_label(n.as_bytes()).or_else(|| n.strip_prefix("CP").and_then(|c| c.parse().ok()).map(codepage)).unwrap_or(encoding_rs::WINDOWS_1252),
        (_, _, Some(cp)) => codepage(cp),
        _ => encoding_rs::WINDOWS_1252,
    };
    let enc = Decoder::new(enc);
    let by_short: HashMap<String, usize> = vars.iter().enumerate().rev().map(|(i, v)| (v.short.to_ascii_uppercase(), i)).collect();
    let pairs = |data: &[u8]| -> Vec<(usize, String)> {
        let s = enc.get(data);
        s.split(['\t', '\0']).filter_map(|p| p.split_once('=')).filter_map(|(a, b)| by_short.get(&a.trim().to_ascii_uppercase()).map(|i| (*i, b.trim().to_string()))).collect()
    };
    let mut names: Vec<String> = vars.iter().map(|v| v.short.clone()).collect();
    for (i, long) in long_names.map(pairs).unwrap_or_default() {
        names[i] = long;
    }
    let widths: HashMap<usize, usize> = very_long.map(pairs).unwrap_or_default().into_iter().filter_map(|(i, w)| w.parse().ok().map(|w| (i, w))).collect();

    // Logical variables: (record, width, segments).
    let mut logical: Vec<(usize, usize, usize)> = Vec::new();
    let mut i = 0;
    while i < vars.len() {
        let (w, n) = match widths.get(&i) {
            Some(&w) if w > 255 && vars[i].width > 0 && i + w.div_ceil(252) <= vars.len() => (w, w.div_ceil(252)),
            _ => (vars[i].width, 1),
        };
        logical.push((i, w, n));
        i += n;
    }
    if slots == 0 {
        return Err(Error::damaged("This SPSS file has no variables."));
    }
    // Each text variable must have the eight-byte places its width needs.
    let ends = vars.iter().skip(1).map(|v| v.slot).chain([slots]);
    if vars.iter().zip(ends).any(|(v, end)| v.slot + v.width.div_ceil(8).max(1) > end) {
        return Err(damaged());
    }
    let raw: std::borrow::Cow<[u8]> = match compression {
        0 => (&b[r.pos..]).into(),
        1 => expand(&b[r.pos..], slots, bias, r.be, opts)?.into(),
        2 => expand(&inflate(&r)?, slots, bias, r.be, opts)?.into(),
        _ => return Err(Error::unsupported("This SPSS file is packed in a way this program does not know. Save it again as an ordinary .sav file.")),
    };
    let case = slots * 8;
    let there = raw.len() / case;
    let n = if ncases >= 0 { there.min(ncases as usize) } else { there };
    check_cells(n, logical.len())?;
    let mut ds = Dataset { label: enc.padded(file_label), n_rows: n, ..Default::default() };
    if ncases > there as i32 {
        ds.notes.push(Finding::lost_all(Topic::Structure, format!("Cases missing from the file: it says it holds {}, and only {} are there. It may have been cut short", finding::group(ncases as u64), finding::group(there as u64)), ncases as usize - there));
    }
    let word = |c: usize, s: usize| -> [u8; 8] { raw[c * case + s * 8..c * case + s * 8 + 8].try_into().expect("eight bytes") };
    let per = if display.1 == vars.len() * 3 { 3 } else { 2 };
    let mut by_slot: HashMap<usize, usize> = HashMap::new();
    for (k, &(rec, width, nseg)) in logical.iter().enumerate() {
        opts.ctl.step(k * 1024, logical.len() * 1024)?;
        let v = &vars[rec];
        by_slot.insert(v.slot + 1, k);
        let numeric = v.width == 0;
        let mut var = Variable::new(&names[rec], if numeric { time_type(v.print) } else { VarType::Text });
        var.label = v.label.as_ref().map(|l| enc.padded(l)).unwrap_or_default();
        var.level = match display.0.get(rec * per) {
            Some(1) => Some(Level::Nominal),
            Some(2) => Some(Level::Ordinal),
            Some(3) => Some(Level::Scale),
            _ => None,
        };
        let data = if numeric {
            let f = v.print;
            var.extras.spss_format = Some(((f >> 16) as u8, (f >> 8) as u8, f as u8));
            var.extras.decimals = (var.var_type == VarType::Number).then_some(f as u8);
            let mut xs: Vec<f64> = (0..n).map(|c| r.num(word(c, v.slot))).map(|x| if x == sysmis || x.is_nan() { f64::NAN } else { x }).collect();
            // A date with a time of day is a date and time, whatever its format shows.
            if var.var_type == VarType::Date && xs.iter().any(|x| x.rem_euclid(DAY) > 0.0) {
                var.var_type = VarType::DateTime;
            }
            xs.iter_mut().for_each(|x| *x = from_spss(var.var_type, *x));
            let ms: Vec<f64> = v.missing.iter().map(|m| r.num(*m)).collect();
            let fix = |x: f64| {
                if x == lowest || x == -f64::MAX || x == (-f64::MAX).next_up() {
                    f64::NEG_INFINITY
                } else if x == highest || x == f64::MAX {
                    f64::INFINITY
                } else {
                    from_spss(var.var_type, x)
                }
            };
            if v.n_missing < 0 && ms.len() >= 2 {
                var.missing.range = Some((fix(ms[0]), fix(ms[1])));
                var.missing.codes = ms[2..].iter().map(|x| Scalar::Num(from_spss(var.var_type, *x))).collect();
            } else {
                var.missing.codes = ms.iter().map(|x| Scalar::Num(from_spss(var.var_type, *x))).collect();
            }
            ColumnData::Num(xs)
        } else {
            var.missing.codes = v.missing.iter().map(|m| Scalar::Text(enc.padded(m))).collect();
            let mut bytes: Vec<u8> = Vec::with_capacity(width);
            ColumnData::Text(
                (0..n)
                    .map(|c| {
                        bytes.clear();
                        for si in 0..nseg {
                            let sv = &vars[rec + si];
                            let want = if nseg == 1 { sv.width } else if si + 1 < nseg { 252 } else { width - 252 * (nseg - 1) };
                            let at = c * case + sv.slot * 8;
                            bytes.extend_from_slice(&raw[at..at + want.min(sv.width)]);
                        }
                        Some(enc.padded(&bytes)).filter(|t| !t.is_empty())
                    })
                    .collect(),
            )
        };
        ds.columns.push(Column::new(var, data));
    }
    let add = |ds: &mut Dataset, k: usize, value: Scalar, label: String| {
        let l = &mut ds.columns[k].var.value_labels;
        l.push(ValueLabel { value, label });
    };
    for (labels, idx) in &vlabels {
        for k in idx.iter().filter_map(|d| by_slot.get(d)) {
            let t = ds.columns[*k].var.var_type;
            for (v, l) in labels {
                let value = if t == VarType::Text { Scalar::Text(enc.padded(v)) } else { Scalar::Num(from_spss(t, r.num(*v))) };
                add(&mut ds, *k, value, enc.padded(l));
            }
        }
    }
    let index: HashMap<String, usize> = ds.columns.iter().enumerate().map(|(i, c)| (c.var.name.to_lowercase(), i)).collect();
    if let Some(data) = long_labels {
        let mut d = Rd { b: data, pos: 0, be: r.be };
        while d.pos < data.len() {
            let len = d.count()?;
            let k = index.get(&enc.padded(d.take(len)?).to_lowercase()).copied();
            d.i32()?;
            for _ in 0..d.count()? {
                let len = d.count()?;
                let v = enc.padded(d.take(len)?);
                let len = d.count()?;
                let l = enc.padded(d.take(len)?);
                if let Some(k) = k.filter(|k| ds.columns[*k].is_text()) {
                    add(&mut ds, k, Scalar::Text(v), l);
                }
            }
        }
    }
    if let Some(data) = long_missing {
        let mut d = Rd { b: data, pos: 0, be: r.be };
        while d.pos < data.len() {
            let len = d.count()?;
            let k = index.get(&enc.padded(d.take(len)?).to_lowercase()).copied();
            let m = d.take(1)?[0];
            let len = d.count()?;
            let codes = (0..m).map(|_| d.take(len).map(|t| Scalar::Text(enc.padded(t)))).collect::<Result<_>>()?;
            if let Some(k) = k.filter(|k| ds.columns[*k].is_text()) {
                ds.columns[k].var.missing.codes = codes;
            }
        }
    }
    // What the model has no place for.
    if weight > 0 {
        ds.notes.push(Finding::lost_all(Topic::Other, "The setting that weights cases by a variable. The variable itself is kept", 1));
    }
    if documents > 0 {
        ds.notes.push(Finding::lost_all(Topic::Other, "Document lines stored in the SPSS file", documents));
    }
    if sets > 0 {
        ds.notes.push(Finding::lost_all(Topic::Other, "Multiple response sets. Their variables are kept", sets));
    }
    let custom = attributes.map_or(0, |a| enc.get(a).split('/').filter(|p| p.split_once(':').is_some_and(|(_, a)| a.split("\n)").any(|a| !a.trim().is_empty() && !a.trim_start().starts_with("$@Role(")))).count());
    if custom > 0 {
        ds.notes.push(Finding::lost_all(Topic::Other, "Variables with custom attributes. The attributes are not carried", custom));
    }
    ds.notes.extend(enc.finding());
    Ok(ds)
}

/// Undoes the bytecode compression.
fn expand(b: &[u8], slots: usize, bias: f64, be: bool, opts: &ReadOptions) -> Result<Vec<u8>> {
    let mut out: Vec<u8> = Vec::with_capacity(b.len().saturating_mul(2).min(1 << 30));
    let to = |x: f64| if be { x.to_be_bytes() } else { x.to_le_bytes() };
    let mut pos = 0;
    'all: while pos + 8 <= b.len() {
        if pos % (1 << 20) < 8 {
            opts.ctl.check()?;
            if out.len() as u64 > limits::UNPACKED {
                return Err(Error::too_large("This SPSS file unpacks to more than 4 GB, more than this release can work with."));
            }
        }
        let codes = &b[pos..pos + 8];
        pos += 8;
        for c in codes {
            match c {
                0 => {}
                252 => break 'all,
                253 => {
                    let Some(w) = b.get(pos..pos + 8) else { break 'all };
                    out.extend_from_slice(w);
                    pos += 8;
                }
                254 => out.extend_from_slice(b"        "),
                255 => out.extend_from_slice(&to(SYSMIS)),
                n => out.extend_from_slice(&to(f64::from(*n) - bias)),
            }
        }
    }
    out.truncate(out.len() / (slots * 8) * (slots * 8));
    Ok(out)
}

fn inflate(r: &Rd<'_>) -> Result<Vec<u8>> {
    use std::io::Read;
    let mut h = Rd { b: r.b, pos: r.pos, be: r.be };
    h.i64()?;
    let trailer = usize::try_from(h.i64()?).map_err(|_| damaged())?;
    let mut t = Rd { b: r.b, pos: trailer, be: r.be };
    t.take(20)?;
    let mut out = Vec::new();
    for _ in 0..t.count()? {
        t.i64()?;
        let at = usize::try_from(t.i64()?).map_err(|_| damaged())?;
        t.i32()?;
        let size = t.count()?;
        let block = r.b.get(at..at.saturating_add(size)).ok_or_else(damaged)?;
        flate2::read::ZlibDecoder::new(block).take(limits::UNPACKED - out.len() as u64 + 1).read_to_end(&mut out).map_err(|_| damaged())?;
        if out.len() as u64 > limits::UNPACKED {
            return Err(Error::too_large("This SPSS file unpacks to more than 4 GB, more than this release can work with."));
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------- writing

const RESERVED: &[&str] = &["ALL", "AND", "BY", "EQ", "GE", "GT", "LE", "LT", "NE", "NOT", "OR", "TO", "WITH"];

fn is_reserved(s: &str) -> bool {
    RESERVED.iter().any(|r| r.eq_ignore_ascii_case(s))
}

const NAMES: NameRule =
    NameRule { max_chars: 64, max_bytes: 64, first: |c| c.is_alphabetic(), rest: |c| c.is_alphanumeric() || matches!(c, '_' | '.' | '@' | '#' | '$'), reserved: is_reserved, ignore_case: true };

pub fn prepare(ds: &Dataset, o: &WriteOptions) -> Prep {
    let mut p = Prep::new(ds, "SPSS", o.choices);
    p.list_extras(false);
    p.names(&NAMES);
    p.numbers(f64::MAX.next_down());
    p.blank_text(true);
    p.long_text(32_767, Unit::Bytes);
    p.letters_to_codes(true);
    p.file_label(64, Unit::Bytes);
    p.trim_labels();
    p.labels(256, 120, Unit::Bytes);
    for c in &mut p.ds.columns {
        let v = &mut c.var;
        if c.data.is_empty() && v.var_type == VarType::Text {
            v.missing.codes.retain(|m| m.text().is_some_and(|t| t.len() <= 8));
        }
        // SPSS declares three codes, or a range and one code; a text code has at most 8 bytes and no range.
        let before = v.missing.codes.len();
        if v.var_type == VarType::Text {
            v.missing.codes.retain(|m| m.text().is_some_and(|t| t.len() <= 8 && !t.is_empty()));
        }
        v.missing.codes.truncate(if v.missing.range.is_some() { 1 } else { 3 });
        let cut = before - v.missing.codes.len();
        if cut > 0 {
            p.findings.push(Finding::lost(Topic::Missing, &v.name, "Missing codes that SPSS cannot declare (it holds three codes, or a range and one code, and text codes of 8 bytes). The values stay in the data as ordinary values", cut));
        }
    }
    p
}

struct W(Vec<u8>);

impl W {
    fn i32(&mut self, v: i32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn f64(&mut self, v: f64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn raw(&mut self, v: &[u8]) {
        self.0.extend_from_slice(v);
    }
    fn pad(&mut self, v: &[u8], n: usize) {
        let m = v.len().min(n);
        self.0.extend_from_slice(&v[..m]);
        self.0.resize(self.0.len() + n - m, b' ');
    }
    fn lp(&mut self, v: &[u8]) {
        self.i32(v.len() as i32);
        self.raw(v);
    }
    fn ext(&mut self, sub: i32, size: i32, data: &[u8]) {
        self.i32(7);
        self.i32(sub);
        self.i32(size);
        self.i32(data.len() as i32 / size);
        self.raw(data);
    }
}

fn decimals_needed(xs: &[f64]) -> u8 {
    let mut d = 0;
    for x in xs.iter().filter(|x| x.fract() != 0.0 && x.is_finite()) {
        if let Some((_, f)) = fmt_num(*x).split_once('.') {
            d = d.max(f.len());
            if d >= 16 {
                break;
            }
        }
    }
    d.min(16) as u8
}

pub fn write(ds: &Dataset, o: &WriteOptions) -> Result<Vec<u8>> {
    // Widths: 0 is a number.
    let widths: Vec<usize> = ds
        .columns
        .iter()
        .map(|c| match &c.data {
            ColumnData::Num(_) => 0,
            ColumnData::Text(v) => {
                let codes = c.var.missing.codes.iter().chain(c.var.value_labels.iter().map(|l| &l.value)).filter_map(Scalar::text).map(str::len);
                v.iter().flatten().map(String::len).chain(codes).max().unwrap_or(1).clamp(1, 32_767)
            }
        })
        .collect();
    let mut taken: std::collections::HashSet<String> = Default::default();
    // Where to go on counting for each start, so thousands of alike names stay quick.
    let mut next: HashMap<String, u32> = HashMap::new();
    let mut short = |name: &str| -> String {
        let mut base: String = name.to_ascii_uppercase().chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '@' | '#' | '$')).take(8).collect();
        if !base.starts_with(|c: char| c.is_ascii_alphabetic()) {
            base = format!("V{base}").chars().take(8).collect();
        }
        let mut s = base.clone();
        let i = next.entry(base.clone()).or_insert(1);
        while is_reserved(&s) || !taken.insert(s.clone()) {
            let sfx = i.to_string();
            s = format!("{}{sfx}", &base[..base.len().min(8 - sfx.len())]);
            *i += 1;
        }
        s
    };
    let shorts: Vec<String> = ds.columns.iter().map(|c| short(&c.var.name)).collect();
    struct Seg {
        var: usize,
        no: usize,
        short: String,
        width: usize,
        slot: usize,
    }
    let mut segs: Vec<Seg> = Vec::new();
    let mut slot = 0;
    for (k, &w) in widths.iter().enumerate() {
        let n = if w > 255 { w.div_ceil(252) } else { 1 };
        for s in 0..n {
            let sw = if n == 1 { w } else if s + 1 < n { 255 } else { w - 252 * (n - 1) };
            let sh = if s == 0 { shorts[k].clone() } else { short(&format!("{}{s}", &shorts[k][..shorts[k].len().min(5)])) };
            segs.push(Seg { var: k, no: s, short: sh, width: sw, slot });
            slot += sw.div_ceil(8).max(1);
        }
    }
    let mut w = W(Vec::new());
    w.raw(b"$FL2");
    w.pad(b"@(#) SPSS DATA FILE Prism Transfer", 60);
    w.i32(2);
    w.i32(slot as i32);
    w.i32(1);
    w.i32(0);
    w.i32(ds.n_rows as i32);
    w.f64(100.0);
    let when = dates::show(VarType::DateTime, o.stamp.floor());
    let (y, m, d) = dates::civil_from_days((o.stamp / DAY).floor() as i64);
    w.pad(format!("{d:02} {} {:02}", crate::MONTHS[(m - 1) as usize], y % 100).as_bytes(), 9);
    w.pad(when.get(11..19).unwrap_or("00:00:00").as_bytes(), 8);
    w.pad(ds.label.as_bytes(), 64);
    w.raw(&[0; 3]);
    for s in &segs {
        let c = &ds.columns[s.var];
        let v = &c.var;
        let numeric = widths[s.var] == 0;
        let label = (s.no == 0 && !v.label.is_empty()).then_some(v.label.as_bytes());
        let mut miss: Vec<[u8; 8]> = Vec::new();
        let mut nmiss = 0;
        if s.no == 0 && numeric {
            let num = |x: f64| to_spss(v.var_type, x);
            if let Some((lo, hi)) = v.missing.range {
                miss.push(if lo == f64::NEG_INFINITY { (-f64::MAX).next_up() } else { num(lo) }.to_le_bytes());
                miss.push(if hi == f64::INFINITY { f64::MAX } else { num(hi) }.to_le_bytes());
            }
            miss.extend(v.missing.codes.iter().filter_map(Scalar::num).map(|x| num(x).to_le_bytes()));
            nmiss = if v.missing.range.is_some() { -(miss.len() as i32) } else { miss.len() as i32 };
        } else if s.no == 0 && widths[s.var] <= 8 {
            for t in v.missing.codes.iter().filter_map(Scalar::text) {
                let mut b = [b' '; 8];
                b[..t.len()].copy_from_slice(t.as_bytes());
                miss.push(b);
            }
            nmiss = miss.len() as i32;
        }
        let same = v.extras.spss_format.filter(|f| numeric && (time_type(i32::from(f.0) << 16) == v.var_type) && f.1 > 0 && f.0 > 1);
        let fmt = match (same, v.var_type, &c.data) {
            (Some((t, wd, d)), _, _) => (i32::from(t) << 16) | (i32::from(wd) << 8) | i32::from(d),
            (_, VarType::Date, _) => (20 << 16) | (11 << 8),
            (_, VarType::DateTime, _) => (22 << 16) | (20 << 8),
            (_, VarType::Time, _) => (21 << 16) | (11 << 8) | 2,
            (_, _, ColumnData::Num(x)) => {
                let d = i32::from(v.extras.decimals.filter(|d| *d <= 16).unwrap_or_else(|| decimals_needed(x)));
                (5 << 16) | ((d + 10).clamp(8, 40) << 8) | d
            }
            _ => (1 << 16) | ((s.width as i32) << 8),
        };
        for x in [2, s.width as i32, i32::from(label.is_some()), nmiss, fmt, fmt] {
            w.i32(x);
        }
        w.pad(s.short.as_bytes(), 8);
        if let Some(l) = label {
            w.i32(l.len() as i32);
            w.pad(l, l.len().div_ceil(4) * 4);
        }
        miss.iter().for_each(|m| w.raw(m));
        for _ in 1..s.width.div_ceil(8) {
            for x in [2, -1, 0, 0, 0, 0] {
                w.i32(x);
            }
            w.raw(b"        ");
        }
    }
    let first_slot: BTreeMap<usize, usize> = segs.iter().filter(|s| s.no == 0).map(|s| (s.var, s.slot)).collect();
    let (mut long_labels, mut long_missing) = (W(Vec::new()), W(Vec::new()));
    for (k, c) in ds.columns.iter().enumerate() {
        let v = &c.var;
        if widths[k] > 8 {
            if !v.value_labels.is_empty() {
                long_labels.lp(v.name.as_bytes());
                long_labels.i32(widths[k] as i32);
                long_labels.i32(v.value_labels.len() as i32);
                for l in &v.value_labels {
                    let t = l.value.display();
                    // SPSS writes the value padded to the variable's width.
                    long_labels.i32(widths[k] as i32);
                    long_labels.pad(t.as_bytes(), widths[k]);
                    long_labels.lp(l.label.as_bytes());
                }
            }
            if !v.missing.codes.is_empty() {
                long_missing.lp(v.name.as_bytes());
                long_missing.0.push(v.missing.codes.len() as u8);
                long_missing.i32(8);
                v.missing.codes.iter().for_each(|m| long_missing.pad(m.display().as_bytes(), 8));
            }
            continue;
        }
        if v.value_labels.is_empty() {
            continue;
        }
        w.i32(3);
        w.i32(v.value_labels.len() as i32);
        for l in &v.value_labels {
            match &l.value {
                Scalar::Num(x) => w.f64(to_spss(v.var_type, *x)),
                Scalar::Text(t) => w.pad(t.as_bytes(), 8),
            }
            let lab = cut_bytes(&l.label, 255).as_bytes();
            w.0.push(lab.len() as u8);
            w.pad(lab, (lab.len() + 1).div_ceil(8) * 8 - 1);
        }
        w.i32(4);
        w.i32(1);
        w.i32(first_slot[&k] as i32 + 1);
    }
    let ints = |v: &[i32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
    w.ext(3, 4, &ints(&[23, 0, 0, -1, 1, 1, 2, 65001]));
    w.ext(4, 8, &[SYSMIS, f64::MAX, (-f64::MAX).next_up()].iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>());
    let display: Vec<i32> = segs
        .iter()
        .flat_map(|s| {
            let level = ds.columns[s.var].var.level.map_or(0, |l| l as i32 + 1);
            if s.width == 0 { [level, 8, 1] } else { [level, s.width.clamp(1, 40) as i32, 0] }
        })
        .collect();
    w.ext(11, 4, &ints(&display));
    w.ext(13, 1, ds.columns.iter().zip(&shorts).map(|(c, s)| format!("{s}={}", c.var.name)).collect::<Vec<_>>().join("\t").as_bytes());
    let vl: String = widths.iter().zip(&shorts).filter(|(w, _)| **w > 255).map(|(w, s)| format!("{s}={w:05}\0\t")).collect();
    if !vl.is_empty() {
        w.ext(14, 1, vl.as_bytes());
    }
    w.ext(20, 1, b"UTF-8");
    if !long_labels.0.is_empty() {
        w.ext(21, 1, &long_labels.0);
    }
    if !long_missing.0.is_empty() {
        w.ext(22, 1, &long_missing.0);
    }
    w.i32(999);
    w.i32(0);

    // The data, bytecode compressed.
    let (mut codes, mut n_codes, mut pending) = ([0u8; 8], 0usize, Vec::<u8>::with_capacity(64));
    let written = ds.n_rows * slot;
    let mut emit = |w: &mut W, code: u8, raw: &[u8]| {
        codes[n_codes] = code;
        n_codes += 1;
        pending.extend_from_slice(raw);
        if n_codes == 8 {
            w.raw(&codes);
            w.raw(&pending);
            codes = [0; 8];
            n_codes = 0;
            pending.clear();
        }
    };
    let mut cell = Vec::new();
    for r in 0..ds.n_rows {
        o.ctl.step(r, ds.n_rows)?;
        for s in &segs {
            match &ds.columns[s.var].data {
                ColumnData::Num(v) => {
                    let x = to_spss(ds.columns[s.var].var.var_type, v[r]);
                    if x.is_nan() {
                        emit(&mut w, 255, &[]);
                    } else if x.fract() == 0.0 && (-99.0..=151.0).contains(&x) {
                        emit(&mut w, (x + 100.0) as u8, &[]);
                    } else {
                        emit(&mut w, 253, &x.to_le_bytes());
                    }
                }
                ColumnData::Text(v) => {
                    let t = v[r].as_deref().unwrap_or("").as_bytes();
                    let from = (252 * s.no).min(t.len());
                    let share = if widths[s.var] > 255 { 252 } else { s.width };
                    cell.clear();
                    cell.extend_from_slice(&t[from..t.len().min(from + share)]);
                    cell.resize(s.width.div_ceil(8) * 8, b' ');
                    for chunk in cell.chunks_exact(8) {
                        if chunk == b"        " { emit(&mut w, 254, &[]) } else { emit(&mut w, 253, chunk) }
                    }
                }
            }
        }
    }
    // Fill the last group of eight codes.
    for _ in 0..(8 - (written % 8)) % 8 {
        emit(&mut w, 0, &[]);
    }
    Ok(w.0)
}

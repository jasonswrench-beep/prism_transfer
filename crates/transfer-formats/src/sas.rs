//! SAS data. Reads .sas7bdat (with the MIT-licensed sas7bdat crate), with value labels from a .sas7bcat; reads and
//! writes transport files (.xpt), versions 5 and 8, from SAS's published record layouts.

use std::collections::HashMap;
use transfer_model::dates::{DAY, DAYS_1960};
use transfer_model::names::NameRule;
use transfer_model::prep::{Prep, Unit};
use transfer_model::text::Decoder;
use transfer_model::*;

/// What a SAS format says about the numbers: DATE9., DATETIME20., TIME8.
pub fn kind(format: &str) -> VarType {
    let f = format.trim().to_ascii_uppercase();
    let f = f.split('.').next().unwrap_or("").trim_end_matches(|c: char| c.is_ascii_digit());
    const DATE: &[&str] = &["DATE", "DAY", "WEEKDATE", "WEEKDATX", "WORDDATE", "WORDDATX", "E8601DA", "B8601DA", "IS8601DA", "MONYY", "NLDATE", "JULIAN", "DDMMYY", "MMDDYY", "YYMMDD", "YYMM", "YYMON", "MMYY", "YYQ", "DOWNAME", "MONNAME", "MONTH", "QTR", "YEAR"];
    const MOMENT: &[&str] = &["DATETIME", "E8601DT", "B8601DT", "IS8601DT", "E8601DZ", "B8601DZ", "DATEAMPM", "NLDATM", "DTDATE", "DTMONYY", "DTYEAR", "MDYAMPM"];
    const CLOCK: &[&str] = &["TIME", "HHMM", "HOUR", "TOD", "TIMEAMPM", "E8601TM", "B8601TM", "IS8601TM", "MMSS", "NLTIME"];
    let base = |s: &&str| f == *s || (f.strip_prefix(s).is_some_and(|r| r.len() == 1 && "BCDNPS".contains(r)) && matches!(*s, "DDMMYY" | "MMDDYY" | "YYMMDD" | "YYMM" | "MMYY" | "YYQ"));
    if DATE.iter().any(|s| base(s)) {
        VarType::Date
    } else if MOMENT.contains(&f) {
        VarType::DateTime
    } else if CLOCK.contains(&f) {
        VarType::Time
    } else {
        VarType::Number
    }
}

fn from_sas(t: VarType, x: f64) -> f64 {
    match t {
        VarType::Date => x - DAYS_1960,
        VarType::DateTime => x - DAYS_1960 * DAY,
        _ => x,
    }
}

fn to_sas(t: VarType, x: f64) -> f64 {
    match t {
        VarType::Date => x + DAYS_1960,
        VarType::DateTime => x + DAYS_1960 * DAY,
        _ => x,
    }
}

/// The number of decimals in a format such as 8.2.
fn decimals(f: &str) -> Option<u8> {
    let (w, d) = f.split_once('.')?;
    let base = w.trim_end_matches(|c: char| c.is_ascii_digit()).to_ascii_uppercase();
    if matches!(base.as_str(), "" | "F" | "COMMA" | "DOLLAR") { d.parse().ok() } else { None }
}

fn text_cell(s: String) -> Option<String> {
    Some(s).filter(|s| !s.is_empty())
}

// ---------------------------------------------------------------- .sas7bdat

/// A value-label set of a catalog, by format name.
type Sets = HashMap<String, sas7bdat::LabelSet>;

pub fn read_catalog(b: &[u8]) -> Result<Sets> {
    let c = sas7bdat::catalog::parse_catalog(&mut std::io::Cursor::new(b)).map_err(|_| Error::damaged("The SAS catalog (.sas7bcat) cannot be read. It may be damaged, or not a catalog of formats."))?;
    Ok(c.label_sets.into_iter().map(|s| (sas7bdat::catalog::normalize_format_name(&s.name), s)).collect())
}

pub fn read(b: &[u8], catalog: Option<&[u8]>, o: &ReadOptions) -> Result<Dataset> {
    use std::ops::ControlFlow;
    let damaged = |_| Error::damaged("This SAS file cannot be read. It may be damaged, or have a password. Ask for a new copy, or for a SAS transport file (.xpt).");
    let mut opts = sas7bdat::OpenOptions::builder();
    if let Some(e) = &o.encoding {
        opts = opts.encoding(e).map_err(|_| Error::settings(format!("\"{e}\" is not an encoding this program knows. Try UTF-8 or windows-1252.")))?;
    }
    let file = sas7bdat::Dataset::from_reader_with_options(b, opts.build()).map_err(damaged)?;
    let meta = file.metadata();
    let sets = catalog.map(read_catalog).transpose()?.unwrap_or_default();
    let enc = o.encoding.as_deref().or(meta.encoding.as_deref()).and_then(|e| encoding_rs::Encoding::for_label(e.as_bytes()));
    // A file marked ASCII, or with a mark nobody knows, is read as UTF-8 when it is, and as windows-1252 when not.
    let enc = Decoder::new(enc.unwrap_or(encoding_rs::WINDOWS_1252));
    let little = matches!(meta.endianness, sas7bdat::Endianness::Little);
    let rows = usize::try_from(meta.row_count).unwrap_or(usize::MAX);
    let cols = file.columns();
    check_cells(rows, cols.len())?;
    let cap = rows.min(b.len());
    let mut ds = Dataset { label: meta.file_label.clone().unwrap_or_default().trim().to_string(), ..Default::default() };
    let mut absent: Vec<String> = Vec::new();
    for m in cols {
        let text = matches!(m.logical_type, sas7bdat::LogicalType::String | sas7bdat::LogicalType::Bytes);
        let fmt = m.format.clone().unwrap_or_default();
        let spec = m.format_spec().unwrap_or_default();
        let mut v = Variable::new(m.name.trim(), if text { VarType::Text } else { kind(&fmt) });
        v.label = m.label.clone().unwrap_or_default().trim().to_string();
        v.extras.decimals = decimals(&spec);
        v.extras.sas_format = Some(spec).filter(|s| !s.is_empty());
        let key = sas7bdat::catalog::normalize_format_name(&fmt);
        let bare = key.trim_end_matches(|c: char| c == '.' || c.is_ascii_digit()).to_string();
        if let Some(set) = sets.get(&key).or_else(|| sets.get(&bare)) {
            for l in &set.labels {
                let label = l.label.trim_end().to_string();
                let value = match &l.key {
                    sas7bdat::ValueKey::Numeric(x) => Scalar::Num(from_sas(v.var_type, *x)),
                    sas7bdat::ValueKey::Integer(x) => Scalar::Num(from_sas(v.var_type, f64::from(*x))),
                    sas7bdat::ValueKey::String(s) => Scalar::Text(s.trim_end().to_string()),
                    sas7bdat::ValueKey::Tagged(c) if *c != '.' => {
                        v.reason_labels.insert(c.to_ascii_lowercase(), label);
                        continue;
                    }
                    sas7bdat::ValueKey::Tagged(_) => continue,
                };
                if value.text().is_some() == text {
                    v.value_labels.push(ValueLabel { value, label });
                }
            }
        } else if !key.is_empty() && v.var_type == VarType::Number && !built_in(&bare) && !absent.contains(&bare) {
            absent.push(bare);
        }
        ds.columns.push(Column::new(v, if text { ColumnData::Text(Vec::with_capacity(cap)) } else { ColumnData::Num(Vec::with_capacity(cap)) }));
    }
    let places: Vec<(usize, usize)> = cols.iter().map(|m| (m.offset as usize, m.physical_width as usize)).collect();
    let mut n = 0usize;
    let mut stop = None;
    file.visit_raw_rows(|row| {
        if let Err(e) = o.ctl.step(n, rows) {
            stop = Some(e);
            return Ok(ControlFlow::Break(()));
        }
        for (c, (at, w)) in ds.columns.iter_mut().zip(&places) {
            let b = row.bytes.get(*at..at + w).unwrap_or(&[]);
            match &mut c.data {
                ColumnData::Text(v) => v.push(text_cell(enc.padded(b))),
                ColumnData::Num(v) => {
                    // Numbers may be stored with their last bytes cut off.
                    let mut raw = [0u8; 8];
                    let k = b.len().min(8);
                    if little {
                        raw[8 - k..].copy_from_slice(&b[..k]);
                        raw.reverse();
                    } else {
                        raw[..k].copy_from_slice(&b[..k]);
                    }
                    let bits = u64::from_be_bytes(raw);
                    let x = f64::from_bits(bits);
                    if x.is_nan() || x.is_infinite() || k < 3 {
                        if let Some(t) = sas7bdat::special_missing_tag(bits).filter(|t| *t != '.') {
                            c.reasons.insert(n as u32, t.to_ascii_lowercase());
                        }
                        v.push(f64::NAN);
                    } else {
                        v.push(from_sas(c.var.var_type, x));
                    }
                }
            }
        }
        n += 1;
        Ok(ControlFlow::Continue(()))
    })
    .map_err(damaged)?;
    if let Some(e) = stop {
        return Err(e);
    }
    ds.n_rows = n;
    if n < rows {
        ds.notes.push(Finding::lost_all(Topic::Structure, "Cases missing from the file: it is shorter than it says. It may have been cut short", rows - n));
    }
    for c in &mut ds.columns {
        if let (VarType::Date, ColumnData::Num(x)) = (c.var.var_type, &mut c.data) {
            ds.notes.extend(crate::whole_days(&c.var.name, x));
        }
    }
    if !absent.is_empty() {
        let what = if catalog.is_some() { "The catalog has no labels for" } else { "Value labels are kept in a separate catalog file (.sas7bcat), and none was used. Not found:" };
        ds.notes.push(Finding::lost_all(Topic::ValueLabels, format!("{what} the {} {}", if absent.len() == 1 { "format" } else { "formats" }, prep::series(&absent)), absent.len()));
    }
    ds.notes.extend(enc.finding());
    Ok(ds)
}

/// Formats that come with SAS, which never have labels in a catalog.
fn built_in(f: &str) -> bool {
    const BASE: &[&str] = &[
        "", "$", "BEST", "F", "COMMA", "COMMAX", "DOLLAR", "DOLLARX", "EURO", "EUROX", "PERCENT", "PERCENTN", "Z", "E", "D", "BESTD", "BESTX", "NEGPAREN", "NUMX", "NLNUM", "NLMNY", "PVALUE", "ROMAN", "WORDS", "WORDF", "HEX", "BINARY", "OCTAL", "FRACT", "SSN", "$CHAR", "$F",
    ];
    BASE.contains(&f)
}

// ---------------------------------------------------------------- .xpt

const REC: usize = 80;

fn cut_short() -> Error {
    Error::damaged("This SAS transport file ends early or is damaged. Ask for a new copy.")
}

/// An IBM double as SAS writes it, or the letter of a missing value (`.` for the plain one).
fn from_ibm(b: &[u8]) -> std::result::Result<f64, char> {
    let mut raw = [0u8; 8];
    raw[..b.len().min(8)].copy_from_slice(&b[..b.len().min(8)]);
    if raw[1..].iter().all(|c| *c == 0) && (raw[0] == b'.' || raw[0] == b'_' || raw[0].is_ascii_uppercase()) {
        return Err(raw[0] as char);
    }
    let bits = u64::from_be_bytes(raw);
    let frac = bits & 0x00ff_ffff_ffff_ffff;
    if frac == 0 {
        return Ok(0.0);
    }
    let exp = i32::from(raw[0] & 0x7f) - 64;
    let x = frac as f64 * 2f64.powi(4 * exp - 56);
    Ok(if raw[0] & 0x80 != 0 { -x } else { x })
}

fn to_ibm(x: f64) -> [u8; 8] {
    if x == 0.0 {
        return [0; 8];
    }
    let bits = x.abs().to_bits();
    let e = ((bits >> 52) as i32) - 1023;
    let m = (bits & 0x000f_ffff_ffff_ffff) | 0x0010_0000_0000_0000;
    // The value is m * 2^(e-52). IBM wants a fraction below 1 of 56 bits, times a power of 16.
    let exp16 = e.div_euclid(4) + 1;
    let shift = 4 - (4 * exp16 - e);
    let frac = m << shift;
    let mut out = frac.to_be_bytes();
    out[0] = (exp16 + 64) as u8 | if x < 0.0 { 0x80 } else { 0 };
    out
}

/// The largest and smallest numbers a transport file holds.
const IBM_MAX: f64 = 7.237e75;
const IBM_MIN: f64 = 5.398e-79;

struct Member<'a> {
    name: String,
    label: String,
    vars: Vec<XVar>,
    data: &'a [u8],
    rows: Option<usize>,
}

struct XVar {
    text: bool,
    len: usize,
    at: usize,
    name: String,
    label: String,
    format: String,
    decimals: u16,
}

fn header<'a>(r: &'a [u8], word: &str) -> Option<&'a [u8]> {
    let r = r.strip_prefix(b"HEADER RECORD*******")?;
    (r.get(..8)?.trim_ascii_end() == word.as_bytes() && r.get(8..28)? == b"HEADER RECORD!!!!!!!").then(|| &r[28..])
}

fn number_in(b: &[u8]) -> Option<usize> {
    std::str::from_utf8(b).ok()?.trim().parse().ok()
}

fn members<'a>(b: &'a [u8], enc: &Decoder) -> Result<Vec<Member<'a>>> {
    let rec = |i: usize| b.get(i * REC..(i + 1) * REC);
    let v8 = match rec(0) {
        Some(r) if header(r, "LIBRARY").is_some() => false,
        Some(r) if header(r, "LIBV8").is_some() => true,
        _ => return Err(Error::damaged("This is not a SAS transport file, or it is damaged. A file made by PROC CPORT also ends in .xpt or .cpt; ask for one made with the XPORT engine.")),
    };
    let word = |a: &'static str, c: &'static str| if v8 { c } else { a };
    let be = |s: &[u8]| s.iter().fold(0usize, |v, b| (v << 8) | usize::from(*b));
    let mut out = Vec::new();
    let mut i = 3;
    while let Some(h) = rec(i).and_then(|r| header(r, word("MEMBER", "MEMBV8"))) {
        // The length of a variable's description: 140, or 136 on one old system.
        let size = number_in(&h[26..30]).filter(|n| *n == 136 || *n == 140).ok_or_else(cut_short)?;
        rec(i + 1).and_then(|r| header(r, word("DSCRPTR", "DSCPTV8"))).ok_or_else(cut_short)?;
        let (d1, d2) = (rec(i + 2).ok_or_else(cut_short)?, rec(i + 3).ok_or_else(cut_short)?);
        let name = enc.padded(&d1[8..if v8 { 40 } else { 16 }]);
        let label = enc.padded(&d2[32..72]);
        let h = rec(i + 4).and_then(|r| header(r, word("NAMESTR", "NAMSTV8"))).ok_or_else(cut_short)?;
        // Four digits, and six in version 8, which holds more variables.
        let n = number_in(&h[if v8 { 4 } else { 6 }..10]).or_else(|| number_in(&h[6..10])).ok_or_else(cut_short)?;
        let start = (i + 5) * REC;
        let block = b.get(start..start + n * size).ok_or_else(cut_short)?;
        let mut vars: Vec<XVar> = block
            .chunks_exact(size)
            .map(|s| {
                let long = enc.padded(s.get(88..120).unwrap_or(&[]));
                XVar {
                    text: be(&s[..2]) == 2,
                    len: be(&s[4..6]),
                    at: be(&s[84..88]),
                    name: if v8 && !long.is_empty() { long } else { enc.padded(&s[8..16]) },
                    label: enc.padded(&s[16..56]),
                    format: enc.padded(&s[56..64]),
                    decimals: be(&s[66..68]) as u16,
                }
            })
            .collect();
        let mut at = start + (n * size).div_ceil(REC) * REC;
        // Labels and format names too long for the description follow in their own records.
        for (w, wide) in [("LABELV8", false), ("LABELV9", true)] {
            let Some(h) = b.get(at..at + REC).and_then(|r| header(r, w)) else { continue };
            let count = number_in(&h[..15]).or_else(|| number_in(h.split(|c| *c == b' ').find(|p| !p.is_empty())?)).unwrap_or(0);
            let mut p = at + REC;
            for _ in 0..count {
                let head = if wide { 10 } else { 6 };
                let s = b.get(p..p + head).ok_or_else(cut_short)?;
                let l: Vec<usize> = s.chunks_exact(2).map(be).collect();
                p += head;
                let mut next = |k: usize| -> Result<String> {
                    let t = b.get(p..p + k).ok_or_else(cut_short)?;
                    p += k;
                    Ok(enc.padded(t))
                };
                let (name, label) = (next(l[1])?, next(l[2])?);
                let format = if wide { Some(next(l[3])?).filter(|f| !f.is_empty()) } else { None };
                if wide {
                    next(l[4])?;
                }
                if let Some(v) = l[0].checked_sub(1).and_then(|k| vars.get_mut(k)) {
                    v.name = name;
                    v.label = label;
                    v.format = format.unwrap_or(std::mem::take(&mut v.format));
                }
            }
            at += REC + (p - at - REC).div_ceil(REC) * REC;
        }
        let h = b.get(at..at + REC).and_then(|r| header(r, word("OBS", "OBSV8"))).ok_or_else(cut_short)?;
        let rows = if v8 { number_in(&h[..15]) } else { None };
        at += REC;
        // The next dataset, if there is one, starts on a record boundary.
        let mut end = at;
        let len: usize = vars.iter().map(|v| v.len).sum();
        if let Some(r) = rows.filter(|_| v8) {
            end += r.checked_mul(len).ok_or_else(cut_short)?.div_ceil(REC) * REC;
        } else {
            while end < b.len() && !b.get(end..end + REC).is_some_and(|r| header(r, word("MEMBER", "MEMBV8")).is_some()) {
                end += REC;
            }
        }
        out.push(Member { name, label, vars, data: &b[at.min(b.len())..end.min(b.len())], rows });
        i = end / REC;
    }
    if out.is_empty() {
        return Err(cut_short());
    }
    Ok(out)
}

fn xpt_decoder(o: &ReadOptions) -> Result<Decoder> {
    let enc = match &o.encoding {
        Some(n) => encoding_rs::Encoding::for_label(n.as_bytes()).ok_or_else(|| Error::settings(format!("\"{n}\" is not an encoding this program knows. Try UTF-8 or windows-1252.")))?,
        // Tried first; see read_xpt.
        None => encoding_rs::UTF_8,
    };
    Ok(Decoder::new(enc))
}

pub fn members_of(b: &[u8]) -> Result<Vec<String>> {
    Ok(members(b, &Decoder::new(encoding_rs::WINDOWS_1252))?.into_iter().map(|m| m.name).collect())
}

pub fn read_xpt(b: &[u8], o: &ReadOptions) -> Result<Dataset> {
    let enc = xpt_decoder(o)?;
    let ds = read_with(b, o, &enc)?;
    if enc.bad() > 0 && o.encoding.is_none() {
        // Not UTF-8 after all.
        return read_with(b, o, &Decoder::new(encoding_rs::WINDOWS_1252));
    }
    Ok(ds)
}

fn read_with(b: &[u8], o: &ReadOptions, enc: &Decoder) -> Result<Dataset> {
    let all = members(b, enc)?;
    let names: Vec<String> = all.iter().map(|m| m.name.clone()).collect();
    let m = match &o.sheet {
        Some(s) => all.into_iter().find(|m| m.name.eq_ignore_ascii_case(s)).ok_or_else(|| Error::settings(format!("This file has no dataset named \"{s}\". It holds {}.", prep::series(&names))))?,
        None => all.into_iter().next().expect("at least one"),
    };
    let len: usize = m.vars.iter().map(|v| v.len).sum();
    if m.vars.iter().any(|v| v.at.checked_add(v.len).is_none_or(|e| e > len) || (!v.text && !(2..=8).contains(&v.len))) || (len == 0 && !m.vars.is_empty()) {
        return Err(cut_short());
    }
    let there = m.data.len().checked_div(len).unwrap_or(0);
    let mut n = m.rows.unwrap_or(there).min(there);
    if m.rows.is_none() {
        // Version 5 does not say how many cases there are, and fills its last record with blanks.
        let floor = (m.data.len().saturating_sub(REC - 1)).div_ceil(len.max(1)).min(there);
        while n > floor && m.data[(n - 1) * len..n * len].iter().all(|c| *c == b' ') {
            n -= 1;
        }
    }
    check_cells(n, m.vars.len())?;
    let mut ds = Dataset { name: m.name.clone(), label: m.label.clone(), n_rows: n, ..Default::default() };
    if m.rows.is_some_and(|r| r > n) {
        ds.notes.push(Finding::lost_all(Topic::Structure, "Cases missing from the file: it is shorter than it says. It may have been cut short", m.rows.unwrap_or(0) - n));
    }
    for (k, x) in m.vars.iter().enumerate() {
        o.ctl.step(k * 1024, m.vars.len() * 1024)?;
        let mut v = Variable::new(&x.name, if x.text { VarType::Text } else { kind(&x.format) });
        v.label = x.label.clone();
        if v.var_type == VarType::Number && x.decimals > 0 {
            v.extras.decimals = Some(x.decimals.min(16) as u8);
        }
        v.extras.sas_format = Some(x.format.clone()).filter(|f| !f.is_empty());
        let cell = |r: usize| &m.data[r * len + x.at..r * len + x.at + x.len];
        let mut c = if x.text {
            Column::new(v, ColumnData::Text((0..n).map(|r| text_cell(enc.padded(cell(r)))).collect()))
        } else {
            let mut reasons = Reasons::new();
            let mut nums: Vec<f64> = (0..n)
                .map(|r| match from_ibm(cell(r)) {
                    Ok(y) => from_sas(v.var_type, y),
                    Err(t) => {
                        if t != '.' {
                            reasons.insert(r as u32, t.to_ascii_lowercase());
                        }
                        f64::NAN
                    }
                })
                .collect();
            if v.var_type == VarType::Date {
                ds.notes.extend(crate::whole_days(&v.name, &mut nums));
            }
            Column { var: v, data: ColumnData::Num(nums), reasons }
        };
        c.var.original_name.clone_from(&c.var.name);
        ds.columns.push(c);
    }
    let custom: Vec<String> = m.vars.iter().filter(|x| !x.text && kind(&x.format) == VarType::Number).map(|x| x.format.trim_end_matches(|c: char| c.is_ascii_digit()).to_ascii_uppercase()).filter(|f| !built_in(f)).collect();
    if !custom.is_empty() && !o.raw {
        ds.notes.push(Finding::lost_all(Topic::ValueLabels, format!("Transport files name value labels but do not hold them. Not in this file: {}", prep::series(&custom)), custom.len()));
    }
    ds.notes.extend(enc.finding());
    Ok(ds)
}

fn reserved(s: &str) -> bool {
    ["_N_", "_ERROR_", "_NUMERIC_", "_CHARACTER_", "_ALL_"].iter().any(|r| r.eq_ignore_ascii_case(s))
}

const fn rule(max: usize) -> NameRule {
    NameRule { max_chars: max, max_bytes: max, first: |c| c.is_ascii_alphabetic() || c == '_', rest: |c| c.is_ascii_alphanumeric() || c == '_', reserved, ignore_case: true }
}

pub fn prepare_xpt(ds: &Dataset, o: &WriteOptions) -> Prep {
    let v5 = o.xpt_version == 5;
    let mut p = Prep::new(ds, if v5 { "SAS transport version 5" } else { "SAS transport" }, o.choices);
    p.list_extras(false);
    p.names(&rule(if v5 { 8 } else { 32 }));
    p.numbers(IBM_MAX);
    p.blank_text(true);
    p.long_text(if v5 { 200 } else { 32_767 }, Unit::Bytes);
    p.codes_to_letters(true);
    p.drop_date_labels(false);
    p.file_label(40, Unit::Bytes);
    p.trim_labels();
    p.labels(if v5 { 40 } else { 256 }, 32_767, Unit::Bytes);
    p.drop_levels();
    if v5 && p.ds.columns.iter().all(Column::is_text) {
        // The format fills its last record with blanks, and does not say how many cases it has.
        let n = (0..p.ds.n_rows).rev().take_while(|r| p.ds.columns.iter().all(|c| c.cell(*r).is_none())).count();
        if n > 0 {
            p.ds.keep_rows(&(0..p.ds.n_rows - n).collect::<Vec<_>>());
            p.findings.push(Finding::lost_all(Topic::Structure, "Empty cases at the end: version 5 cannot tell them from nothing. Version 8 can", n));
        }
    }
    let (mut labels, mut small) = (0, 0);
    for c in &mut p.ds.columns {
        labels += c.var.value_labels.len() + c.var.reason_labels.len();
        if let ColumnData::Num(v) = &mut c.data {
            for x in v.iter_mut().filter(|x| **x != 0.0 && x.abs() < IBM_MIN) {
                *x = 0.0;
                small += 1;
            }
        }
    }
    if small > 0 {
        p.findings.push(Finding::changed_all(Topic::Numbers, "Numbers closer to zero than a transport file can hold became 0", small));
    }
    if labels > 0 {
        if o.labels_file {
            p.findings.push(Finding::changed_all(Topic::ValueLabels, "Value labels go in a second file, which SAS runs to make them: transport files cannot hold them", labels));
        } else {
            for c in &mut p.ds.columns {
                c.var.value_labels.clear();
                c.var.reason_labels.clear();
            }
            p.findings.push(Finding::lost_all(Topic::ValueLabels, "Value labels: transport files cannot hold them, and the file for them was switched off", labels));
        }
    }
    p
}

struct W(Vec<u8>);

impl W {
    fn pad(&mut self, s: &[u8], n: usize) {
        let k = s.len().min(n);
        self.0.extend_from_slice(&s[..k]);
        self.0.resize(self.0.len() + n - k, b' ');
    }
    fn be(&mut self, v: usize, n: usize) {
        self.0.extend_from_slice(&(v as u64).to_be_bytes()[8 - n..]);
    }
    fn head(&mut self, word: &str, rest: &str) {
        self.pad(format!("HEADER RECORD*******{word:<8}HEADER RECORD!!!!!!!{rest}").as_bytes(), REC);
    }
    fn fill(&mut self) {
        self.0.resize(self.0.len().div_ceil(REC) * REC, b' ');
    }
}

pub fn write_xpt(ds: &Dataset, o: &WriteOptions) -> Result<Output> {
    let v8 = o.xpt_version != 5;
    let zeros = "0".repeat(30);
    let (y, m, d) = dates::civil_from_days((o.stamp / DAY).floor() as i64);
    let clock = dates::show(VarType::DateTime, o.stamp.floor());
    let stamp = format!("{d:02}{}{:02}:{}", crate::MONTHS[(m - 1) as usize].to_uppercase(), y.rem_euclid(100), clock.get(11..19).unwrap_or("00:00:00"));
    let name = rule(if v8 { 32 } else { 8 }).fit(&[o.stem.to_ascii_uppercase()]).remove(0);
    let mut w = W(Vec::new());
    w.head(if v8 { "LIBV8" } else { "LIBRARY" }, &zeros);
    w.pad(b"SAS     SAS     SASLIB  9.4     PRISM", 64);
    w.pad(stamp.as_bytes(), 16);
    w.pad(stamp.as_bytes(), REC);
    w.head(if v8 { "MEMBV8" } else { "MEMBER" }, "000000000000000001600000000140");
    w.head(if v8 { "DSCPTV8" } else { "DSCRPTR" }, &zeros);
    w.pad(b"SAS", 8);
    w.pad(name.as_bytes(), if v8 { 32 } else { 8 });
    w.pad(b"SASDATA 9.4     PRISM", if v8 { 24 } else { 48 });
    w.pad(stamp.as_bytes(), 16);
    w.pad(stamp.as_bytes(), 32);
    w.pad(ds.label.as_bytes(), 48);
    w.head(if v8 { "NAMSTV8" } else { "NAMESTR" }, &format!("{:010}{}", ds.columns.len(), &zeros[..20]));
    if ds.columns.len() > if v8 { 32_767 } else { 9_999 } {
        return Err(Error::unsupported("A SAS transport file cannot hold this many variables. Drop some under More options, or choose another format."));
    }
    let lens: Vec<usize> = ds
        .columns
        .iter()
        .map(|c| c.texts().map_or(8, |v| v.iter().flatten().map(String::len).max().unwrap_or(1).max(1)))
        .collect();
    let shorts = rule(8).fit(&ds.columns.iter().map(|c| c.var.name.clone()).collect::<Vec<_>>());
    let mut at = 0;
    let mut long = Vec::new();
    for (k, c) in ds.columns.iter().enumerate() {
        let v = &c.var;
        let (fmt, fw, fd): (&str, usize, usize) = match v.var_type {
            VarType::Date => ("DATE", 9, 0),
            VarType::DateTime => ("DATETIME", 20, 0),
            VarType::Time => ("TIME", 8, 0),
            _ => ("", 0, 0),
        };
        w.be(if c.is_text() { 2 } else { 1 }, 2);
        w.be(0, 2);
        w.be(lens[k], 2);
        w.be(k + 1, 2);
        w.pad(shorts[k].as_bytes(), 8);
        w.pad(text::cut_bytes(&v.label, 40).as_bytes(), 40);
        w.pad(fmt.as_bytes(), 8);
        for x in [fw, fd, 0, 0] {
            w.be(x, 2);
        }
        w.pad(b"", 8);
        w.be(0, 4);
        w.be(at, 4);
        if v8 {
            w.pad(v.name.as_bytes(), 32);
            w.be(v.label.len(), 2);
            for _ in 0..9 {
                w.be(0, 2);
            }
        } else {
            for _ in 0..13 {
                w.be(0, 4);
            }
        }
        if v8 && v.label.len() > 40 {
            long.push(k);
        }
        at += lens[k];
    }
    w.fill();
    if !long.is_empty() {
        w.head("LABELV8", &format!("{:>15}{:>15}", long.len(), 0));
        for k in long {
            let v = &ds.columns[k].var;
            w.be(k + 1, 2);
            w.be(v.name.len(), 2);
            w.be(v.label.len(), 2);
            w.0.extend_from_slice(v.name.as_bytes());
            w.0.extend_from_slice(v.label.as_bytes());
        }
        w.fill();
    }
    if v8 {
        w.head("OBSV8", &format!("{:>15}{:>15}", ds.n_rows, 0));
    } else {
        w.head("OBS", &zeros);
    }
    for r in 0..ds.n_rows {
        o.ctl.step(r, ds.n_rows)?;
        for (c, len) in ds.columns.iter().zip(&lens) {
            match &c.data {
                ColumnData::Text(v) => w.pad(v[r].as_deref().unwrap_or("").as_bytes(), *len),
                ColumnData::Num(v) => {
                    let mut b = [0u8; 8];
                    if v[r].is_nan() {
                        b[0] = c.reasons.get(&(r as u32)).map_or(b'.', |l| l.to_ascii_uppercase() as u8);
                    } else {
                        b = to_ibm(to_sas(c.var.var_type, v[r]));
                    }
                    w.0.extend_from_slice(&b);
                }
            }
        }
    }
    w.fill();
    let mut out = Output { main: w.0, beside: Vec::new() };
    if let Some(s) = formats_file(ds, &name, o) {
        out.beside.push((format!("{}-formats.sas", o.stem), s.into_bytes()));
    }
    Ok(out)
}

/// A SAS program that makes the value labels a transport file cannot hold.
fn formats_file(ds: &Dataset, member: &str, o: &WriteOptions) -> Option<String> {
    let labelled: Vec<&Column> = ds.columns.iter().filter(|c| !(c.var.value_labels.is_empty() && c.var.reason_labels.is_empty())).collect();
    if labelled.is_empty() {
        return None;
    }
    let q = |s: &str| format!("'{}'", s.replace('\'', "''").replace(['\r', '\n'], " "));
    // A format's name has at most 32 characters, 31 for text, and does not end in a digit.
    let wanted: Vec<String> = labelled.iter().map(|c| format!("{}_f", text::cut_chars(&c.var.name, 24))).collect();
    let names: Vec<String> = rule(29).fit(&wanted).into_iter().map(|n| if n.ends_with(|c: char| c.is_ascii_digit()) { format!("{n}f") } else { n }).collect();
    let mut s = format!(
        "/* Value labels for {}.xpt, made by Prism Transfer.\r\n   1. Change the folder in the libname line to the one that holds {0}.xpt.\r\n   2. Run this program in SAS. It makes the formats, copies the data to WORK, and attaches the formats. */\r\n\r\nproc format;\r\n",
        o.stem.replace("*/", "")
    );
    let mut attach = String::new();
    for (c, f) in labelled.iter().zip(&names) {
        let d = if c.is_text() { "$" } else { "" };
        s.push_str(&format!("  value {d}{f}\r\n"));
        for l in &c.var.value_labels {
            let v = match &l.value {
                Scalar::Num(x) => fmt_num(*x),
                Scalar::Text(t) => q(t),
            };
            s.push_str(&format!("    {v} = {}\r\n", q(&l.label)));
        }
        for (l, t) in &c.var.reason_labels {
            s.push_str(&format!("    .{} = {}\r\n", l.to_ascii_uppercase(), q(t)));
        }
        s.push_str("  ;\r\n");
        if !c.var.var_type.is_time() {
            attach.push_str(&format!("  format {} {d}{f}.;\r\n", c.var.name));
        }
    }
    // Between single quotes SAS runs nothing. Between double quotes a % or & in the file's name would be a command.
    let file = q(&format!("C:\\your folder\\{}.xpt", o.stem));
    let load = if o.xpt_version == 5 {
        format!("libname prism xport {file};\r\n\r\nproc copy in=prism out=work;\r\nrun;\r\n")
    } else {
        format!("%xpt2loc(libref=work, filespec={file});\r\n")
    };
    s.push_str(&format!("run;\r\n\r\n{load}\r\ndata work.{member};\r\n  set work.{member};\r\n{attach}run;\r\n"));
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ibm_numbers_come_back_exactly() {
        let mut x = 1.0f64;
        for k in 0..4000 {
            x = (x * 1.234_567_890_123 + 0.1) % 1e70;
            for y in [x, -x, 1.0 / x, f64::from(k), x.fract()] {
                if y != 0.0 && y.abs() > IBM_MIN {
                    assert_eq!(from_ibm(&to_ibm(y)), Ok(y));
                }
            }
        }
        assert_eq!(to_ibm(1.0), [0x41, 0x10, 0, 0, 0, 0, 0, 0]);
        assert_eq!(from_ibm(b"A\0\0\0\0\0\0\0"), Err('A'));
        assert_eq!(from_ibm(&to_ibm(IBM_MAX)), Ok(IBM_MAX));
    }

    #[test]
    fn sas_formats() {
        for (f, t) in [("DATE9.", VarType::Date), ("MMDDYY10.", VarType::Date), ("YYMMDDN8.", VarType::Date), ("DATETIME20.", VarType::DateTime), ("TIME8.", VarType::Time), ("BEST12.", VarType::Number), ("$CHAR8.", VarType::Number), ("DATES_F", VarType::Number)] {
            assert_eq!(kind(f), t, "{f}");
        }
    }
}

//! Invented datasets of every awkward kind, through every format. Two things must hold for each: the new file reads
//! back as what was meant (the engine checks that itself and refuses otherwise), and every difference from the source
//! is in the findings. A silent loss is the worst fault this program can have.

use std::path::Path;
use transfer_engine::*;
use transfer_model::compare::{diff, Exact};
use transfer_model::*;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }
    fn of<'a, T>(&mut self, v: &'a [T]) -> &'a T {
        &v[self.below(v.len())]
    }
}

const NAMES: &[&str] = &["q1", "Trust", "a variable", "1st", "Größe", "東京", "שלום", "if", "_n", "ALL", "x.y", "$cash", "this_name_is_far_longer_than_thirty_two_characters", "e😀", "Q1", "data", "_", "with", "int"];
const TEXTS: &[&str] = &["", " ", "a", "Refused", "naïve", "東京", "😀 ok", "it's \"quoted\", twice", "line\nbreak", "win\r\nbreak", "tab\there", " lead", "trail ", "=1+1", "-5", "007", "NA", "1e5", "TRUE", "2026-12-21", "\u{feff}x", "a;b,c", ".", "x\u{0301}"];
const NUMS: &[f64] = &[0.0, 1.0, 2.0, -1.0, -99.0, -98.0, 0.1, 1.0 / 3.0, 1e10, 1e-300, 1e300, 9007199254740993.0, 123456789012.0, 2147483647.0, 100.0, 101.0, 32740.0, 32741.0, -0.0, 5e-324, 1.7e38];

fn column(r: &mut Rng, name: &str, n: usize) -> Column {
    let t = *r.of(&[VarType::Number, VarType::Number, VarType::Number, VarType::Text, VarType::Text, VarType::Date, VarType::DateTime, VarType::Time]);
    let mut v = Variable::new(name, t);
    if r.one_in(2) {
        v.label = r.of(&["Plain label", "Étiquette 東京", "It's a \"label\"", "two\nlines", " spaced "]).to_string().repeat(if r.one_in(8) { 40 } else { 1 });
    }
    v.level = *r.of(&[None, Some(Level::Nominal), Some(Level::Ordinal), Some(Level::Scale)]);
    let day = |r: &mut Rng| *r.of(&[0.0, -21914.0, 20808.0, -100_000.0, -3653.0, 60_000.0]);
    let value = |r: &mut Rng| match t {
        VarType::Number => *r.of(NUMS),
        VarType::Date => day(r),
        VarType::DateTime => day(r) * 86400.0 + *r.of(&[0.0, 1.0, 43_200.0, 86_399.0, 0.5]),
        _ => *r.of(&[0.0, 1.0, 27_000.0, 86_399.0, 30.25]),
    };
    let text = |r: &mut Rng| if r.one_in(12) { r.of(&["é", "word ", "東"]).repeat(200 + r.below(200)) } else { r.of(TEXTS).to_string() };
    if t == VarType::Text {
        let cells: Vec<Option<String>> = (0..n).map(|_| if r.one_in(5) { None } else { Some(text(r)) }).collect();
        if r.one_in(2) {
            for x in cells.iter().flatten().take(3) {
                if v.label_of(&Scalar::Text(x.clone())).is_none() {
                    v.value_labels.push(ValueLabel { value: Scalar::Text(x.clone()), label: format!("means {}", v.value_labels.len()) });
                }
            }
        }
        if r.one_in(4) {
            v.missing.codes.push(Scalar::Text("Refused".into()));
        }
        return Column::new(v, ColumnData::Text(cells));
    }
    let cells: Vec<f64> = (0..n).map(|_| if r.one_in(5) { f64::NAN } else { value(r) }).collect();
    let mut c = Column::new(v, ColumnData::Num(cells));
    if t == VarType::Number || r.one_in(6) {
        for k in 0..r.below(6) {
            let x = value(r);
            if c.var.label_of(&Scalar::Num(x)).is_none() {
                c.var.value_labels.push(ValueLabel { value: Scalar::Num(x), label: r.of(&["Yes", "No", "Don't know", "Größe", "", "Yes"]).to_string() + &"!".repeat(k % 3) });
            }
        }
        match r.below(6) {
            0 => c.var.missing.codes.extend([Scalar::Num(-99.0), Scalar::Num(-98.0)]),
            1 => c.var.missing.range = Some((100.0, f64::INFINITY)),
            2 => {
                c.var.missing.range = Some((f64::NEG_INFINITY, -90.0));
                c.var.missing.codes.push(Scalar::Num(100.0));
            }
            3 => c.var.missing.codes.extend((0..8).map(|k| Scalar::Num(-99.0 + f64::from(k)))),
            _ => {}
        }
    }
    if r.one_in(3) {
        let letters = r.of(&[&['a', 'b'][..], &['z'], &['a', 'b', 'c', 'd', 'e'], &['_']]).to_vec();
        let nums = c.nums().unwrap_or(&[]).to_vec();
        for (k, _) in nums.iter().enumerate().filter(|(_, x)| x.is_nan()) {
            c.reasons.insert(k as u32, *r.of(&letters));
        }
        if t == VarType::Number && r.one_in(2) {
            c.var.reason_labels.insert(letters[0], "Refused".into());
        }
    }
    c
}

fn dataset(seed: u64) -> Dataset {
    let mut r = Rng(seed);
    let n = *r.of(&[0, 1, 2, 7, 30]);
    let cols = *r.of(&[1, 1, 1, 2, 6]);
    let mut names: Vec<String> = (0..cols).map(|_| r.of(NAMES).to_string()).collect();
    let mut seen = std::collections::HashSet::new();
    for (k, n) in names.iter_mut().enumerate() {
        if !seen.insert(n.clone()) {
            *n = format!("{n}_{k}");
        }
    }
    let columns = names.iter().map(|name| column(&mut r, name, n)).collect();
    Dataset { n_rows: n, ..Dataset::new("t", columns) }
}

const WRITES: &[Format] = &[Format::Spss, Format::Stata, Format::Sas, Format::R, Format::Pstat, Format::Excel, Format::Csv];

/// Every pair goes through real files, on several threads.
fn sweep(from: u64, to: u64) {
    let faults = std::sync::Mutex::new(Vec::new());
    let next = std::sync::atomic::AtomicU64::new(from);
    std::thread::scope(|s| {
        for _ in 0..6 {
            s.spawn(|| {
                let dir = tempfile::tempdir().unwrap();
                loop {
                    let seed = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if seed >= to || faults.lock().unwrap().len() > 14 {
                        return;
                    }
                    for f in WRITES {
                        if std::env::var_os("PT_TRACE").is_some() {
                            eprintln!("start {seed} {f:?}");
                        }
                        if let Some(m) = one(seed, *f, dir.path()) {
                            faults.lock().unwrap().push(format!("seed {seed} {f:?}: {m}"));
                        }
                        if std::env::var_os("PT_TRACE").is_some() {
                            eprintln!("end {seed} {f:?}");
                        }
                    }
                }
            });
        }
    });
    let f = faults.into_inner().unwrap();
    assert!(f.is_empty(), "{} faults\n{}", f.len(), f.join("\n"));
}

fn one(seed: u64, f: Format, dir: &Path) -> Option<String> {
    let ds = dataset(seed);
    let src = Opened { path: dir.join("source.none"), format: Format::Spss, data: ds.clone(), sheets: vec![], sheet: None, companions: vec![], stamp: 1.7e9 };
    let mut t = Target { overwrite: true, ..Target::new(f) };
    t.write.choices.long_text = LongText::Cut;
    t.write.xpt_version = if seed % 3 == 0 { 5 } else { 8 };
    let out = dir.join(format!("out.{}", f.ext()));
    let before = match check(&src, &Selection::default(), &t) {
        Ok(c) => c,
        Err(e) => return Some(format!("check: {e}")),
    };
    let done = match transfer(&src, &Selection::default(), &t, &out) {
        Ok(d) => d,
        Err(e) => {
            let c: Vec<_> = ds.columns.iter().filter(|c| std::env::var_os("PT_SHOW").is_some() && !c.var.value_labels.is_empty()).map(|c| (&c.var.name, c.var.var_type, &c.var.value_labels, &c.var.missing, &c.reasons)).collect();
            return Some(format!("transfer: {e} {c:?}"));
        }
    };
    if before.findings != done.findings {
        return Some("the check and the result differ".into());
    }
    let back = match open(&out, None, &ReadOptions::default()) {
        Ok(b) => b.data,
        Err(e) => return Some(format!("open: {e}")),
    };
    let mut back = back;
    if f == Format::Pstat {
        // This format always has a level, so a variable with none gets the usual one.
        for (a, b) in ds.columns.iter().zip(&mut back.columns) {
            b.var.level = a.var.level.and(b.var.level);
        }
    }
    let quiet = done.findings.iter().all(|f| f.kind == Kind::Kept);
    let how = Exact { dictionary: true, levels: true };
    // Same data, or something was said about it. For one variable, that is a strong test.
    let d = diff(&ds, &back, how);
    if quiet && !d.is_empty() {
        return Some(format!("silent: {d:?}"));
    }
    // Several variables: each that differs must be named, or be covered by a finding about the whole file.
    if back.columns.len() == ds.columns.len() && back.n_rows == ds.n_rows {
        for (a, b) in ds.columns.iter().zip(&back.columns) {
            let mut b = b.clone();
            b.var.name.clone_from(&a.var.name);
            let one = |c: &Column| Dataset { n_rows: ds.n_rows, ..Dataset::new("t", vec![c.clone()]) };
            let d = diff(&one(a), &one(&b), how);
            if !d.is_empty() && !done.findings.iter().any(|f| f.kind != Kind::Kept && f.subject.as_ref().is_none_or(|s| *s == a.var.name)) {
                let show = |c: &Column| if std::env::var_os("PT_SHOW").is_some() { format!("{:?} {:?} {:?} {:?}", c.var.var_type, c.var.value_labels, c.var.missing, c.var.reason_labels) } else { String::new() };
                return Some(format!("silent in {}: {d:?} {} | {}", a.var.name, show(a), show(&b)));
            }
        }
    }
    None
}

/// A longer run, for before a release: PT_SEEDS=from-to.
#[test]
fn nothing_is_lost_in_silence_more() {
    if let Some((a, b)) = std::env::var("PT_SEEDS").ok().as_deref().and_then(|s| s.split_once('-')) {
        sweep(a.parse().unwrap(), b.parse().unwrap());
    }
}

#[test]
fn nothing_is_lost_in_silence_1() {
    sweep(0, 60);
}
#[test]
fn nothing_is_lost_in_silence_2() {
    sweep(10_000, 10_060);
}

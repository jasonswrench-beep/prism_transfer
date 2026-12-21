//! An invented study with one of everything, for the round-trip tests.
#![allow(dead_code)]

use transfer_model::compare::{diff, Exact};
use transfer_model::*;

pub fn vl(v: f64, l: &str) -> ValueLabel {
    ValueLabel { value: Scalar::Num(v), label: l.into() }
}
pub fn tl(v: &str, l: &str) -> ValueLabel {
    ValueLabel { value: Scalar::Text(v.into()), label: l.into() }
}
pub fn s(v: &[&str]) -> Vec<Option<String>> {
    v.iter().map(|x| (!x.is_empty()).then(|| x.to_string())).collect()
}

pub const NAN: f64 = f64::NAN;

pub fn study() -> Dataset {
    let mut trust = Column::num("trust", vec![1.0, 5.0, -99.0, -98.0, NAN]);
    trust.var.label = "I trust my team".into();
    trust.var.level = Some(Level::Ordinal);
    trust.var.value_labels = vec![vl(1.0, "Strongly disagree"), vl(5.0, "Strongly agree"), vl(-99.0, "Refused"), vl(-98.0, "Don't know")];
    trust.var.missing.codes = vec![Scalar::Num(-99.0), Scalar::Num(-98.0)];
    let mut score = Column::num("score", vec![0.1, -2.5, 1e10, 1.0 / 3.0, NAN]);
    score.var.level = Some(Level::Scale);
    let mut range = Column::num("ranged", vec![1.0, 2.0, 97.0, 98.0, 99.0]);
    range.var.missing.range = Some((97.0, f64::INFINITY));
    let mut sex = Column::text("sex", s(&["f", "m", "", "m", "f"]));
    sex.var.value_labels = vec![tl("f", "Female"), tl("m", "Male")];
    sex.var.level = Some(Level::Nominal);
    let mut town = Column::text("town", s(&["Orl\u{e9}ans", "S\u{e3}o Paulo", "", "\u{6771}\u{4eac}", "Coventry Town Centre"]));
    town.var.label = "Where they live".into();
    let mut site = Column::text("site_name", s(&["north campus", "south campus", "", "north campus", "n/a or other"]));
    site.var.value_labels = vec![tl("north campus", "North"), tl("south campus", "South")];
    let essay = Column::text("essay", vec![Some("word ".repeat(700).trim().into()), Some("short".into()), None, Some("\u{e9}".repeat(1000)), Some("x".repeat(255))]);
    let mut day = Column::num("visit", vec![0.0, -3653.0, 20_808.0, NAN, 11_016.0]);
    day.var.var_type = VarType::Date;
    let mut at = Column::num("started", vec![0.0, 1_797_867_000.5, -1.0, NAN, 951_782_400.0]);
    at.var.var_type = VarType::DateTime;
    let mut clock = Column::num("wake", vec![0.0, 27_000.0, 86_399.0, NAN, 60.0]);
    clock.var.var_type = VarType::Time;
    let mut ds = Dataset::new("study", vec![trust, score, range, sex, town, site, essay, day, at, clock]);
    ds.label = "An invented study".into();
    ds
}

/// Missing letters, as from Stata or SAS.
pub fn letters() -> Dataset {
    let mut a = Column::num("q1", vec![1.0, NAN, NAN, NAN, -99.0]);
    a.reasons = Reasons::from([(1, 'a'), (2, 'b')]);
    a.var.reason_labels = [('a', "Refused".to_string()), ('b', "Not asked".to_string())].into();
    a.var.value_labels = vec![vl(1.0, "Yes")];
    let mut b = Column::num("q2", vec![1.5, NAN, NAN, NAN, NAN]);
    b.reasons = Reasons::from([(1, 'a'), (2, 'b'), (3, 'c'), (4, 'z')]);
    let mut d = Column::num("d", vec![100.0, NAN, 200.0, NAN, 0.0]);
    d.var.var_type = VarType::Date;
    d.reasons = Reasons::from([(1, 'q')]);
    Dataset::new("letters", vec![a, b, d])
}

pub const ALL: Exact = Exact { dictionary: true, levels: true };

#[track_caller]
pub fn same(want: &Dataset, got: &Dataset, how: Exact) {
    let d = diff(want, got, how);
    assert!(d.is_empty(), "{d:#?}");
}

/// Reads a file cut short in many places, and with each byte changed. Reading may fail; it may not panic.
pub fn damage(b: &[u8], read: impl Fn(&[u8]) + Sync) {
    let work = |part: usize| {
        for at in (part..b.len()).step_by(8) {
            read(&b[..at]);
            for v in [0, 0xff, 0x80] {
                let mut c = b.to_vec();
                c[at] = v;
                read(&c);
            }
        }
    };
    let work = &work;
    std::thread::scope(|s| (0..8).for_each(|p| drop(s.spawn(move || work(p)))));
}

//! Which variables and cases go across, and under which names.

use crate::expr;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use transfer_model::finding::{group, plural};
use transfer_model::*;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Selection {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub keep: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub drop: Vec<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub rename: BTreeMap<String, String>,
    #[serde(rename = "where", skip_serializing_if = "Option::is_none")]
    pub filter: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sample: Option<Sample>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
}

/// A number of cases, or a share such as "10%".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Sample {
    Count(u64),
    Share(String),
}

impl Sample {
    pub fn parse(s: &str) -> Sample {
        s.trim().parse().map_or_else(|_| Sample::Share(s.trim().into()), Sample::Count)
    }
    fn of(&self, n: usize) -> Result<usize> {
        match self {
            Sample::Count(k) => Ok(usize::try_from(*k).unwrap_or(n).min(n)),
            Sample::Share(s) => {
                let p: f64 = s.strip_suffix('%').and_then(|p| p.trim().parse().ok()).filter(|p| (0.0..=100.0).contains(p)).ok_or_else(|| Error::settings(format!("\"{s}\" is not a sample. Write a number of cases, such as 100, or a share from 0% to 100%, such as 10%.")))?;
                Ok((n as f64 * p / 100.0).round() as usize)
            }
        }
    }
}

/// Picks `k` of `n` rows, in their own order. The same seed always gives the same rows.
fn pick(n: usize, k: usize, seed: u64) -> Vec<usize> {
    let mut s = seed;
    let mut next = || {
        // SplitMix64, a small published generator.
        s = s.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = s;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    };
    // Each row is taken with the chance that is left: k still wanted out of the rows still to come.
    let mut out = Vec::with_capacity(k);
    for i in 0..n {
        let left = (n - i) as u128;
        if (u128::from(next()) * left) >> 64 < (k - out.len()) as u128 {
            out.push(i);
        }
    }
    out
}

impl Selection {
    pub fn is_empty(&self) -> bool {
        *self == Selection { seed: self.seed, ..Default::default() }
    }

    /// Makes the dataset that goes across. What the person chose to leave out is said, and is not a loss.
    pub fn apply(&self, src: &Dataset) -> Result<Dataset> {
        if self.is_empty() {
            return Ok(src.clone());
        }
        let find = |n: &str| expr::find(src, n).ok_or_else(|| Error::settings(format!("There is no variable named \"{n}\" in this file. Check the variables under More options.")));
        let keep: HashSet<usize> = self.keep.iter().map(|n| find(n)).collect::<Result<_>>()?;
        let drop: HashSet<usize> = self.drop.iter().map(|n| find(n)).collect::<Result<_>>()?;
        let wanted: Vec<usize> = (0..src.columns.len()).filter(|k| (self.keep.is_empty() || keep.contains(k)) && !drop.contains(k)).collect();
        if wanted.is_empty() && !src.columns.is_empty() {
            return Err(Error::settings("No variables are chosen. Choose at least one under More options."));
        }
        // The filter may use a variable that is not kept.
        let rows = match &self.filter {
            Some(f) => {
                let f = expr::Filter::new(f, src)?;
                Some((0..src.n_rows).filter(|r| f.keeps(src, *r)).collect::<Vec<_>>())
            }
            None => None,
        };
        let filtered = rows.as_ref().map_or(src.n_rows, Vec::len);
        let rows = match &self.sample {
            Some(s) => {
                let took = pick(filtered, s.of(filtered)?, self.seed.unwrap_or(1));
                Some(rows.map_or_else(|| took.clone(), |r| took.iter().map(|k| r[*k]).collect()))
            }
            None => rows,
        };
        let kept_names: HashSet<&str> = wanted.iter().map(|k| src.columns[*k].var.name.as_str()).collect();
        let mut ds = Dataset {
            name: src.name.clone(),
            label: src.label.clone(),
            n_rows: src.n_rows,
            columns: wanted.iter().map(|k| src.columns[*k].clone()).collect(),
            stata_chars: src.stata_chars.clone(),
            // A note about a variable that stays behind is no news.
            notes: src.notes.iter().filter(|f| f.subject.as_deref().is_none_or(|s| kept_names.contains(s) || src.col(s).is_none())).cloned().collect(),
        };
        if let Some(r) = &rows {
            ds.keep_rows(r);
        }
        for (from, to) in &self.rename {
            let k = find(from)?;
            let to = to.trim();
            if to.is_empty() {
                return Err(Error::settings(format!("The new name for {} is empty.", src.columns[k].var.name)));
            }
            if let Some(at) = wanted.iter().position(|w| *w == k) {
                ds.columns[at].var.name = to.into();
            }
        }
        let mut seen = HashSet::new();
        if let Some(c) = ds.columns.iter().find(|c| !seen.insert(&c.var.name)) {
            return Err(Error::settings(format!("Two variables would both be named {}. Give one of them another name.", c.var.name)));
        }
        let gone = src.columns.len() - ds.columns.len();
        if gone > 0 {
            ds.notes.push(Finding::kept(Topic::Structure, format!("{} of {}, as you chose", group(ds.columns.len() as u64), plural(src.columns.len() as u64, "variable", "variables")), ds.columns.len()));
        }
        if rows.is_some() {
            ds.notes.push(Finding::kept(Topic::Structure, format!("{} of {}, as you chose", group(ds.n_rows as u64), plural(src.n_rows as u64, "case", "cases")), ds.n_rows));
        }
        Ok(ds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_are_the_same_each_time() {
        let a = pick(1000, 100, 7);
        assert_eq!((a.len(), a.clone()), (100, pick(1000, 100, 7)));
        assert!(a.windows(2).all(|w| w[0] < w[1]) && a != pick(1000, 100, 8));
        assert_eq!((pick(5, 5, 1).len(), pick(5, 0, 1).len(), pick(0, 0, 1).len()), (5, 0, 0));
        // Every row has the same chance.
        let mut hits = [0; 10];
        (0..4000).for_each(|s| pick(10, 3, s).into_iter().for_each(|r| hits[r] += 1));
        assert!(hits.iter().all(|h| (1050..1350).contains(h)), "{hits:?}");
        assert_eq!(Sample::parse("10%").of(255).unwrap(), 26);
        assert!(Sample::parse("ten").of(5).is_err() && Sample::parse("-3").of(5).is_err());
    }

    #[test]
    fn keep_drop_rename_and_filter() {
        let mut src = Dataset::new("t", vec![Column::num("a", vec![1.0, 2.0, 3.0]), Column::num("b", vec![4.0, 5.0, 6.0]), Column::num("c", vec![0.0; 3])]);
        src.notes.push(Finding::lost(Topic::Dates, "c", "x", 1));
        let s = Selection { drop: vec!["C".into()], rename: BTreeMap::from([("a".into(), "b".into()), ("b".into(), "a".into())]), filter: Some("c = 0 and a > 1".into()), ..Default::default() };
        let d = s.apply(&src).unwrap();
        assert_eq!(d.columns.iter().map(|c| c.var.name.as_str()).collect::<Vec<_>>(), ["b", "a"]);
        assert_eq!((d.n_rows, d.columns[0].nums().unwrap()), (2, &[2.0, 3.0][..]));
        assert!(d.notes.iter().all(|f| f.kind == Kind::Kept));
        assert!(Selection { rename: BTreeMap::from([("a".into(), "b".into())]), ..Default::default() }.apply(&src).is_err());
        assert!(Selection { keep: vec!["zz".into()], ..Default::default() }.apply(&src).is_err());
    }
}

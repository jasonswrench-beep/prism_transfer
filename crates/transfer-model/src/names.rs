//! Making names fit a format: replace what is not allowed with `_`, put `v_` in front of a first character that is not
//! allowed, cut to the limit, then add `_2`, `_3` and so on until the name is unique.

use std::collections::HashSet;

pub struct NameRule {
    pub max_chars: usize,
    pub max_bytes: usize,
    pub first: fn(char) -> bool,
    pub rest: fn(char) -> bool,
    pub reserved: fn(&str) -> bool,
    /// Names that differ only in case are the same name.
    pub ignore_case: bool,
}

fn cut(s: &str, r: &NameRule, less: usize) -> String {
    let s = crate::text::cut_chars(s, r.max_chars - less);
    crate::text::cut_bytes(s, r.max_bytes - less).to_string()
}

impl NameRule {
    fn valid(&self, n: &str) -> bool {
        n.chars().next().is_some_and(self.first) && n.chars().all(self.rest) && !n.ends_with('.') && n.chars().count() <= self.max_chars && n.len() <= self.max_bytes && !(self.reserved)(n)
    }
    fn key(&self, n: &str) -> String {
        if self.ignore_case { n.to_lowercase() } else { n.to_string() }
    }
    fn fix(&self, n: &str) -> String {
        if self.valid(n) {
            return n.to_string();
        }
        let mut s: String = n.chars().map(|c| if (self.rest)(c) { c } else { '_' }).collect();
        if !s.chars().next().is_some_and(self.first) || (self.reserved)(&s) {
            s = format!("v_{s}");
        }
        let mut s = cut(&s, self, 0);
        if s.ends_with('.') {
            s.pop();
            s.push('_');
        }
        s
    }
    /// A valid, unique name for each of `names`. A name that is already valid keeps it, whatever comes before it.
    pub fn fit(&self, names: &[String]) -> Vec<String> {
        let mut used: HashSet<String> = HashSet::new();
        let mut out: Vec<Option<String>> = names.iter().map(|n| (self.valid(n) && used.insert(self.key(n))).then(|| n.clone())).collect();
        let mut next: std::collections::HashMap<String, usize> = Default::default();
        for (o, n) in out.iter_mut().zip(names) {
            if o.is_some() {
                continue;
            }
            let base = self.fix(n);
            let mut name = base.clone();
            let i = next.entry(self.key(&base)).or_insert(2);
            while !used.insert(self.key(&name)) {
                let sfx = format!("_{i}");
                name = format!("{}{sfx}", cut(&base, self, sfx.len()));
                *i += 1;
            }
            *o = Some(name);
        }
        out.into_iter().flatten().collect()
    }
}

/// Unique names out of a header row: blanks become `column_N`, repeats get `_2`, `_3`. Returns how many changed.
pub fn unique(header: &[String]) -> (Vec<String>, usize) {
    let mut used: HashSet<String> = header.iter().map(|h| h.trim().to_string()).collect();
    let mut seen: HashSet<String> = HashSet::new();
    let mut changed = 0;
    let out = header
        .iter()
        .enumerate()
        .map(|(k, h)| {
            let h = h.trim();
            let base = if h.is_empty() { format!("column_{}", k + 1) } else { h.to_string() };
            if !h.is_empty() && seen.insert(base.clone()) {
                return base;
            }
            changed += 1;
            let mut name = base.clone();
            let mut i = 2;
            while !used.insert(name.clone()) {
                name = format!("{base}_{i}");
                i += 1;
            }
            name
        })
        .collect();
    (out, changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(max: usize) -> NameRule {
        NameRule { max_chars: max, max_bytes: max, first: |c| c.is_ascii_alphabetic() || c == '_', rest: |c| c.is_ascii_alphanumeric() || c == '_', reserved: |s| s == "if", ignore_case: true }
    }

    #[test]
    fn names_follow_the_rule() {
        let n: Vec<String> = ["trust in team", "1st", "if", "abcdefghijkl", "abcdefghijmn", "abcdefgh", "ABCDEFGH", ""].iter().map(|s| s.to_string()).collect();
        assert_eq!(rule(8).fit(&n), ["trust_in", "v_1st", "v_if", "abcdef_2", "abcdef_3", "abcdefgh", "ABCDEF_4", "v_"]);
    }

    #[test]
    fn many_names_that_collide_stay_unique_and_short() {
        let n: Vec<String> = (0..12_000).map(|i| format!("a_long_question_about_something_{i}")).collect();
        let f = rule(8).fit(&n);
        assert_eq!(f.iter().collect::<HashSet<_>>().len(), n.len());
        assert!(f.iter().all(|x| x.len() <= 8));
    }

    #[test]
    fn header_names() {
        let h: Vec<String> = ["a", "", "a", "a_2"].iter().map(|s| s.to_string()).collect();
        assert_eq!(unique(&h), (vec!["a".into(), "column_2".into(), "a_3".into(), "a_2".into()], 2));
    }
}

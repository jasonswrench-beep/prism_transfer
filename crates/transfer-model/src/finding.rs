//! Findings: what a transfer keeps, changes or loses. The same list is the check before a transfer and the result after
//! it. Findings hold names, labels and counts, and never data values.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Kept,
    Changed,
    Lost,
}

/// What a finding is about, so the summary can count names and the window can group the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Topic {
    Names,
    Labels,
    ValueLabels,
    Missing,
    Dates,
    Text,
    Numbers,
    Levels,
    Files,
    Structure,
    Codes,
    Sources,
    Codings,
    Cases,
    Fixes,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub kind: Kind,
    pub topic: Topic,
    /// The variable, code or source it is about. `None` when it is about the whole file.
    pub subject: Option<String>,
    pub what: String,
    pub count: u64,
}

impl Finding {
    pub fn new(kind: Kind, topic: Topic, subject: Option<&str>, what: impl Into<String>, count: usize) -> Self {
        Finding { kind, topic, subject: subject.map(str::to_string), what: what.into(), count: count as u64 }
    }
    pub fn kept(topic: Topic, what: impl Into<String>, count: usize) -> Self {
        Self::new(Kind::Kept, topic, None, what, count)
    }
    pub fn changed(topic: Topic, subject: &str, what: impl Into<String>, count: usize) -> Self {
        Self::new(Kind::Changed, topic, Some(subject), what, count)
    }
    pub fn lost(topic: Topic, subject: &str, what: impl Into<String>, count: usize) -> Self {
        Self::new(Kind::Lost, topic, Some(subject), what, count)
    }
    pub fn changed_all(topic: Topic, what: impl Into<String>, count: usize) -> Self {
        Self::new(Kind::Changed, topic, None, what, count)
    }
    pub fn lost_all(topic: Topic, what: impl Into<String>, count: usize) -> Self {
        Self::new(Kind::Lost, topic, None, what, count)
    }
}

/// "1 name", "3 names".
pub fn plural(n: u64, one: &str, many: &str) -> String {
    format!("{} {}", group(n), if n == 1 { one } else { many })
}

/// 12345 as "12,345".
pub fn group(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// What follows the counts in the first line of a result: "3 names shortened. Nothing lost."
pub fn summary(findings: &[Finding]) -> String {
    let names = findings.iter().filter(|f| f.kind == Kind::Changed && f.topic == Topic::Names).count() as u64;
    let other = findings.iter().filter(|f| f.kind == Kind::Changed && f.topic != Topic::Names).count() as u64;
    let lost = findings.iter().filter(|f| f.kind == Kind::Lost).count() as u64;
    let mut s = Vec::new();
    if names > 0 {
        s.push(format!("{} changed.", plural(names, "name", "names")));
    }
    if other > 0 {
        s.push(format!("{} stored differently.", plural(other, if names > 0 { "other thing" } else { "thing" }, if names > 0 { "other things" } else { "things" })));
    }
    s.push(if lost == 0 { "Nothing lost.".into() } else { format!("{} lost.", plural(lost, "thing", "things")) });
    s.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_summary_is_one_plain_line() {
        assert_eq!(summary(&[]), "Nothing lost.");
        let f = vec![Finding::changed(Topic::Names, "a", "x", 1), Finding::changed(Topic::Names, "b", "x", 1), Finding::lost(Topic::Labels, "c", "y", 1)];
        assert_eq!(summary(&f), "2 names changed. 1 thing lost.");
        assert_eq!(group(1234567), "1,234,567");
    }
}

//! Fitting a dataset to a format. Each writer runs these steps on a copy, which leaves a dataset the format holds
//! exactly and the findings that say what the steps did. Writing the copy then changes nothing more, so the check, the
//! file and the result cannot disagree, and the file can be read back and compared with the copy.

use crate::finding::{plural, Finding, Topic};
use crate::names::NameRule;
use crate::*;
use std::collections::{BTreeSet, HashMap};

/// Something the person has to decide before the file can be written.
#[derive(Debug, Clone, PartialEq)]
pub struct Question {
    /// The name of the choice that settles it, as in a saved transfer.
    pub choice: &'static str,
    pub message: String,
}

pub struct Prep {
    pub ds: Dataset,
    pub findings: Vec<Finding>,
    pub questions: Vec<Question>,
    pub choices: Choices,
    /// The format as a person knows it: "Stata".
    pub target: &'static str,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Unit {
    Bytes,
    Chars,
}

impl Unit {
    fn len(self, s: &str) -> usize {
        if self == Unit::Bytes { s.len() } else { s.chars().count() }
    }
    fn cut(self, s: &str, max: usize) -> &str {
        if self == Unit::Bytes { text::cut_bytes(s, max) } else { text::cut_chars(s, max) }
    }
    fn word(self) -> &'static str {
        if self == Unit::Bytes { "bytes" } else { "characters" }
    }
}

/// "a, b and c", at most eight, then how many more.
pub fn series(v: &[String]) -> String {
    let n = v.len();
    if n > 8 {
        return format!("{} and {} more", v[..8].join(", "), n - 8);
    }
    match v {
        [] => String::new(),
        [a] => a.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

impl Prep {
    pub fn new(ds: &Dataset, target: &'static str, choices: Choices) -> Self {
        Prep { ds: ds.clone(), findings: ds.notes.clone(), questions: Vec::new(), choices, target }
    }

    pub fn names(&mut self, rule: &NameRule) {
        let old: Vec<String> = self.ds.columns.iter().map(|c| c.var.name.clone()).collect();
        let new = rule.fit(&old);
        let changed = old.iter().zip(&new).filter(|(a, b)| a != b).count();
        if changed > 0 && self.choices.names == NameChoice::Stop {
            self.questions.push(Question { choice: "names", message: format!("{} not fit {}. Rename them, or let Prism Transfer shorten them.", plural(changed as u64, "name does", "names do"), self.target) });
            return;
        }
        for (c, (o, n)) in self.ds.columns.iter_mut().zip(old.into_iter().zip(new)) {
            if o == n {
                continue;
            }
            let kept = if c.var.label.is_empty() {
                c.var.label = o.clone();
                ". The old name is now its label"
            } else {
                ""
            };
            self.findings.push(Finding::changed(Topic::Names, &o, format!("Name changed to {n}{kept}"), 1));
            c.var.name = n;
        }
    }

    /// Cuts labels that are too long: variable labels, then value labels.
    pub fn labels(&mut self, var_max: usize, value_max: usize, unit: Unit) {
        for c in &mut self.ds.columns {
            let v = &mut c.var;
            if unit.len(&v.label) > var_max {
                v.label = unit.cut(&v.label, var_max).trim_end().to_string();
                self.findings.push(Finding::lost(Topic::Labels, &v.name, format!("The end of the variable label: {} holds {var_max} {}", self.target, unit.word()), 1));
            }
            let mut n = 0;
            for l in v.value_labels.iter_mut().map(|l| &mut l.label).chain(v.reason_labels.values_mut()) {
                if unit.len(l) > value_max {
                    *l = unit.cut(l, value_max).trim_end().to_string();
                    n += 1;
                }
            }
            if n > 0 {
                self.findings.push(Finding::lost(Topic::ValueLabels, &v.name, format!("The end of long value labels: {} holds {value_max} {}", self.target, unit.word()), n));
            }
        }
    }

    /// Labels in formats that fill them up with spaces.
    pub fn trim_labels(&mut self) {
        let mut n = 0;
        let mut trim = |s: &mut String| {
            let k = s.trim_end().len();
            n += usize::from(k < s.len());
            s.truncate(k);
        };
        trim(&mut self.ds.label);
        for c in &mut self.ds.columns {
            trim(&mut c.var.label);
            c.var.value_labels.iter_mut().map(|l| &mut l.label).chain(c.var.reason_labels.values_mut()).for_each(&mut trim);
        }
        if n > 0 {
            self.findings.push(Finding::changed_all(Topic::Labels, format!("Spaces at the end of labels, which {} does not keep", self.target), n));
        }
    }

    pub fn file_label(&mut self, max: usize, unit: Unit) {
        if max == 0 && !self.ds.label.is_empty() {
            self.ds.label.clear();
            self.findings.push(Finding::lost_all(Topic::Labels, format!("The label of the whole file: {} has no place for it", self.target), 1));
        } else if unit.len(&self.ds.label) > max {
            self.ds.label = unit.cut(&self.ds.label, max).trim_end().to_string();
            self.findings.push(Finding::lost_all(Topic::Labels, format!("The end of the file's label: {} holds {max} {}", self.target, unit.word()), 1));
        }
    }

    /// Text past the longest a cell can hold: asks, or cuts with the person's go-ahead.
    pub fn long_text(&mut self, max: usize, unit: Unit) {
        let mut asked: Vec<String> = Vec::new();
        for c in &mut self.ds.columns {
            let ColumnData::Text(v) = &mut c.data else { continue };
            let n = v.iter().flatten().filter(|s| s.len() > max && unit.len(s) > max).count();
            if n == 0 {
                continue;
            }
            if self.choices.long_text == LongText::Stop {
                asked.push(c.var.name.clone());
                continue;
            }
            for s in v.iter_mut().flatten() {
                if unit.len(s) > max {
                    *s = unit.cut(s, max).trim_end_matches(' ').to_string();
                }
            }
            self.findings.push(Finding::lost(Topic::Text, &c.var.name, format!("The end of long text: {} holds {max} {} in a cell", self.target, unit.word()), n));
        }
        if !asked.is_empty() {
            self.questions.push(Question {
                choice: "long_text",
                message: format!("{} holds text of up to {} {}. {} longer text. Nothing is cut unless you say so.", self.target, crate::finding::group(max as u64), unit.word(), if asked.len() == 1 { format!("{} has", asked[0]) } else { format!("{} have", series(&asked)) }),
            });
        }
    }

    /// Text in formats that pad with spaces, or that cannot tell an empty text from a missing one.
    pub fn blank_text(&mut self, trims: bool) {
        for c in &mut self.ds.columns {
            let ColumnData::Text(v) = &mut c.data else { continue };
            // The words that labels and missing codes belong to follow their cells.
            let short = |s: &str| if trims { s.trim_end_matches(' ').to_string() } else { s.to_string() };
            let mut seen = std::collections::HashSet::new();
            let before = c.var.value_labels.len();
            for l in &mut c.var.value_labels {
                l.value = Scalar::Text(short(l.value.text().unwrap_or("")));
            }
            c.var.value_labels.retain(|l| l.value.text().is_some_and(|t| !t.is_empty()) && seen.insert(l.value.display()));
            if c.var.value_labels.len() < before {
                self.findings.push(Finding::lost(Topic::ValueLabels, &c.var.name, format!("Labels on empty text, or on words that differ only in spaces at the end: {} cannot tell those apart", self.target), before - c.var.value_labels.len()));
            }
            seen.clear();
            let codes = std::mem::take(&mut c.var.missing.codes);
            c.var.missing.codes = codes.iter().map(|m| short(&m.display())).filter(|t| !t.is_empty() && seen.insert(t.clone())).map(Scalar::Text).collect();
            let (mut blank, mut trimmed, mut nul) = (0, 0, 0);
            for cell in v.iter_mut() {
                let Some(s) = cell else { continue };
                if s.contains('\0') {
                    *s = s.replace('\0', "");
                    nul += 1;
                }
                if trims && s.ends_with(' ') {
                    s.truncate(s.trim_end_matches(' ').len());
                    trimmed += 1;
                }
                if s.is_empty() {
                    *cell = None;
                    blank += 1;
                }
            }
            if blank > 0 {
                self.findings.push(Finding::changed(Topic::Missing, &c.var.name, format!("Empty text and missing text are the same thing in {}", self.target), blank));
            }
            if trimmed > 0 {
                self.findings.push(Finding::changed(Topic::Text, &c.var.name, format!("Spaces at the end of text go: {} does not keep them", self.target), trimmed));
            }
            if nul > 0 {
                self.findings.push(Finding::lost(Topic::Text, &c.var.name, "Null characters inside text", nul));
            }
        }
    }

    /// Numbers a format cannot hold (infinite, or past its largest) become system missing.
    pub fn numbers(&mut self, max: f64) {
        for c in &mut self.ds.columns {
            let ColumnData::Num(v) = &mut c.data else { continue };
            let mut n = 0;
            for x in v.iter_mut() {
                if x.is_infinite() || x.abs() > max {
                    *x = f64::NAN;
                    n += 1;
                }
            }
            if n > 0 {
                self.findings.push(Finding::lost(Topic::Numbers, &c.var.name, format!("Numbers {} cannot hold (infinite or too large) become missing", self.target), n));
            }
        }
    }

    pub fn drop_levels(&mut self) {
        let n = self.ds.columns.iter_mut().filter_map(|c| c.var.level.take()).count();
        if n > 0 {
            self.findings.push(Finding::lost_all(Topic::Levels, format!("Measurement levels (nominal, ordinal, scale): {} has no place for them", self.target), n));
        }
    }

    /// Labels on dates, for formats that label plain values only.
    pub fn drop_date_labels(&mut self, codes_too: bool) {
        for c in &mut self.ds.columns {
            if !c.var.var_type.is_time() {
                continue;
            }
            let n = c.var.value_labels.len();
            c.var.value_labels.clear();
            if n > 0 {
                self.findings.push(Finding::lost(Topic::ValueLabels, &c.var.name, format!("Value labels on dates: {} does not hold them", self.target), n));
            }
            if codes_too && !c.var.missing.is_empty() {
                c.var.missing = Missing::default();
                self.findings.push(Finding::lost(Topic::Missing, &c.var.name, format!("Missing codes declared on dates: {} does not hold them", self.target), 1));
            }
        }
    }

    /// Turns labelled text into numbered codes with labels, or drops the labels, as chosen.
    pub fn text_labels(&mut self) {
        for c in &mut self.ds.columns {
            let ColumnData::Text(cells) = &c.data else { continue };
            if c.var.value_labels.is_empty() {
                continue;
            }
            let labels = std::mem::take(&mut c.var.value_labels);
            let mut code: HashMap<&str, usize> = HashMap::new();
            let mut out: Vec<ValueLabel> = Vec::new();
            for l in &labels {
                let Some(t) = l.value.text() else { continue };
                if !code.contains_key(t) {
                    code.insert(t, out.len() + 1);
                    out.push(ValueLabel { value: Scalar::Num(out.len() as f64 + 1.0), label: l.label.clone() });
                }
            }
            let known = out.len();
            let mut others: BTreeSet<&str> = cells.iter().flatten().map(String::as_str).filter(|t| !t.is_empty() && !code.contains_key(t)).collect();
            others.extend(c.var.missing.codes.iter().filter_map(Scalar::text).filter(|t| !code.contains_key(t)));
            // A few labelled words among free answers are not a coded variable: keep the answers.
            if self.choices.text_value_labels == TextLabels::Drop || others.len() > 255 {
                let why = if others.len() > 255 { ", and there are too many different answers to number" } else { "" };
                self.findings.push(Finding::lost(Topic::ValueLabels, &c.var.name, format!("Value labels on text: {} labels numbers only{why}. The text itself stays", self.target), known));
                continue;
            }
            for t in others {
                code.insert(t, out.len() + 1);
                out.push(ValueLabel { value: Scalar::Num(out.len() as f64 + 1.0), label: t.to_string() });
            }
            let nums = cells.iter().map(|t| t.as_deref().and_then(|t| code.get(t)).map_or(f64::NAN, |k| *k as f64)).collect();
            let codes = c.var.missing.codes.iter().filter_map(|m| m.text().and_then(|t| code.get(t)).map(|k| Scalar::Num(*k as f64))).collect();
            let map: Vec<String> = labels.iter().filter_map(|l| l.value.text()).map(|t| format!("\"{t}\" is {}", code[t])).collect();
            self.findings.push(Finding::changed(Topic::ValueLabels, &c.var.name, format!("Labelled text became numbered codes with the same labels ({})", series(&map)), out.len()));
            c.data = ColumnData::Num(nums);
            c.var.missing.codes = codes;
            c.var.value_labels = out;
            c.var.var_type = VarType::Number;
        }
    }

    /// Declared missing codes into Stata or SAS: each code gets a letter of its own, labelled with its meaning.
    pub fn codes_to_letters(&mut self, underscore: bool) {
        self.letters_for(underscore, |_| true);
    }

    /// The same for some variables only.
    pub fn letters_for(&mut self, underscore: bool, which: fn(&Variable) -> bool) {
        for c in self.ds.columns.iter_mut().filter(|c| which(&c.var)) {
            let v = &mut c.var;
            if v.missing.is_empty() {
                continue;
            }
            let missing = std::mem::take(&mut v.missing);
            let ColumnData::Num(x) = &mut c.data else {
                self.findings.push(Finding::lost(Topic::Missing, &v.name, format!("Missing codes declared for text: {} has none, so they are ordinary text there", self.target), missing.codes.len()));
                continue;
            };
            let mut codes: Vec<f64> = missing.codes.iter().filter_map(Scalar::num).collect();
            if let Some((lo, hi)) = missing.range {
                let mut inside: Vec<f64> = x.iter().copied().chain(v.value_labels.iter().filter_map(|l| l.value.num())).filter(|y| *y >= lo && *y <= hi).collect();
                inside.sort_by(f64::total_cmp);
                inside.dedup();
                for y in inside {
                    if !codes.contains(&y) {
                        codes.push(y);
                    }
                }
            }
            if self.choices.missing_codes == MissingChoice::Merge {
                let n = replace(x, |y| codes.contains(&y).then_some(f64::NAN)).len();
                let labels = v.value_labels.len();
                v.value_labels.retain(|l| !l.value.num().is_some_and(|y| codes.contains(&y)));
                self.findings.push(Finding::lost(Topic::Missing, &v.name, format!("Why values are missing: all {} missing codes became one missing value, as you chose", codes.len()), n.max(labels - v.value_labels.len())));
                continue;
            }
            let taken: BTreeSet<char> = c.reasons.values().copied().chain(v.reason_labels.keys().copied()).collect();
            let mut free: Vec<char> = ('a'..='z').chain(underscore.then_some('_')).filter(|l| !taken.contains(l)).collect();
            let mut map: Vec<(char, f64)> = Vec::new();
            // The letters a code had in the file it came from, first.
            for (l, y) in &v.extras.letters {
                if codes.contains(y) && free.contains(l) {
                    map.push((*l, *y));
                    free.retain(|f| f != l);
                }
            }
            let mut free = free.into_iter();
            let mut over = Vec::new();
            for y in codes {
                if map.iter().any(|(_, m)| *m == y) {
                    continue;
                }
                match free.next() {
                    Some(l) => map.push((l, y)),
                    None => over.push(y),
                }
            }
            map.sort_by_key(|m| m.0);
            let mut words = Vec::new();
            for (l, y) in &map {
                let label = v.value_labels.iter().find(|k| k.value.num() == Some(*y)).map(|k| k.label.clone());
                words.push(match &label {
                    Some(m) => format!("{} ({m}) is .{l}", fmt_num(*y)),
                    None => format!("{} is .{l}", fmt_num(*y)),
                });
                v.reason_labels.insert(*l, label.unwrap_or_else(|| fmt_num(*y)));
            }
            v.value_labels.retain(|k| !k.value.num().is_some_and(|y| map.iter().any(|m| m.1 == y) || over.contains(&y)));
            let letter: HashMap<u64, Option<char>> = map.iter().map(|(l, y)| ((y + 0.0).to_bits(), Some(*l))).chain(over.iter().map(|y| ((y + 0.0).to_bits(), None))).collect();
            let mut lost = 0;
            for (r, y) in x.iter_mut().enumerate() {
                if let Some(l) = letter.get(&(*y + 0.0).to_bits()) {
                    *y = f64::NAN;
                    match l {
                        Some(l) => {
                            c.reasons.insert(r as u32, *l);
                        }
                        None => lost += 1,
                    }
                }
            }
            if !map.is_empty() {
                self.findings.push(Finding::changed(Topic::Missing, &v.name, format!("Missing codes kept apart as {} missing values: {}", self.target, series(&words)), map.len()));
            } else if over.is_empty() {
                self.findings.push(Finding::lost(Topic::Missing, &v.name, format!("A declared range of missing values that no case uses: {} has no ranges", self.target), 1));
            }
            if !over.is_empty() {
                self.findings.push(Finding::lost(Topic::Missing, &v.name, format!("Which of {} more missing codes a case had: {} keeps {} apart. Those cases are missing", over.len(), self.target, if underscore { 27 } else { 26 }), lost));
            }
            v.extras.letters = map;
        }
    }

    /// Stata or SAS missing letters into a format with declared codes: each letter gets a number of its own that the
    /// variable does not use, from -99 down, with its label. `spss` limits what can be declared: three codes, or a
    /// range and one code. More letters than three are given numbers side by side and declared as one range.
    pub fn letters_to_codes(&mut self, spss: bool) {
        for c in &mut self.ds.columns {
            let letters: Vec<char> = c.reasons.values().copied().chain(c.var.reason_labels.keys().copied()).collect::<BTreeSet<_>>().into_iter().collect();
            if letters.is_empty() {
                continue;
            }
            let v = &mut c.var;
            let ColumnData::Num(x) = &mut c.data else {
                c.reasons.clear();
                v.reason_labels.clear();
                continue;
            };
            let have = v.missing.codes.len();
            let single = !spss || (v.missing.range.is_none() && have + letters.len() <= 3);
            let block = !single && v.missing.range.is_none() && have <= 1;
            if self.choices.missing_codes == MissingChoice::Merge || !(single || block) {
                let why = if self.choices.missing_codes == MissingChoice::Merge { "as you chose".to_string() } else { format!("{} cannot declare that many", self.target) };
                self.findings.push(Finding::lost(Topic::Missing, &v.name, format!("Why values are missing ({}): {why}. Those cases are missing", series(&letters.iter().map(|l| format!(".{l}")).collect::<Vec<_>>())), c.reasons.len()));
                c.reasons.clear();
                v.reason_labels.clear();
                continue;
            }
            let used: std::collections::HashSet<u64> =
                x.iter().copied().chain(v.value_labels.iter().filter_map(|l| l.value.num())).chain(v.missing.codes.iter().filter_map(Scalar::num)).map(|y| (y + 0.0).to_bits()).collect();
            // Dates count up from the first day of the Gregorian calendar, so a code is still a date to every program.
            let (start, step) = match v.var_type {
                VarType::Date => (1.0 - dates::SPSS_DAYS, 1.0),
                VarType::DateTime => ((1.0 - dates::SPSS_DAYS) * dates::DAY, dates::DAY),
                _ => (-99.0, -1.0),
            };
            // A number inside a range already declared missing is as good as any other.
            let free = |y: f64| !used.contains(&y.to_bits());
            let mut nums = Vec::new();
            if single {
                let mut y = start;
                while nums.len() < letters.len() {
                    if free(y) {
                        nums.push(y);
                    }
                    y += step;
                }
            } else {
                // The range must hold no value of the variable, whole or not.
                let mut vals: Vec<f64> = used.iter().map(|b| f64::from_bits(*b)).filter(|y| !y.is_nan()).collect();
                vals.sort_by(f64::total_cmp);
                let mut first = start;
                loop {
                    let last = first + step * (letters.len() - 1) as f64;
                    let (lo, hi) = (first.min(last), first.max(last));
                    let i = vals.partition_point(|y| *y < lo);
                    match vals.get(i) {
                        Some(y) if *y <= hi => first = if step < 0.0 { y.ceil() - 1.0 } else { first + step },
                        _ => {
                            nums = (0..letters.len()).map(|k| first + step * k as f64).collect();
                            v.missing.range = Some((lo, hi));
                            break;
                        }
                    }
                }
            }
            let mut words = Vec::new();
            for (l, y) in letters.iter().zip(&nums) {
                let label = v.reason_labels.get(l).cloned().unwrap_or_else(|| format!("Missing (.{l})"));
                words.push(format!(".{l} is {}", dates::show(v.var_type, *y)));
                if !v.missing.declares(*y) {
                    v.missing.codes.push(Scalar::Num(*y));
                }
                v.value_labels.push(ValueLabel { value: Scalar::Num(*y), label });
            }
            for (r, l) in std::mem::take(&mut c.reasons) {
                x[r as usize] = nums[letters.binary_search(&l).expect("collected above")];
            }
            v.reason_labels.clear();
            self.findings.push(Finding::changed(Topic::Missing, &v.name, format!("Missing reasons became declared missing codes with labels: {}", series(&words)), letters.len()));
        }
    }

    /// Declared codes on dates, where a date cannot be declared missing: those cells become empty, because a stand-in
    /// date must not pass for a real one.
    pub fn empty_date_codes(&mut self) {
        for c in self.ds.columns.iter_mut().filter(|c| c.var.var_type.is_time() && !c.var.missing.is_empty()) {
            let m = std::mem::take(&mut c.var.missing);
            let ColumnData::Num(x) = &mut c.data else { continue };
            let n = replace(x, |y| m.declares(y).then_some(f64::NAN)).len();
            c.var.value_labels.retain(|l| !l.value.num().is_some_and(|y| m.declares(y)));
            self.findings.push(Finding::lost(Topic::Missing, &c.var.name, format!("Why dates are missing: {} cannot mark a date as a missing code, so those cells are empty", self.target), n.max(1)));
        }
    }

    /// Times into a format that keeps thousandths of a second.
    pub fn milliseconds(&mut self) {
        for c in self.ds.columns.iter_mut().filter(|c| matches!(c.var.var_type, VarType::DateTime | VarType::Time)) {
            let ColumnData::Num(x) = &mut c.data else { continue };
            let n = x.iter().filter(|y| !y.is_nan() && (*y * 1000.0 - (*y * 1000.0).round()).abs() > 0.02).count();
            x.iter_mut().for_each(|y| *y = (*y * 1000.0).round() / 1000.0);
            if n > 0 {
                self.findings.push(Finding::lost(Topic::Dates, &c.var.name, "Parts of a second finer than a thousandth", n));
            }
        }
    }

    /// Missing letters into a format with only empty cells.
    pub fn drop_letters(&mut self) {
        for c in &mut self.ds.columns {
            let n = c.reasons.len();
            let labels = c.var.reason_labels.len();
            c.reasons.clear();
            c.var.reason_labels.clear();
            if n + labels > 0 {
                self.findings.push(Finding::lost(Topic::Missing, &c.var.name, format!("Why values are missing (letters such as .a): {} has only empty cells", self.target), n.max(labels)));
            }
        }
    }

    /// Dates into a format with none: ISO text.
    pub fn dates_to_text(&mut self, which: fn(&Column) -> bool) {
        for c in &mut self.ds.columns {
            if !c.var.var_type.is_time() || !which(c) {
                continue;
            }
            let ColumnData::Num(x) = &c.data else { continue };
            c.data = ColumnData::Text(x.iter().map(|y| (!y.is_nan()).then(|| dates::show(c.var.var_type, *y))).collect());
            let example = match c.var.var_type {
                VarType::Date => "2026-12-21",
                VarType::DateTime => "2026-12-21T09:30:00",
                _ => "09:30:00",
            };
            self.findings.push(Finding::changed(Topic::Dates, &c.var.name, format!("Dates and times became text such as {example}: {} has no dates", self.target), 1));
            // Labels and codes stay with the text they belong to.
            let t = c.var.var_type;
            let word = |s: &mut Scalar| *s = Scalar::Text(s.num().map_or_else(String::new, |y| dates::show(t, y)));
            c.var.value_labels.iter_mut().for_each(|l| word(&mut l.value));
            c.var.missing.codes.iter_mut().for_each(word);
            c.var.missing.range = None;
            c.var.var_type = VarType::Text;
            c.var.extras = Extras::default();
        }
    }

    /// What only the source format has a place for.
    pub fn list_extras(&mut self, keep_stata: bool) {
        if keep_stata {
            return;
        }
        for c in &self.ds.columns {
            if let Some(f) = c.var.extras.stata_format.as_deref().filter(|f| c.var.var_type == VarType::Number && f.trim_start_matches(['%', '-']).starts_with('t')) {
                self.findings.push(Finding::changed(Topic::Dates, &c.var.name, format!("Stata dates by week, month, quarter, half year, year or business calendar ({f}) stay as Stata's own numbers"), 1));
            }
        }
        let n = std::mem::take(&mut self.ds.stata_chars).len() + self.ds.columns.iter_mut().map(|c| std::mem::take(&mut c.var.extras.stata_chars).len()).sum::<usize>();
        if n > 0 {
            self.findings.push(Finding::lost_all(Topic::Other, format!("Stata notes and characteristics: {} has no place for them", self.target), n));
        }
    }

    pub fn too_wide(&self, max: usize) -> Result<()> {
        if self.ds.columns.len() > max {
            return Err(Error::unsupported(format!("{} holds at most {} variables, and this file has {}. Drop some under More options, or choose another format.", self.target, finding::group(max as u64), finding::group(self.ds.columns.len() as u64))));
        }
        Ok(())
    }

    /// Ends the preparation for writing: an open question stops it.
    pub fn ready(self) -> Result<(Dataset, Vec<Finding>)> {
        if let Some(q) = self.questions.first() {
            return Err(Error::new(ErrorKind::Needs(q.choice), q.message.clone()));
        }
        Ok((self.ds, self.findings))
    }
}

fn replace(x: &mut [f64], f: impl Fn(f64) -> Option<f64>) -> Vec<usize> {
    let mut hit = Vec::new();
    for (r, y) in x.iter_mut().enumerate() {
        if let Some(new) = f(*y) {
            *y = new;
            hit.push(r);
        }
    }
    hit
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labelled(vals: Vec<f64>, codes: &[(f64, &str)]) -> Dataset {
        let mut c = Column::num("q1", vals);
        for (x, l) in codes {
            c.var.missing.codes.push(Scalar::Num(*x));
            c.var.value_labels.push(ValueLabel { value: Scalar::Num(*x), label: l.to_string() });
        }
        Dataset::new("t", vec![c])
    }

    #[test]
    fn refused_and_do_not_know_stay_apart() {
        let ds = labelled(vec![1.0, -99.0, -98.0, f64::NAN], &[(-99.0, "Refused"), (-98.0, "Don't know")]);
        let mut p = Prep::new(&ds, "Stata", Choices::default());
        p.codes_to_letters(false);
        let c = &p.ds.columns[0];
        assert_eq!(c.reasons, Reasons::from([(1, 'a'), (2, 'b')]));
        assert_eq!(c.var.reason_labels[&'a'], "Refused");
        assert!(c.var.value_labels.is_empty() && c.var.missing.is_empty());
        assert_eq!(p.findings.len(), 1);
        // And back: a new number for each letter.
        let mut back = Prep::new(&p.ds, "SPSS", Choices::default());
        back.letters_to_codes(true);
        let c = &back.ds.columns[0];
        assert_eq!(c.var.missing.codes, vec![Scalar::Num(-99.0), Scalar::Num(-100.0)]);
        assert_eq!(c.var.label_of(&Scalar::Num(-100.0)), Some("Don't know"));
        assert_eq!(c.nums().unwrap()[..3], [1.0, -99.0, -100.0]);
    }

    #[test]
    fn many_letters_become_one_range_that_holds_no_data() {
        let mut c = Column::num("q1", vec![f64::NAN; 28]);
        for (r, l) in ('a'..='z').enumerate() {
            c.reasons.insert(r as u32, l);
        }
        if let ColumnData::Num(v) = &mut c.data {
            v[26] = -110.5;
            v[27] = -99.0;
        }
        let ds = Dataset::new("t", vec![c]);
        let mut p = Prep::new(&ds, "SPSS", Choices::default());
        p.letters_to_codes(true);
        let c = &p.ds.columns[0];
        let (lo, hi) = c.var.missing.range.unwrap();
        assert_eq!((lo, hi), (-136.0, -111.0));
        let v = c.nums().unwrap();
        assert!(v[..26].iter().all(|x| c.var.missing.declares(*x)));
        assert!(!c.var.missing.declares(v[26]) && !c.var.missing.declares(v[27]));
        assert_eq!(v[..26].iter().map(|x| x.to_bits()).collect::<BTreeSet<_>>().len(), 26);
    }

    #[test]
    fn a_range_gives_each_value_its_letter() {
        let mut ds = labelled(vec![1.0, -9.0, -8.0, -9.0], &[]);
        ds.columns[0].var.missing.range = Some((f64::NEG_INFINITY, -1.0));
        let mut p = Prep::new(&ds, "Stata", Choices::default());
        p.codes_to_letters(false);
        assert_eq!(p.ds.columns[0].reasons, Reasons::from([(1, 'a'), (2, 'b'), (3, 'a')]));
    }

    #[test]
    fn labelled_text_becomes_codes() {
        let mut c = Column::text("sex", vec![Some("m".into()), Some("f".into()), Some("x".into()), None]);
        for (v, l) in [("f", "Female"), ("m", "Male")] {
            c.var.value_labels.push(ValueLabel { value: Scalar::Text(v.into()), label: l.into() });
        }
        let ds = Dataset::new("t", vec![c]);
        let mut p = Prep::new(&ds, "Stata", Choices::default());
        p.text_labels();
        let c = &p.ds.columns[0];
        assert_eq!(c.nums().unwrap()[..3], [2.0, 1.0, 3.0]);
        assert_eq!(c.var.label_of(&Scalar::Num(3.0)), Some("x"));
        let mut p = Prep::new(&ds, "Stata", Choices { text_value_labels: TextLabels::Drop, ..Default::default() });
        p.text_labels();
        assert!(p.ds.columns[0].is_text());
        assert_eq!(p.findings[0].kind, Kind::Lost);
    }

    #[test]
    fn long_text_asks_first() {
        let ds = Dataset::new("t", vec![Column::text("c", vec![Some("\u{e9}".repeat(10))])]);
        let mut p = Prep::new(&ds, "X", Choices::default());
        p.long_text(5, Unit::Bytes);
        assert_eq!(p.questions.len(), 1);
        assert!(matches!(p.ready().unwrap_err().kind, ErrorKind::Needs("long_text")));
        let mut p = Prep::new(&ds, "X", Choices { long_text: LongText::Cut, ..Default::default() });
        p.long_text(5, Unit::Bytes);
        assert_eq!(p.ds.columns[0].texts().unwrap()[0].as_deref(), Some("\u{e9}\u{e9}"));
    }
}

//! The check and the transfer. Both run the same preparation, so what the window says before is what it says after.

use crate::open::{file_name, stem, Opened};
use crate::{guarded, Format, Selection};
use std::io::Write;
use std::path::{Path, PathBuf};
use transfer_formats::*;
use transfer_model::compare::{diff, Exact};
use transfer_model::finding::{plural, summary};
use transfer_model::prep::{Prep, Question};
use transfer_model::*;

#[derive(Debug, Clone)]
pub struct Target {
    pub format: Format,
    pub write: WriteOptions,
    pub overwrite: bool,
}

impl Target {
    pub fn new(format: Format) -> Self {
        Target { format, write: WriteOptions::default(), overwrite: false }
    }
}

#[derive(Debug, Clone)]
pub struct Checked {
    pub cases: usize,
    pub variables: usize,
    pub findings: Vec<Finding>,
    /// What the person has to decide first.
    pub questions: Vec<Question>,
}

#[derive(Debug, Clone)]
pub struct Done {
    pub path: PathBuf,
    /// Files written beside the new one.
    pub beside: Vec<PathBuf>,
    pub cases: usize,
    pub variables: usize,
    pub findings: Vec<Finding>,
}

/// "412 cases and 86 variables transferred. 3 names changed. Nothing lost."
pub fn sentence(cases: usize, variables: usize, findings: &[Finding], done: bool) -> String {
    format!("{} and {} {}. {}", plural(cases as u64, "case", "cases"), plural(variables as u64, "variable", "variables"), if done { "transferred" } else { "to transfer" }, summary(findings))
}

/// 0 nothing lost or changed, 1 something changed, 2 something lost.
pub fn exit_code(findings: &[Finding]) -> i32 {
    match findings.iter().map(|f| f.kind).max() {
        Some(Kind::Lost) => 2,
        Some(Kind::Changed) => 1,
        _ => 0,
    }
}

fn prepare(ds: &Dataset, t: &Target) -> Result<Prep> {
    let o = &t.write;
    if ds.columns.is_empty() {
        return Err(Error::unsupported("This file has no variables, so there is nothing to transfer."));
    }
    let wide = |p: &Prep, max| p.too_wide(max);
    let p = match t.format {
        Format::Spss => spss::prepare(ds, o),
        Format::Stata => stata::prepare(ds, o),
        Format::Sas => sas::prepare_xpt(ds, o),
        Format::R => rds::prepare(ds, o),
        Format::Pstat => pstat::prepare(ds, o),
        Format::Excel => excel::prepare(ds, o),
        Format::Csv => csv::prepare(ds, o),
        Format::Sas7bdat | Format::Jasp => return Err(Error::unsupported(format!("Prism Transfer reads {} files and does not write them. Choose another format.", t.format.name()))),
    };
    match t.format {
        Format::Stata => wide(&p, 120_000)?,
        Format::Excel => {
            wide(&p, 16_384)?;
            if ds.n_rows > 1_048_575 {
                return Err(Error::unsupported("An Excel sheet holds at most 1,048,575 cases, and this file has more. Choose CSV instead."));
            }
        }
        Format::Sas => wide(&p, if o.xpt_version == 5 { 9_999 } else { 32_767 })?,
        _ => {}
    }
    Ok(p)
}

const WRITER: &str = "The new file could not be made, because of a fault in Prism Transfer. Nothing was written and your file is unchanged.";

pub fn check(src: &Opened, sel: &Selection, t: &Target) -> Result<Checked> {
    guarded(WRITER, || {
        let p = prepare(&sel.apply(&src.data)?, t)?;
        Ok(Checked { cases: p.ds.n_rows, variables: p.ds.columns.len(), findings: p.findings, questions: p.questions })
    })
}

/// The files a transfer would replace.
pub fn in_the_way(out: &Path, t: &Target) -> Vec<PathBuf> {
    let mut v = vec![out.to_path_buf()];
    let s = stem(out);
    match t.format {
        // One left from before would give the new file the wrong labels.
        Format::Csv => v.push(out.with_file_name(format!("{s}-labels.csv"))),
        Format::Sas if t.write.labels_file => v.push(out.with_file_name(format!("{s}-formats.sas"))),
        _ => {}
    }
    v.retain(|p| p.exists());
    v
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

pub fn transfer(src: &Opened, sel: &Selection, t: &Target, out: &Path) -> Result<Done> {
    let dir = out.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    if !dir.is_dir() {
        return Err(Error::settings(format!("The folder {} is not there. Choose another folder.", dir.display())));
    }
    if out.file_name().is_none() || out.is_dir() {
        return Err(Error::settings("Give the new file a name."));
    }
    if std::iter::once(&src.path).chain(&src.companions).any(|p| same_file(p, out)) {
        return Err(Error::settings("The new file cannot take the place of the file it is made from. Choose another name or folder."));
    }
    let mut t = t.clone();
    t.write.stem = stem(out);
    t.write.stamp = src.stamp;
    let busy = in_the_way(out, &t);
    if let Some(p) = busy.iter().find(|p| std::iter::once(&src.path).chain(&src.companions).any(|s| same_file(s, p))) {
        return Err(Error::settings(format!("The labels file {} belongs to the file you opened. Choose another name or folder for the new file.", file_name(p))));
    }
    if !busy.is_empty() && !t.overwrite {
        return Err(Error::settings(format!("{} already there. Choose another name, or agree to replace it.", if busy.len() == 1 { format!("{} is", file_name(&busy[0])) } else { format!("{} and {} are", file_name(&busy[0]), file_name(&busy[1])) })));
    }
    let o = &t.write;
    let (ds, findings, output) = guarded(WRITER, || {
        let chosen = sel.apply(&src.data)?;
        let (ds, findings) = prepare(&chosen, &t)?.ready()?;
        let main = match t.format {
            Format::Spss => spss::write(&ds, o)?,
            Format::Stata => stata::write(&ds, &chosen, o)?,
            Format::R => rds::write(&ds, o)?,
            Format::Pstat => pstat::write(&ds, &file_name(&src.path), &findings, o)?,
            Format::Excel => excel::write(&ds, o)?,
            Format::Sas => {
                let w = sas::write_xpt(&ds, o)?;
                return Ok((ds, findings, w));
            }
            Format::Csv => {
                let w = csv::write(&ds, o)?;
                return Ok((ds, findings, w));
            }
            Format::Sas7bdat | Format::Jasp => unreachable!("refused by prepare"),
        };
        Ok((ds, findings, Output { main, beside: Vec::new() }))
    })?;
    o.ctl.check()?;
    // Each file is written under a passing name in the same folder. Only when all are sound do they take their names.
    let temp = |bytes: &[u8]| -> Result<tempfile::NamedTempFile> {
        let io = |e| Error::io(&format!("The new file could not be written in {}", dir.display()), e);
        let mut f = tempfile::Builder::new().prefix(".prism-transfer-").suffix(".tmp").tempfile_in(dir).map_err(io)?;
        f.write_all(bytes).and_then(|()| f.as_file().sync_all()).map_err(io)?;
        Ok(f)
    };
    let main = temp(&output.main)?;
    let mut others = Vec::new();
    for (name, bytes) in &output.beside {
        others.push((temp(bytes)?, dir.join(name)));
    }
    let wrong = read_back(&ds, main.path(), &t)?;
    if !wrong.is_empty() {
        return Err(Error::new(ErrorKind::Io, format!("The transfer failed and no file was kept. The new file was read back and did not match: {}. Your file is unchanged. Please report this.", wrong.join("; "))));
    }
    o.ctl.check()?;
    let place = |f: tempfile::NamedTempFile, to: &Path| -> Result<()> {
        // A virus scanner may hold a new file for a moment, so a refusal is tried again before it is believed.
        let mut f = f;
        for wait in [20, 50, 100, 200, 400, 800, 0] {
            let r = if t.overwrite { f.persist(to) } else { f.persist_noclobber(to) };
            match r {
                Ok(_) => return Ok(()),
                Err(e) if wait > 0 && e.error.kind() == std::io::ErrorKind::PermissionDenied => {
                    f = e.file;
                    std::thread::sleep(std::time::Duration::from_millis(wait));
                }
                Err(e) => return Err(Error::io(&format!("{} could not be written", file_name(to)), e.error)),
            }
        }
        unreachable!("the last try returns")
    };
    let mut beside = Vec::new();
    for (f, to) in others {
        place(f, &to)?;
        beside.push(to);
    }
    if let Err(e) = place(main, out) {
        // The files beside it are of no use alone.
        if !t.overwrite {
            for p in &beside {
                drop(std::fs::remove_file(p));
            }
        }
        return Err(e);
    }
    // The person agreed to replace these, and the new file has nothing to put in their place.
    for p in busy.iter().filter(|p| *p != out && !beside.contains(p)) {
        drop(std::fs::remove_file(p));
    }
    Ok(Done { path: out.into(), beside, cases: ds.n_rows, variables: ds.columns.len(), findings })
}

/// Reads the new file from the disk and compares it with what was meant.
fn read_back(ds: &Dataset, path: &Path, t: &Target) -> Result<Vec<String>> {
    let b = std::fs::read(path).map_err(|e| Error::io("The new file could not be read back", e))?;
    let r = ReadOptions { raw: true, ctl: t.write.ctl.clone(), ..Default::default() };
    let all = Exact { dictionary: true, levels: true };
    let values = Exact { dictionary: false, levels: false };
    guarded("The new file could not be read back, so it was not kept. Your file is unchanged. Please report this.", || {
        Ok(match t.format {
            Format::Spss => diff(ds, &spss::read(&b, &r)?, all),
            Format::Stata => diff(ds, &stata::read(&b, &r)?, all),
            Format::R => diff(ds, &rds::read(&b, &r)?, all),
            Format::Pstat => diff(ds, &pstat::read(&b, &r)?, all),
            Format::Excel => diff(ds, &excel::read(&b, &r)?, all),
            Format::Sas => diff(ds, &sas::read_xpt(&b, &r)?, values),
            Format::Csv => csv::verify(ds, &b, &t.write)?,
            Format::Sas7bdat | Format::Jasp => Vec::new(),
        })
    })
}

/// The details as a text file: names, labels and counts, never data values.
pub fn report(src: &Opened, t: &Target, cases: usize, variables: usize, findings: &[Finding], done: Option<&Done>) -> String {
    let mut s = String::from("Prism Transfer\r\n\r\n");
    s.push_str(&format!("From: {} ({})\r\n", file_name(&src.path), src.format.noun()));
    match done {
        Some(d) => s.push_str(&format!("To: {} ({})\r\n", file_name(&d.path), t.format.name())),
        None => s.push_str(&format!("To: {}. This is the check; nothing has been written.\r\n", t.format.name())),
    }
    for p in done.iter().flat_map(|d| &d.beside) {
        s.push_str(&format!("Beside it: {}\r\n", file_name(p)));
    }
    s.push_str(&format!("\r\n{}\r\n", sentence(cases, variables, findings, done.is_some())));
    s.push_str(&list(findings).replace('\n', "\r\n"));
    s
}

/// The findings as plain lines under "Lost", "Changed" and "Good to know".
pub fn list(findings: &[Finding]) -> String {
    let mut s = String::new();
    for (kind, head) in [(Kind::Lost, "Lost"), (Kind::Changed, "Changed"), (Kind::Kept, "Good to know")] {
        let of: Vec<&Finding> = findings.iter().filter(|f| f.kind == kind).collect();
        if of.is_empty() {
            continue;
        }
        s.push_str(&format!("\n{head}\n"));
        for f in of {
            let n = if f.count > 1 { format!(" ({})", finding::group(f.count)) } else { String::new() };
            s.push_str(&match &f.subject {
                Some(v) => format!("  {v}: {}{n}\n", f.what),
                None => format!("  {}{n}\n", f.what),
            });
        }
    }
    s
}

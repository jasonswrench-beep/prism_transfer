//! Opening a file: recognising it, reading it whole within the stated limits, and using the files that belong to it.

use crate::{detect::detect, guarded, Format};
use std::path::{Path, PathBuf};
use transfer_formats::*;
use transfer_model::*;
use transfer_qda::{codebook::Columns, transcript, Codebook, Project};

#[derive(Debug, Clone)]
pub struct Opened {
    pub path: PathBuf,
    pub format: Format,
    /// The cases and variables: the file's own, or one row per case of a project, or one row per code of a codebook.
    pub data: Dataset,
    pub project: Option<Project>,
    pub codebook: Option<Codebook>,
    /// The other transcripts of a project made from several.
    pub others: Vec<PathBuf>,
    /// The sheets of a workbook or the datasets of a transport file, when there are several.
    pub sheets: Vec<String>,
    pub sheet: Option<String>,
    /// Files beside this one whose labels were used.
    pub companions: Vec<PathBuf>,
    /// When the file was last changed, in seconds since 1970.
    pub stamp: f64,
}

impl Opened {
    pub fn of(path: &Path, format: Format, data: Dataset) -> Self {
        Opened { path: path.into(), format, data, project: None, codebook: None, others: Vec::new(), sheets: Vec::new(), sheet: None, companions: Vec::new(), stamp: 0.0 }
    }

    /// The formats this file can become.
    pub fn targets(&self) -> Vec<Format> {
        let book = || matches!(self.format, Format::Excel | Format::Csv) && Columns::guess(&self.data).code.is_some();
        Format::ALL.iter().copied().filter(|t| self.format.goes_to(*t) && (*t != Format::Qdc || self.codebook.is_some() || book())).collect()
    }

    /// What the file holds: "412 cases and 86 variables", or "3 documents, 12 codes and 40 codings".
    pub fn size(&self) -> String {
        match (&self.project, &self.codebook) {
            (Some(p), _) => p.size(),
            (_, Some(c)) => c.size(),
            _ => table_size(&self.data),
        }
    }

    /// Every file the new one is made from.
    pub fn sources(&self) -> impl Iterator<Item = &PathBuf> {
        std::iter::once(&self.path).chain(&self.others).chain(&self.companions)
    }
}

pub fn table_size(d: &Dataset) -> String {
    use transfer_model::finding::plural;
    format!("{} and {}", plural(d.n_rows as u64, "case", "cases"), plural(d.columns.len() as u64, "variable", "variables"))
}

pub(crate) fn stamp(path: &Path) -> f64 {
    std::fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0.0, |d| d.as_secs() as f64)
}

fn talk(path: &Path, b: &[u8], o: &ReadOptions) -> Result<transcript::Transcript> {
    use transcript::Kind;
    let head = String::from_utf8_lossy(&b[..b.len().min(2000)]).into_owned();
    let kind = if b.starts_with(b"PK") {
        Kind::Word
    } else if head.trim_start_matches('\u{feff}').starts_with("WEBVTT") || head.lines().filter(|l| !l.trim().is_empty()).take(3).any(|l| l.contains("-->")) {
        Kind::Captions
    } else {
        Kind::Text
    };
    transcript::read(b, kind, &stem(path), o.encoding.as_deref())
}

const DAMAGED: &str = "This file is damaged in a way this program cannot read past. Ask for a new copy, or save it again in the program that made it.";

/// Opens one file, or several transcripts as one project.
pub fn open_all(paths: &[PathBuf], forced: Option<Format>, o: &ReadOptions) -> Result<Opened> {
    let [first, rest @ ..] = paths else { return Err(Error::settings("Choose a file first.")) };
    if rest.is_empty() {
        return open(first, forced, o);
    }
    let mut list = Vec::new();
    for p in paths {
        o.ctl.check()?;
        let b = load(p)?;
        let f = match forced {
            Some(f) => f,
            // Among transcripts, a text file is one too.
            None => match detect(&b, &file_name(p))? {
                Format::Csv if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("txt")) => Format::Transcript,
                f => f,
            },
        };
        if f != Format::Transcript {
            return Err(Error::unsupported(format!("Several files can be opened together only when all are transcripts, and {} is not. To convert many files the same way, use Folder under More options.", file_name(p))));
        }
        list.push(guarded(DAMAGED, || talk(p, &b, o)).map_err(|e| Error::new(e.kind, format!("{}: {}", file_name(p), e.message)))?);
    }
    let mut out = Opened::of(first, Format::Transcript, Dataset::default());
    out.project = Some(transcript::project(&list, &format!("{} and {} more", stem(first), rest.len())));
    out.others = rest.to_vec();
    out.stamp = stamp(first);
    Ok(out)
}

pub fn load(path: &Path) -> Result<Vec<u8>> {
    let what = format!("{} could not be opened", file_name(path));
    let meta = std::fs::metadata(path).map_err(|e| Error::io(&what, e))?;
    if meta.is_dir() {
        return Err(Error::unsupported("This is a folder. To convert every file in it, use Folder under More options."));
    }
    if meta.len() > limits::FILE {
        return Err(Error::too_large("This file is larger than 2 GB, more than this release can work with. Split it into smaller files first."));
    }
    std::fs::read(path).map_err(|e| Error::io(&what, e))
}

pub fn file_name(p: &Path) -> String {
    p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned())
}

pub fn stem(p: &Path) -> String {
    p.file_stem().map_or_else(|| "data".into(), |n| n.to_string_lossy().into_owned())
}

/// A file beside this one, by name, whatever the case of its ending.
fn beside(path: &Path, name: &str) -> Option<PathBuf> {
    let p = path.with_file_name(name);
    p.is_file().then_some(p)
}

/// The catalog that belongs to a SAS file, if one is beside it.
pub fn catalog_for(path: &Path) -> Option<PathBuf> {
    beside(path, &format!("{}.sas7bcat", stem(path))).or_else(|| beside(path, "formats.sas7bcat"))
}

/// The labels file that belongs to a CSV file.
pub fn labels_for(path: &Path) -> Option<PathBuf> {
    beside(path, &format!("{}-labels.csv", stem(path)))
}

/// The SAS labels program that belongs to a file, if one is beside it.
pub fn program_for(path: &Path) -> Option<PathBuf> {
    beside(path, &format!("{}-formats.sas", stem(path)))
}

pub fn open(path: &Path, forced: Option<Format>, o: &ReadOptions) -> Result<Opened> {
    let b = load(path)?;
    let format = match forced {
        Some(f) => f,
        None => detect(&b, &file_name(path))?,
    };
    let mut out = Opened::of(path, format, Dataset::default());
    out.stamp = stamp(path);
    guarded(DAMAGED, || {
        out.sheets = match format {
            Format::Excel => excel::sheets(&b)?.into_iter().filter(|s| s != "Labels").collect(),
            Format::Sas => sas::members_of(&b)?,
            _ => Vec::new(),
        };
        out.data = match format {
            Format::Spss => spss::read(&b, o)?,
            Format::Stata => stata::read(&b, o)?,
            Format::Sas => sas::read_xpt(&b, o)?,
            Format::R => rds::read(&b, o)?,
            Format::Pstat => pstat::read(&b, o)?,
            Format::Jasp => jasp::read(&b, o)?,
            Format::Excel => excel::read(&b, o)?,
            Format::Sas7bdat => {
                let cat = catalog_for(path).filter(|_| !o.no_catalog);
                let bytes = cat.as_deref().map(load).transpose()?;
                out.companions.extend(cat);
                sas::read(&b, bytes.as_deref(), o)?
            }
            Format::Csv => {
                let labels = labels_for(path).filter(|_| !o.raw).and_then(|p| Some((csv::label_file(&load(&p).ok()?)?, p)));
                let ds = csv::read_with(&b, o, labels.as_ref().map(|l| l.0.as_slice()))?;
                out.companions.extend(labels.map(|l| l.1));
                ds
            }
            Format::Qdpx => {
                let mut p = Project::read(&b)?;
                p.folder = transfer_qda::project::whole(path).ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default();
                // A project with no cases and no documents has no rows, and can still be copied.
                let d = transfer_qda::cases::table(&p, &stem(path)).unwrap_or_default();
                out.project = Some(p);
                d
            }
            Format::Qdc => {
                let c = Codebook::read(&b)?;
                let d = c.table(&stem(path));
                out.codebook = Some(c);
                d
            }
            Format::Transcript => {
                out.project = Some(transcript::project(&[talk(path, &b, o)?], &stem(path)));
                Dataset::default()
            }
        };
        Ok(())
    })?;
    if out.sheets.len() > 1 {
        out.sheet = o.sheet.clone().or_else(|| out.sheets.first().cloned());
    } else {
        out.sheets.clear();
    }
    for p in &out.companions {
        out.data.notes.push(Finding::kept(Topic::Labels, format!("Labels taken from {}, found beside the file", file_name(p)), 1));
    }
    Ok(out)
}

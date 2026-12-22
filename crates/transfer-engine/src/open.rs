//! Opening a file: recognising it, reading it whole within the stated limits, and using the files that belong to it.

use crate::{detect::detect, guarded, Format};
use std::path::{Path, PathBuf};
use transfer_formats::*;
use transfer_model::*;

#[derive(Debug, Clone)]
pub struct Opened {
    pub path: PathBuf,
    pub format: Format,
    pub data: Dataset,
    /// The sheets of a workbook or the datasets of a transport file, when there are several.
    pub sheets: Vec<String>,
    pub sheet: Option<String>,
    /// Files beside this one whose labels were used.
    pub companions: Vec<PathBuf>,
    /// When the file was last changed, in seconds since 1970.
    pub stamp: f64,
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

pub fn open(path: &Path, forced: Option<Format>, o: &ReadOptions) -> Result<Opened> {
    let b = load(path)?;
    let format = match forced {
        Some(f) => f,
        None => detect(&b, &file_name(path))?,
    };
    let stamp = std::fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0.0, |d| d.as_secs() as f64);
    let mut out = Opened { path: path.into(), format, data: Dataset::default(), sheets: Vec::new(), sheet: None, companions: Vec::new(), stamp };
    let damaged = "This file is damaged in a way this program cannot read past. Ask for a new copy, or save it again in the program that made it.";
    guarded(damaged, || {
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

//! Saved transfers: small TOML files ending in `.prismtransfer`. They hold settings only, and nothing in them can run.

use crate::{Format, Selection};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};
use transfer_model::*;

pub const EXT: &str = "prismtransfer";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Saved {
    pub version: u32,
    pub input: Input,
    pub output: Out,
    #[serde(default, skip_serializing_if = "Variables::is_empty")]
    pub variables: Variables,
    #[serde(default, skip_serializing_if = "Cases::is_empty")]
    pub cases: Cases,
    /// Which columns of a table hold a codebook.
    #[serde(default, skip_serializing_if = "Book::is_empty")]
    pub codebook: Book,
    #[serde(default)]
    pub choices: Choices,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Book {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub definition: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

impl Book {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Input {
    pub file: String,
    /// More transcripts for the same project.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub more: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sheet: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub encoding: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub header_rows: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delimiter: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Out {
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delimiter: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xpt_version: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub labels_file: Option<bool>,
    /// Take in the files a project points to outside its package.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outside_files: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Variables {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub keep: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub drop: Vec<String>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub rename: std::collections::BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Cases {
    #[serde(rename = "where", skip_serializing_if = "Option::is_none")]
    pub filter: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sample: Option<crate::select::Sample>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
}

impl Variables {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}
impl Cases {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// "comma", "tab", or the character itself.
pub fn delimiter(s: &str) -> Result<char> {
    Ok(match s.trim().to_ascii_lowercase().as_str() {
        "tab" | "\\t" => '\t',
        "comma" => ',',
        "semicolon" => ';',
        "bar" | "pipe" => '|',
        "space" => ' ',
        _ => {
            let mut c = s.chars();
            match (c.next(), c.next()) {
                (Some(d), None) if !d.is_alphanumeric() && !"\"\r\n.-+".contains(d) => d,
                _ => return Err(Error::settings(format!("\"{s}\" cannot separate columns. Use comma, semicolon, tab or bar."))),
            }
        }
    })
}

pub fn delimiter_word(c: char) -> String {
    match c {
        '\t' => "tab".into(),
        ',' => "comma".into(),
        ';' => "semicolon".into(),
        '|' => "bar".into(),
        c => c.to_string(),
    }
}

impl Saved {
    pub(crate) fn blank() -> Saved {
        Saved { version: 1, input: Input::default(), output: Out::default(), variables: Variables::default(), cases: Cases::default(), codebook: Book::default(), choices: Choices::default() }
    }

    pub fn parse(s: &str) -> Result<Saved> {
        #[derive(Deserialize)]
        struct V {
            version: Option<u32>,
        }
        let bad = |e: toml::de::Error| Error::settings(format!("This saved transfer cannot be read: {}", e.message()));
        let v: V = toml::from_str(s).map_err(bad)?;
        if v.version.unwrap_or(1) > 1 {
            return Err(Error::unsupported("This saved transfer was made by a newer Prism Transfer. Look for a newer version of the program."));
        }
        toml::from_str(s).map_err(bad)
    }

    pub fn load(path: &Path) -> Result<Saved> {
        let what = format!("{} could not be opened", crate::open::file_name(path));
        if std::fs::metadata(path).map_err(|e| Error::io(&what, e))?.len() > 1 << 20 {
            return Err(Error::damaged("This is not a saved transfer."));
        }
        let s = std::fs::read(path).map_err(|e| Error::io(&what, e))?;
        let mut t = Saved::parse(std::str::from_utf8(&s).map_err(|_| Error::damaged("This is not a saved transfer."))?.trim_start_matches('\u{feff}'))?;
        if t.input.file.is_empty() || t.output.file.is_empty() {
            return Err(Error::settings("This saved transfer does not name both a file to read and a file to write."));
        }
        let dir = std::path::absolute(path).ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default();
        for f in [&mut t.input.file, &mut t.output.file].into_iter().chain(&mut t.input.more) {
            *f = dir.join(&*f).to_string_lossy().into_owned();
        }
        Ok(t)
    }

    /// Writes the file, with paths given from its own folder when they can be.
    pub fn store(&self, path: &Path) -> Result<()> {
        let mut t = self.clone();
        let dir = std::path::absolute(path).ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default();
        for f in [&mut t.input.file, &mut t.output.file].into_iter().chain(&mut t.input.more) {
            *f = relative(Path::new(&*f), &dir);
        }
        let body = toml::to_string_pretty(&t).map_err(|_| Error::settings("These settings cannot be saved."))?;
        std::fs::write(path, format!("# Prism Transfer saved transfer\n{body}")).map_err(|e| Error::io("The saved transfer could not be written", e))
    }

    pub fn read_options(&self) -> Result<ReadOptions> {
        let i = &self.input;
        Ok(ReadOptions { sheet: i.sheet.clone(), encoding: i.encoding.clone(), header_rows: i.header_rows, delimiter: i.delimiter.as_deref().map(delimiter).transpose()?, no_catalog: i.catalog == Some(false), ..Default::default() })
    }

    pub fn inputs(&self) -> Vec<PathBuf> {
        std::iter::once(&self.input.file).chain(&self.input.more).map(PathBuf::from).collect()
    }

    pub fn input_format(&self) -> Result<Option<Format>> {
        self.input.format.as_deref().map(word).transpose()
    }

    pub fn selection(&self) -> Selection {
        let (v, c) = (self.variables.clone(), self.cases.clone());
        Selection { keep: v.keep, drop: v.drop, rename: v.rename, filter: c.filter, sample: c.sample, seed: c.seed }
    }

    pub fn target(&self) -> Result<crate::Target> {
        let o = &self.output;
        let ext = Path::new(&o.file).extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
        let format = match &o.format {
            Some(f) => word(f)?,
            None => Format::from_ext(&ext).ok_or_else(|| Error::settings("This saved transfer does not say which format to write."))?,
        };
        let mut t = crate::Target::new(format);
        t.write.choices = self.choices;
        t.write.delimiter = match &o.delimiter {
            Some(d) => delimiter(d)?,
            None => default_delimiter(&ext),
        };
        if let Some(v) = o.xpt_version {
            t.write.xpt_version = if v == 5 || v == 8 { v } else { return Err(Error::settings("SAS transport files are version 5 or 8.")) };
        }
        let c = self.codebook.clone();
        t.columns = crate::Columns { code: c.code, parent: c.parent, definition: c.definition, color: c.color };
        t.outside = o.outside_files.unwrap_or(false);
        t.write.labels_file = o.labels_file.unwrap_or(true);
        Ok(t)
    }
}

pub fn default_delimiter(ext: &str) -> char {
    if ["tsv", "tab"].contains(&ext.to_ascii_lowercase().as_str()) { '\t' } else { ',' }
}

pub fn word(f: &str) -> Result<Format> {
    Format::from_word(f).ok_or_else(|| {
        let all: Vec<String> = Format::ALL.iter().map(|f| f.id().to_string()).collect();
        Error::settings(format!("\"{f}\" is not a format this program knows. The formats are {}.", all.join(", ")))
    })
}

/// A path as seen from a folder, or the whole path when they share no root.
fn relative(p: &Path, dir: &Path) -> String {
    let p = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    let (a, b): (Vec<Component>, Vec<Component>) = (p.components().collect(), dir.components().collect());
    let same = a.iter().zip(&b).take_while(|(x, y)| x.as_os_str().eq_ignore_ascii_case(y.as_os_str())).count();
    if same < 2 && a.first() != b.first() {
        return p.to_string_lossy().into_owned();
    }
    let up = std::iter::repeat_n(PathBuf::from(".."), b.len() - same);
    let r: PathBuf = up.chain(a[same..].iter().map(PathBuf::from)).collect();
    r.to_string_lossy().replace('\\', "/")
}

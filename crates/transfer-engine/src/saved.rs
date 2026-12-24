//! Saved transfers: small TOML files ending in `.prismtransfer`. They hold settings only, and nothing in them can run.

use crate::{Format, Selection};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};
use transfer_model::*;
use transfer_qda::project::whole;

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
    /// Write each case of a project as a code too, for NVivo.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub case_codes: Option<bool>,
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
        let dir = whole(path).ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default();
        for f in [&mut t.input.file, &mut t.output.file].into_iter().chain(&mut t.input.more) {
            // Without the ".." a path may hold, so the window shows the place it really is.
            // A path with a hidden character in it is refused: Windows would stop reading the name there.
            if f.chars().any(char::is_control) {
                return Err(Error::settings("This saved transfer names a file in a way that is not allowed."));
            }
            let p = dir.join(&*f);
            *f = whole(&p).map_err(|e| Error::io(&format!("{} is not a usable place", p.display()), e))?.to_string_lossy().into_owned();
        }
        crate::transfer::ending(Path::new(&t.output.file), t.target()?.format)?;
        Ok(t)
    }

    /// What a saved transfer read from `path` would do that the person should agree to first, since someone else may
    /// have made it. Nothing it names has been opened or looked for yet, because looking on a network connects to it.
    pub fn asks(&self, path: &Path) -> Vec<String> {
        let home = whole(path).ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default();
        let far = |p: &Path| transfer_qda::project::on_a_network(p) && !same_root(p, &home);
        let mut v = Vec::new();
        for f in std::iter::once(&self.input.file).chain(&self.input.more).filter(|f| far(Path::new(f))) {
            v.push(format!("It reads a file on another computer, and opening it connects to that computer: {f}"));
        }
        let out = Path::new(&self.output.file);
        if far(out) {
            v.push(format!("It saves the new file on another computer: {}", out.display()));
        } else if !inside(out, &home) {
            v.push(format!("It saves the new file outside its own folder: {}", out.display()));
        }
        v
    }

    /// Writes the file, with paths given from its own folder when they can be.
    pub fn store(&self, path: &Path) -> Result<()> {
        let mut t = self.clone();
        let dir = whole(path).ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default();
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
        t.case_codes = o.case_codes.unwrap_or(false);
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

fn alike(a: &Component, b: &Component) -> bool {
    a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
}

/// Whether two whole paths are on the same drive or the same share.
fn same_root(a: &Path, b: &Path) -> bool {
    if !cfg!(windows) {
        // A share there is a folder like any other: /net/computer/share.
        let share = |p: &Path| p.components().take(4).map(|c| c.as_os_str().to_ascii_lowercase()).collect::<Vec<_>>();
        return share(a) == share(b);
    }
    matches!((a.components().next(), b.components().next()), (Some(x), Some(y)) if alike(&x, &y))
}

/// Whether a whole path is in a folder or in a folder under it.
fn inside(p: &Path, dir: &Path) -> bool {
    let mut c = p.components();
    dir.components().all(|d| c.next().is_some_and(|x| alike(&x, &d))) && !c.any(|x| x == Component::ParentDir)
}

/// A path as seen from a folder, or the whole path when they share no root.
fn relative(p: &Path, dir: &Path) -> String {
    let p = whole(p).unwrap_or_else(|_| p.to_path_buf());
    let (a, b): (Vec<Component>, Vec<Component>) = (p.components().collect(), dir.components().collect());
    let same = a.iter().zip(&b).take_while(|(x, y)| x.as_os_str().eq_ignore_ascii_case(y.as_os_str())).count();
    if same < 2 && a.first() != b.first() {
        return p.to_string_lossy().into_owned();
    }
    let up = std::iter::repeat_n(PathBuf::from(".."), b.len() - same);
    let r: PathBuf = up.chain(a[same..].iter().map(PathBuf::from)).collect();
    r.to_string_lossy().replace('\\', "/")
}

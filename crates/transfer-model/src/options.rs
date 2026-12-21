//! What a person can choose, and the handle that lets long work be watched and stopped.

use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TextLabels {
    /// Labelled text becomes numbered codes with labels where the format labels numbers only.
    #[default]
    Recode,
    /// The text stays and its labels go.
    Drop,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum NameChoice {
    #[default]
    Shorten,
    Stop,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum LongText {
    #[default]
    Stop,
    Cut,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum MissingChoice {
    #[default]
    Separate,
    Merge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Choices {
    pub text_value_labels: TextLabels,
    pub names: NameChoice,
    pub long_text: LongText,
    pub missing_codes: MissingChoice,
}

/// How a file is read. `None` lets the reader find out.
#[derive(Debug, Clone, Default)]
pub struct ReadOptions {
    /// The sheet of a workbook, or the dataset of a transport file.
    pub sheet: Option<String>,
    pub encoding: Option<String>,
    pub delimiter: Option<char>,
    /// How many rows stand above the data (1 is names only).
    pub header_rows: Option<usize>,
    /// Do not use a .sas7bcat found beside the file.
    pub no_catalog: bool,
    /// Take the file as it stands, without giving codes back their numbers from notes. Used to check a new file.
    pub raw: bool,
    pub ctl: Ctl,
}

/// How a file is written.
#[derive(Debug, Clone)]
pub struct WriteOptions {
    pub choices: Choices,
    pub delimiter: char,
    /// The .xpt version, 5 or 8.
    pub xpt_version: u8,
    /// Write value labels beside a format that cannot hold them.
    pub labels_file: bool,
    /// The new file's name without its ending, for the names of the files beside it.
    pub stem: String,
    /// The moment written into files that record one, in seconds since 1970. The engine gives the source file's own
    /// time, so the same input gives the same output.
    pub stamp: f64,
    pub ctl: Ctl,
}

impl Default for WriteOptions {
    fn default() -> Self {
        WriteOptions { choices: Choices::default(), delimiter: ',', xpt_version: 8, labels_file: true, stem: "data".into(), stamp: 0.0, ctl: Ctl::default() }
    }
}

/// Progress and cancelling, shared between the work and whoever watches it.
#[derive(Debug, Clone, Default)]
pub struct Ctl {
    stop: Arc<AtomicBool>,
    permille: Arc<AtomicU32>,
}

impl Ctl {
    pub fn cancel(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
    pub fn check(&self) -> Result<()> {
        if self.stop.load(Ordering::Relaxed) { Err(Error::cancelled()) } else { Ok(()) }
    }
    /// Called with each row or part; cheap enough to call often.
    pub fn step(&self, done: usize, of: usize) -> Result<()> {
        if done % 1024 == 0 {
            self.permille.store((done as u64 * 1000 / of.max(1) as u64) as u32, Ordering::Relaxed);
            self.check()?;
        }
        Ok(())
    }
    pub fn permille(&self) -> u32 {
        self.permille.load(Ordering::Relaxed)
    }
}

/// A finished file and any files that go beside it (the whole name, then the contents).
#[derive(Debug, Clone, Default)]
pub struct Output {
    pub main: Vec<u8>,
    pub beside: Vec<(String, Vec<u8>)>,
}

/// The stated limits. A file past them gets a clear message.
pub mod limits {
    /// The largest file read, in bytes.
    pub const FILE: u64 = 2 << 30;
    /// The most a packed file may unpack to, in bytes.
    pub const UNPACKED: u64 = 4 << 30;
    /// The most entries an archive may hold.
    pub const ENTRIES: usize = 50_000;
    /// The most cells a table may hold.
    pub const CELLS: usize = 400_000_000;
    /// The deepest XML nesting followed.
    pub const XML_DEPTH: usize = 200;
}

/// Refuses a table too large to hold, before memory is asked for.
pub fn check_cells(rows: usize, cols: usize) -> Result<()> {
    if rows > u32::MAX as usize || rows.checked_mul(cols.max(1)).is_none_or(|n| n > limits::CELLS) {
        return Err(Error::too_large(format!(
            "This file holds {} cases and {} variables, more than this release can work with (400 million cells). Split it into smaller files first.",
            crate::finding::group(rows as u64),
            crate::finding::group(cols as u64)
        )));
    }
    Ok(())
}

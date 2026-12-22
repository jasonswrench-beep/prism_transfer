//! The formats, by the names people know them by.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Spss,
    Stata,
    /// .sas7bdat, read only.
    Sas7bdat,
    /// SAS transport.
    Sas,
    R,
    Pstat,
    Jasp,
    Excel,
    Csv,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Group {
    Statistics,
    Tables,
    Qualitative,
}

use Format::*;

impl Format {
    pub const ALL: &'static [Format] = &[Spss, Stata, Sas, R, Pstat, Excel, Csv, Sas7bdat, Jasp];

    /// The name used on the command line and in saved transfers.
    pub fn id(self) -> &'static str {
        match self {
            Spss => "spss",
            Stata => "stata",
            Sas7bdat => "sas7bdat",
            Sas => "sas",
            R => "r",
            Pstat => "pstat",
            Jasp => "jasp",
            Excel => "excel",
            Csv => "csv",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Spss => "SPSS (.sav)",
            Stata => "Stata (.dta)",
            Sas7bdat => "SAS (.sas7bdat)",
            Sas => "SAS transport (.xpt)",
            R => "R (.rds)",
            Pstat => "Prism Statistics (.pstat)",
            Jasp => "JASP (.jasp)",
            Excel => "Excel (.xlsx)",
            Csv => "CSV or delimited text (.csv)",
        }
    }

    /// What an open file is called: "SPSS data".
    pub fn noun(self) -> &'static str {
        match self {
            Spss => "SPSS data",
            Stata => "Stata data",
            Sas7bdat => "SAS data",
            Sas => "SAS transport file",
            R => "R data",
            Pstat => "Prism Statistics project",
            Jasp => "JASP data",
            Excel => "Workbook",
            Csv => "Delimited text",
        }
    }

    pub fn ext(self) -> &'static str {
        match self {
            Spss => "sav",
            Stata => "dta",
            Sas7bdat => "sas7bdat",
            Sas => "xpt",
            R => "rds",
            Pstat => "pstat",
            Jasp => "jasp",
            Excel => "xlsx",
            Csv => "csv",
        }
    }

    /// Endings a file of this format may have.
    pub fn exts(self) -> &'static [&'static str] {
        match self {
            Spss => &["sav", "zsav"],
            Stata => &["dta"],
            Sas7bdat => &["sas7bdat"],
            Sas => &["xpt", "xport"],
            R => &["rds"],
            Pstat => &["pstat"],
            Jasp => &["jasp"],
            Excel => &["xlsx", "xlsm", "xls", "xlsb", "ods"],
            Csv => &["csv", "tsv", "tab", "txt"],
        }
    }

    pub fn group(self) -> Group {
        match self {
            Excel | Csv => Group::Tables,
            _ => Group::Statistics,
        }
    }

    pub fn writes(self) -> bool {
        !matches!(self, Sas7bdat | Jasp)
    }

    pub fn from_ext(ext: &str) -> Option<Format> {
        let e = ext.to_ascii_lowercase();
        Format::ALL.iter().copied().find(|f| f.exts().contains(&e.as_str()))
    }

    /// A format by its name or a file ending: "stata", ".dta", "SPSS".
    pub fn from_word(s: &str) -> Option<Format> {
        let s = s.trim().trim_start_matches('.').to_ascii_lowercase();
        Format::ALL.iter().copied().find(|f| f.id() == s).or_else(|| Format::from_ext(&s)).or(match s.as_str() {
            "xport" | "sas transport" => Some(Sas),
            "tsv" | "text" => Some(Csv),
            "workbook" => Some(Excel),
            "prism statistics" => Some(Pstat),
            _ => None,
        })
    }
}

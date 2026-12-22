//! Recognising a file from what is in it. The name is only a hint, and only for plain text.

use crate::Format;
use std::io::{Cursor, Read};
use transfer_model::{Error, Result};

const SAS7BDAT: [u8; 32] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xc2, 0xea, 0x81, 0x60, 0xb3, 0x14, 0x11, 0xcf, 0xbd, 0x92, 0x08, 0x00, 0x09, 0xc7, 0x31, 0x8c, 0x18, 0x1f, 0x10, 0x11];

/// Project files only their own program can open, by ending. They are never read.
const CLOSED: &[&str] = &["nvp", "nvpx", "nvcx", "atlproj", "atlproj9", "atlasproj", "mx18", "mx20", "mx22", "mx24", "mqda", "mx12", "mx11", "mx5", "qdp", "f4p"];

pub fn detect(b: &[u8], name: &str) -> Result<Format> {
    let ext = name.rsplit_once('.').map(|e| e.1.to_ascii_lowercase()).unwrap_or_default();
    let nope = |m: &str| Err(Error::unsupported(m));
    if CLOSED.contains(&ext.as_str()) {
        return nope("This is a project file only its own program can open. In that program, export the project as REFI-QDA (.qdpx), then open that file here.");
    }
    if b.is_empty() {
        return Err(Error::damaged("This file is empty."));
    }
    if b.starts_with(b"$FL2") || b.starts_with(b"$FL3") {
        return Ok(Format::Spss);
    }
    if b.starts_with(b"<stata_dta>") || (b.len() > 109 && (105..=115).contains(&b[0]) && (b[1] == 1 || b[1] == 2) && b[2] == 1) {
        return Ok(Format::Stata);
    }
    if b.len() > 32 && b[..32] == SAS7BDAT {
        if ext == "sas7bcat" || b.windows(8).take(400).any(|w| w == b"CATALOG ") {
            return nope("This is a SAS catalog: it holds only the value labels. Open the .sas7bdat data file, and keep this file beside it with the same name.");
        }
        return Ok(Format::Sas7bdat);
    }
    if b.starts_with(b"HEADER RECORD*******LIB") {
        return Ok(Format::Sas);
    }
    if b.starts_with(b"**COMPRESSED**") {
        return nope("This SAS file was made with PROC CPORT, which only SAS can open. Ask for a transport file made with the XPORT engine, or for the .sas7bdat file.");
    }
    if b.starts_with(b"PK\x03\x04") || b.starts_with(b"PK\x05\x06") {
        return zipped(b);
    }
    if b.starts_with(&[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]) {
        return if ext == "doc" { nope("This is an old Word file. Open it in Word, save it as .docx, then open that file here.") } else { Ok(Format::Excel) };
    }
    let packed = b.starts_with(&[0x1f, 0x8b]) || b.starts_with(b"BZh") || b.starts_with(&[0xfd, b'7', b'z', b'X', b'Z', 0]) || b.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]);
    if packed || b.starts_with(b"X\n\0\0\0") || b.starts_with(b"RDX") || b.starts_with(b"RDA") || (ext == "rds" && (b.starts_with(b"A\n") || b.starts_with(b"B\n"))) {
        return Ok(Format::R);
    }
    if b.starts_with(b"$FL") || b.starts_with(b"\xc6\xe2\xe2\xf3") {
        return nope("This SPSS file is packed or coded in a way this program does not read. Open it in its own program and save it as a plain .sav file.");
    }
    if b.starts_with(b"%PDF") || b.starts_with(&[0x89, b'P', b'N', b'G']) || b.starts_with(&[0xff, 0xd8, 0xff]) {
        return nope("This is a PDF or a picture, not a data file.");
    }
    text(b, &ext)
}

fn zipped(b: &[u8]) -> Result<Format> {
    let mut z = zip::ZipArchive::new(Cursor::new(b)).map_err(|_| Error::damaged("This file is damaged, or only part of it was copied. Ask for a new copy."))?;
    let has = |n: &str| z.file_names().any(|f| f.is_ok_and(|f| f.eq_ignore_ascii_case(n)));
    if z.file_names().any(|f| f.is_ok_and(|f| f.to_lowercase().ends_with(".qde"))) {
        return Ok(Format::Qdpx);
    }
    if has("word/document.xml") {
        return Ok(Format::Transcript);
    }
    if has("xl/workbook.xml") || has("xl/workbook.bin") {
        return Ok(Format::Excel);
    }
    if has("internal.sqlite") || has("manifest.json") {
        return Ok(Format::Jasp);
    }
    if has("project.json") {
        return Ok(Format::Pstat);
    }
    if has("mimetype") && has("content.xml") {
        let mut kind = String::new();
        drop(z.by_name("mimetype").map(|f| f.take(200).read_to_string(&mut kind)));
        if kind.contains("opendocument.text") {
            return Err(Error::unsupported("This is an OpenDocument text. Open it in its own program, save it as .docx, then open that file here."));
        }
        return Ok(Format::Excel);
    }
    Err(Error::unsupported("This is a ZIP archive, not a data file. Unpack it first, then open the file inside."))
}

fn text(b: &[u8], ext: &str) -> Result<Format> {
    let head = &b[..b.len().min(64 << 10)];
    let wide = head.starts_with(&[0xff, 0xfe]) || head.starts_with(&[0xfe, 0xff]);
    if !wide && head.iter().filter(|c| **c < 9 || (**c > 13 && **c < 32 && **c != 27)).count() * 200 > head.len() {
        return Err(Error::unsupported("This program does not know this kind of file. Look under Help for the files it opens. If this is a data file, open it in the program that made it and save it as SPSS, Stata, CSV or Excel."));
    }
    let t = String::from_utf8_lossy(head);
    let start = t.trim_start_matches('\u{feff}').trim_start();
    if start.starts_with('<') {
        // The name of the first element, past the declaration and any comments.
        let mut s = start;
        while s.starts_with("<?") || s.starts_with("<!--") {
            s = s.split_once(if s.starts_with("<?") { "?>" } else { "-->" }).map_or("", |x| x.1).trim_start();
        }
        let first: String = s.trim_start_matches('<').chars().take_while(|c| c.is_alphanumeric() || *c == ':').collect();
        match first.rsplit(':').next() {
            Some("CodeBook") => return Ok(Format::Qdc),
            Some("Project") if head.windows(7).any(|w| w == b"QDA-XML") => return Err(Error::unsupported("This is the inside of a QDA project without its documents. Open the .qdpx file it came from.")),
            _ => {}
        }
    }
    if start.starts_with("WEBVTT") || (start.lines().take(3).any(|l| l.contains("-->")) && start.contains(':')) {
        return Ok(Format::Transcript);
    }
    if start.starts_with("<?xml") || start.to_ascii_lowercase().starts_with("<!doctype") || start.to_ascii_lowercase().starts_with("<html") {
        return Err(Error::unsupported("This is a web page or an XML file, not a data file. If it opens in Excel, open it there and save it as .xlsx."));
    }
    // A .txt file may be a table or what people said. Lines with the same separators are a table.
    if ext == "txt" && !in_columns(start) {
        let lines = start.lines().filter(|l| !l.trim().is_empty()).count().max(1);
        if transfer_qda::transcript::has_speakers(start) || start.split_whitespace().count() / lines >= 6 {
            return Ok(Format::Transcript);
        }
    }
    Ok(Format::Csv)
}

fn in_columns(t: &str) -> bool {
    let lines: Vec<&str> = t.lines().filter(|l| !l.trim().is_empty()).take(20).collect();
    ['\t', ',', ';', '|'].iter().any(|d| {
        let n = lines.first().map_or(0, |l| l.matches(*d).count());
        n > 0 && lines.len() > 1 && lines[..lines.len() - usize::from(lines.len() == 20)].iter().all(|l| l.matches(*d).count() == n)
    })
}

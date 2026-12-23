//! Converting every file in a folder the same way. A damaged file fails alone and the rest go on.

use crate::open::{catalog_for, file_name, labels_for, program_for, stem};
use crate::transfer::names;
use crate::{open, transfer, Done, Format, Selection, Target};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use transfer_model::finding::plural;
use transfer_model::*;

#[derive(Debug)]
pub struct Item {
    pub path: PathBuf,
    pub result: Result<Done>,
}

/// The files of a folder that can become the format, by ending, in name order. Files that belong to another (labels files,
/// catalogs) are left out.
pub fn files(dir: &Path, to: Format) -> Result<Vec<PathBuf>> {
    let io = |e| Error::io(&format!("The folder {} could not be opened", dir.display()), e);
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).map_err(io)?.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_file()).collect();
    v.retain(|p| {
        let name = file_name(p).to_ascii_lowercase();
        let owned = name.strip_suffix("-labels.csv").is_some_and(|s| v_has(dir, s));
        // A .txt file may be a table or a transcript, and says which when it is opened.
        let fits = p.extension().is_some_and(|e| Format::from_ext(&e.to_string_lossy()).is_some_and(|f| f.goes_to(to)) || (to == Format::Qdpx && e.eq_ignore_ascii_case("txt")));
        fits && !name.starts_with("~$") && !name.starts_with('.') && !owned
    });
    v.sort_by_key(|p| file_name(p).to_lowercase());
    Ok(v)
}

/// A file's place in one form, so that two ways of writing it compare as equal. The file need not be there.
fn place(p: &Path) -> PathBuf {
    // One that is there may be written with a short name, as LONGFI~1.SAV is.
    if let Ok(p) = std::fs::canonicalize(p) {
        return PathBuf::from(p.to_string_lossy().to_lowercase());
    }
    let dir = p.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let dir = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    PathBuf::from(dir.join(file_name(p)).to_string_lossy().to_lowercase())
}

fn v_has(dir: &Path, stem: &str) -> bool {
    ["csv", "tsv", "txt", "tab"].iter().any(|e| dir.join(format!("{stem}.{e}")).is_file())
}

/// Converts each file. `each` hears about a file before it starts: its place, how many there are, and its path.
pub fn convert(list: &[PathBuf], out: &Path, read: &ReadOptions, sel: &Selection, t: &Target, mut each: impl FnMut(usize, usize, &Path)) -> Result<Vec<Item>> {
    std::fs::create_dir_all(out).map_err(|e| Error::io(&format!("The folder {} could not be made", out.display()), e))?;
    // No new file takes the name of a file still to be read, or of the labels that belong to one. Nor do two new files
    // share a labels file. This holds even when the person agreed to replace files.
    let mut used: HashSet<PathBuf> = list.iter().flat_map(|p| [Some(p.clone()), labels_for(p), catalog_for(p), program_for(p)]).flatten().map(|p| place(&p)).collect();
    let mut items = Vec::new();
    for (k, path) in list.iter().enumerate() {
        if read.ctl.check().is_err() {
            break;
        }
        each(k, list.len(), path);
        // Two files may differ only in their ending, as wave1.sav and wave1.csv do.
        let base = stem(path);
        let mut tries = (1..).map(|n| if n == 1 { base.clone() } else { format!("{base}_{n}") }).map(|n| out.join(format!("{n}.{}", t.format.ext())));
        let (to, taken) = tries.find_map(|to| {
            let v: Vec<PathBuf> = names(&to, t).iter().map(|p| place(p)).collect();
            v.iter().all(|p| !used.contains(p)).then_some((to, v))
        }).expect("an unused name");
        used.extend(taken);
        let result = open(path, None, read).and_then(|src| transfer(&src, sel, t, &to));
        items.push(Item { path: path.clone(), result });
    }
    Ok(items)
}

/// One line for the whole folder.
pub fn sentence(items: &[Item]) -> String {
    let ok = items.iter().filter(|i| i.result.is_ok()).count();
    let bad = items.len() - ok;
    let lossy = items.iter().filter_map(|i| i.result.as_ref().ok()).filter(|d| d.findings.iter().any(|f| f.kind == Kind::Lost)).count();
    let mut s = format!("{} converted.", plural(ok as u64, "file", "files"));
    if bad > 0 {
        s.push_str(&format!(" {} not be converted.", if bad == 1 { "1 file could".into() } else { format!("{bad} files could") }));
    }
    s.push_str(&if lossy > 0 { format!(" Something was lost in {}.", plural(lossy as u64, "file", "files")) } else { " Nothing lost.".into() });
    s
}

pub fn report(items: &[Item]) -> String {
    let mut s = format!("Prism Transfer\n\n{}\n", sentence(items));
    for i in items {
        match &i.result {
            Ok(d) => s.push_str(&format!("\n{} to {}\n  {}\n{}", file_name(&i.path), file_name(&d.path), crate::transfer::sentence(&d.size, &d.findings, true), crate::transfer::list(&d.findings).trim_start_matches('\n'))),
            Err(e) => s.push_str(&format!("\n{}\n  Not converted. {e}\n", file_name(&i.path))),
        }
    }
    s.replace('\n', "\r\n")
}

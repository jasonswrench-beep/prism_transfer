//! What the window asks for, as JSON in and out. The window's settings are a saved transfer, so what is shown, what is
//! saved and what is run are the same thing. The desktop window and the development bridge both call [`Session::call`].

use crate::open::{file_name, stem, table_size, Opened};
use crate::saved::{Input, Saved};
use crate::transfer::{exit_code, in_the_way, list, report, sentence};
use crate::{check, folder, open_all, transfer, Columns, Format, Selection, Target};
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use transfer_model::*;
use transfer_qda::{codebook, schema, xml::Node};

/// Rows and variables in one page of the preview.
const ROWS: usize = 50;
const COLS: usize = 20;

#[derive(Default)]
pub struct Session {
    held: Mutex<Option<(Input, Arc<Opened>)>>,
    ctl: Mutex<Ctl>,
    /// What the work is on: "3 of 20: wave3.sav".
    doing: Mutex<String>,
    /// The last file or folder made here, the only place [`Session::made`] tells the window to open.
    made: Mutex<Option<PathBuf>>,
}

fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Deserialize)]
struct Args {
    #[serde(default)]
    saved: Option<Saved>,
    #[serde(default)]
    input: Option<Input>,
    #[serde(default)]
    path: String,
    #[serde(default)]
    to: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    overwrite: bool,
    #[serde(default)]
    first: usize,
}

/// The error as the window gets it: the message, and the choice that settles it when there is one.
pub fn problem(e: &Error) -> Value {
    let (kind, choice) = match e.kind {
        ErrorKind::Cancelled => ("cancelled", None),
        ErrorKind::Needs(c) => ("needs", Some(c)),
        _ => ("failed", None),
    };
    json!({ "kind": kind, "choice": choice, "message": e.message })
}

impl Session {
    pub fn call(&self, cmd: &str, args: Value) -> Result<Value> {
        let a: Args = serde_json::from_value(if args.is_null() { json!({}) } else { args }).map_err(|e| Error::settings(format!("The window sent something the engine does not know: {e}")))?;
        let saved = || a.saved.clone().ok_or_else(|| Error::settings("Choose a file first."));
        match cmd {
            "formats" => Ok(Format::ALL.iter().map(|f| json!({ "id": f.id(), "name": f.name(), "noun": f.noun(), "ext": f.ext(), "exts": f.exts(), "group": group(*f), "writes": f.writes() })).collect()),
            "open" => self.open(&a.input.unwrap_or_default()),
            "place" => place(&a.path, &a.to),
            "check" => self.check(&saved()?),
            "transfer" => self.transfer(&saved()?, a.overwrite),
            "preview" => self.preview(&a.input.unwrap_or_default(), a.first),
            "folder_files" => folder_files(&a.path, &a.to),
            "folder" => self.folder(&saved()?, &a.path, a.overwrite),
            "save" => saved()?.store(Path::new(&a.path)).map(|()| Value::Null),
            "load" => {
                // A saved transfer may leave the format to the file's ending. The window needs it said.
                let path = Path::new(&a.path);
                let mut s = Saved::load(path)?;
                s.output.format = Some(s.target()?.format.id().into());
                // Someone else may have made it. The window asks about these before it opens anything, and it takes in
                // a project's outside documents only when the person agrees to them by name.
                let documents = s.output.outside_files.take() == Some(true);
                Ok(json!({ "asks": s.asks(path), "documents": documents, "saved": s }))
            }
            "documents" => {
                let o = self.source(&a.input.unwrap_or_default(), &held(&self.ctl).clone())?;
                Ok(json!(o.project.as_ref().map(transfer_qda::Project::outside).unwrap_or_default()))
            }
            "write_text" => std::fs::write(&a.path, a.text).map(|()| Value::Null).map_err(|e| Error::io("The details could not be saved", e)),
            "progress" => Ok(json!({ "permille": held(&self.ctl).permille(), "doing": *held(&self.doing) })),
            "cancel" => {
                held(&self.ctl).cancel();
                Ok(Value::Null)
            }
            _ => Err(Error::settings(format!("The engine has no command named {cmd}."))),
        }
    }

    pub fn made(&self) -> Option<PathBuf> {
        held(&self.made).clone()
    }

    /// Work that takes the place of whatever was running, which stops.
    fn begin(&self) -> Ctl {
        let new = Ctl::default();
        std::mem::replace(&mut *held(&self.ctl), new.clone()).cancel();
        held(&self.doing).clear();
        new
    }

    /// The open file, read again when its settings or the file itself changed.
    fn source(&self, i: &Input, ctl: &Ctl) -> Result<Arc<Opened>> {
        if let Some((was, o)) = &*held(&self.held) {
            if was == i && o.sources().all(|p| p.exists()) && crate::open::stamp(&o.path) == o.stamp {
                return Ok(o.clone());
            }
        }
        let s = Saved { input: i.clone(), ..Saved::blank() };
        let read = ReadOptions { ctl: ctl.clone(), ..s.read_options()? };
        let o = Arc::new(open_all(&s.inputs(), s.input_format()?, &read)?);
        *held(&self.held) = Some((i.clone(), o.clone()));
        Ok(o)
    }

    fn open(&self, i: &Input) -> Result<Value> {
        let o = self.source(i, &self.begin())?;
        let what = if o.format == Format::Transcript { "transcript" } else if o.project.is_some() { "project" } else if o.codebook.is_some() { "codebook" } else { "table" };
        let vars: Vec<Value> = o
            .data
            .columns
            .iter()
            .map(|c| {
                let labels: Vec<Value> = c.var.value_labels.iter().take(100).map(|l| json!([l.value.display(), l.label])).collect();
                json!({ "name": c.var.name, "label": c.var.label, "type": c.var.var_type.word(), "text": c.var.var_type == VarType::Text, "labels": labels })
            })
            .collect();
        let g = Columns::guess(&o.data);
        Ok(json!({
            "path": o.path, "name": file_name(&o.path), "noun": o.format.noun(), "format": o.format.id(), "what": what,
            "size": o.size(), "cases": o.data.n_rows, "targets": o.targets().iter().map(|f| f.id()).collect::<Vec<_>>(),
            "sheets": o.sheets, "sheet": o.sheet,
            "beside": o.companions.iter().chain(&o.others).map(|p| file_name(p)).collect::<Vec<_>>(),
            "variables": vars,
            "table_size": table_size(&o.data),
            "columns": { "code": g.code, "parent": g.parent, "definition": g.definition, "color": g.color },
        }))
    }

    fn check(&self, s: &Saved) -> Result<Value> {
        let ctl = self.begin();
        let src = self.source(&s.input, &ctl)?;
        let mut t = s.target()?;
        t.write.ctl = ctl;
        let out = Path::new(&s.output.file);
        if !s.output.file.is_empty() {
            crate::transfer::ending(out, t.format)?;
        }
        t.write.stem = stem(out);
        let c = check(&src, &s.selection(), &t)?;
        Ok(json!({
            "sentence": sentence(&c.size, &c.findings, false), "findings": c.findings, "code": exit_code(&c.findings),
            "list": list(&c.findings),
            "questions": c.questions.iter().map(|q| json!({ "choice": q.choice, "message": q.message })).collect::<Vec<_>>(),
        }))
    }

    fn transfer(&self, s: &Saved, overwrite: bool) -> Result<Value> {
        let ctl = self.begin();
        let mut t = s.target()?;
        let out = Path::new(&s.output.file);
        if !overwrite {
            let busy = in_the_way(out, &t);
            if !busy.is_empty() {
                return Ok(json!({ "exists": busy.iter().map(|p| file_name(p)).collect::<Vec<_>>(), "offer": free(out, &t) }));
            }
        }
        let src = self.source(&s.input, &ctl)?;
        t.write.ctl = ctl;
        t.overwrite = overwrite;
        let d = transfer(&src, &s.selection(), &t, out)?;
        *held(&self.made) = Some(d.path.clone());
        Ok(json!({
            "name": file_name(&d.path), "beside": d.beside.iter().map(|p| file_name(p)).collect::<Vec<_>>(),
            "sentence": sentence(&d.size, &d.findings, true), "findings": d.findings, "code": exit_code(&d.findings),
            "report": report(&src, &t, &d.size, &d.findings, Some(&d)),
        }))
    }

    fn preview(&self, i: &Input, first: usize) -> Result<Value> {
        let o = self.source(i, &held(&self.ctl).clone())?;
        if let Some(p) = &o.project {
            return Ok(json!({ "codes": codes(&p.root), "sources": sources(p) }));
        }
        if let Some(c) = &o.codebook {
            return Ok(json!({ "codes": codes(&c.root) }));
        }
        let cols: Vec<&Column> = o.data.columns.iter().skip(first).take(COLS).collect();
        let rows: Vec<Vec<Option<String>>> = (0..o.data.n_rows.min(ROWS)).map(|r| cols.iter().map(|c| shown(c, r)).collect()).collect();
        Ok(json!({ "columns": cols.iter().map(|c| json!([c.var.name, c.var.label])).collect::<Vec<_>>(), "rows": rows, "first": first, "of": o.data.columns.len(), "cases": o.data.n_rows, "page": COLS }))
    }

    fn folder(&self, s: &Saved, dir: &str, overwrite: bool) -> Result<Value> {
        let ctl = self.begin();
        let mut t = s.target()?;
        let files = folder::files(Path::new(dir), t.format)?;
        if files.is_empty() {
            return Err(Error::settings(format!("This folder has no files that can become {}.", t.format.name())));
        }
        t.overwrite = overwrite;
        t.write.ctl = ctl.clone();
        let read = ReadOptions { ctl: ctl.clone(), ..s.read_options()? };
        // Without a folder for the new files they go beside the old ones, never wherever the program was started.
        let out = Path::new(if s.output.file.is_empty() { dir } else { &s.output.file });
        let items = folder::convert(&files, out, &read, &Selection::default(), &t, |k, of, p| *held(&self.doing) = format!("{} of {of}: {}", k + 1, file_name(p)))?;
        *held(&self.made) = Some(out.to_path_buf());
        let rows: Vec<Value> = items
            .iter()
            .map(|i| match &i.result {
                Ok(d) => json!({ "from": file_name(&i.path), "to": file_name(&d.path), "sentence": sentence(&d.size, &d.findings, true), "findings": d.findings, "code": exit_code(&d.findings) }),
                Err(e) => json!({ "from": file_name(&i.path), "error": e.message }),
            })
            .collect();
        Ok(json!({ "sentence": folder::sentence(&items), "items": rows, "stopped": items.len() < files.len() || ctl.check().is_err(), "report": folder::report(&items) }))
    }
}

fn group(f: Format) -> &'static str {
    match f.group() {
        crate::format::Group::Statistics => "Statistics",
        crate::format::Group::Tables => "Spreadsheets and text",
        crate::format::Group::Qualitative => "Qualitative",
    }
}

/// A value as the preview shows it: the text or number, with its label, or the reason it is missing.
fn shown(c: &Column, r: usize) -> Option<String> {
    let v = c.cell(r).or_else(|| c.reasons.get(&(r as u32)).map(|l| format!(".{l}")))?;
    let key = match &c.data {
        ColumnData::Num(x) => Scalar::Num(x[r]),
        ColumnData::Text(_) => Scalar::Text(v.clone()),
    };
    let label = c.var.label_of(&key).or_else(|| c.reasons.get(&(r as u32)).and_then(|l| c.var.reason_labels.get(l)).map(String::as_str));
    let long: String = v.chars().take(200).collect();
    Some(label.map_or(long.clone(), |l| format!("{long} ({l})")))
}

fn codes(root: &Node) -> Vec<Value> {
    let all = codebook::codes(root);
    let mut depth = vec![0; all.len()];
    for (i, c) in all.iter().enumerate() {
        depth[i] = c.parent.map_or(0, |p| depth[p] + 1);
    }
    all.iter().zip(depth).take(5000).map(|(c, d)| json!({ "name": c.name, "depth": d, "color": c.color, "definition": c.definition, "group": !c.codable })).collect()
}

fn sources(p: &transfer_qda::Project) -> Vec<Value> {
    let kind = |n: &Node| match n.name.as_str() {
        "PDFSource" => "PDF",
        "PictureSource" => "Picture",
        "AudioSource" => "Sound",
        "VideoSource" => "Video",
        _ => "Text",
    };
    p.sources()
        .iter()
        .take(5000)
        .map(|n| {
            let mut c = 0;
            n.each(&mut |k| if schema::SELECTIONS.contains(&k.name.as_str()) { c += k.count("Coding") });
            json!({ "name": n.attr("name").unwrap_or("Without a name"), "kind": kind(n), "codings": c })
        })
        .collect()
}

fn free(out: &Path, t: &Target) -> PathBuf {
    let (s, e) = (stem(out), out.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default());
    (2..).map(|n| out.with_file_name(format!("{s}_{n}{e}"))).find(|p| in_the_way(p, t).is_empty()).expect("a free name")
}

/// Where a new file goes when the person has not said: the same folder and name, with the new ending. A name that would
/// fall on the file itself gets "-new".
fn place(from: &str, to: &str) -> Result<Value> {
    let (p, f) = (Path::new(from), crate::saved::word(to)?);
    let mut out = p.with_extension(f.ext());
    if out.to_string_lossy().eq_ignore_ascii_case(from) {
        out = p.with_file_name(format!("{}-new.{}", stem(p), f.ext()));
    }
    Ok(json!(out))
}

fn folder_files(dir: &str, to: &str) -> Result<Value> {
    let f = crate::saved::word(to)?;
    let files = folder::files(Path::new(dir), f)?;
    Ok(json!({ "files": files.iter().map(|p| file_name(p)).collect::<Vec<_>>(), "out": Path::new(dir).join(f.noun()) }))
}

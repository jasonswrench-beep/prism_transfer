//! Delimited text: finds the encoding, the delimiter and extra header rows; writes UTF-8 with a second file of labels.
//! From Prism Codebook's reader.

use crate::table;
use transfer_model::prep::Prep;
use transfer_model::*;

/// Decodes bytes to text, returning the text, the encoding and how many characters could not be read.
pub fn decode(b: &[u8], forced: Option<&str>) -> Result<(String, &'static str, usize)> {
    let enc = match forced {
        Some(n) => encoding_rs::Encoding::for_label(n.trim().as_bytes()).ok_or_else(|| Error::settings(format!("\"{n}\" is not an encoding this program knows. Try UTF-8 or windows-1252.")))?,
        None => match encoding_rs::Encoding::for_bom(b) {
            Some((e, _)) => e,
            None if std::str::from_utf8(b).is_ok() => encoding_rs::UTF_8,
            // UTF-16 without a mark: every other byte of plain text is zero.
            None if b.len() > 3 && b.iter().skip(1).step_by(2).take(200).all(|c| *c == 0) => encoding_rs::UTF_16LE,
            None => encoding_rs::WINDOWS_1252,
        },
    };
    let (t, e, bad) = enc.decode(b);
    let n = if bad { t.matches('\u{FFFD}').count() } else { 0 };
    Ok((t.into_owned(), e.name(), n))
}

/// Splits text into records. A field in double quotes may hold delimiters, line breaks and doubled quotes. A line with
/// nothing on it is a record with no fields. `limit` stops after that many records.
pub fn parse(text: &str, delim: char, limit: usize) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    // `touched`: something of this field has been seen, quotes included.
    let (mut quoted, mut touched) = (false, false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c != '"' {
                field.push(c);
            } else if chars.peek() == Some(&'"') {
                field.push('"');
                chars.next();
            } else {
                quoted = false;
            }
        } else if c == '"' && !touched {
            (quoted, touched) = (true, true);
        } else if c == delim {
            row.push(std::mem::take(&mut field));
            touched = false;
        } else if c == '\r' || c == '\n' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            if touched || !row.is_empty() {
                row.push(std::mem::take(&mut field));
            }
            rows.push(std::mem::take(&mut row));
            touched = false;
            if rows.len() >= limit {
                return rows;
            }
        } else {
            field.push(c);
            touched = true;
        }
    }
    if touched || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

/// Picks the delimiter that splits the first lines into the same number of fields, more than one.
pub fn detect_delimiter(text: &str) -> char {
    let mut best = (',', 1usize, false);
    for d in [',', ';', '\t', '|'] {
        let mut rows = parse(text, d, 40);
        rows.retain(|r| !r.is_empty());
        let n = rows.first().map_or(0, Vec::len);
        let even = rows.iter().all(|r| r.len() == n);
        if n > 1 && ((even && !best.2) || (even == best.2 && n > best.1)) {
            best = (d, n, even);
        }
    }
    best.0
}

pub fn read(b: &[u8], o: &ReadOptions) -> Result<Dataset> {
    read_with(b, o, None)
}

/// Reads the data with the rows of the labels file beside them, if there is one.
pub fn read_with(b: &[u8], o: &ReadOptions, labels: Option<&[Vec<String>]>) -> Result<Dataset> {
    let told = labels.map(table::told).unwrap_or_default();
    let (text, enc, bad) = decode(b, o.encoding.as_deref())?;
    if text.contains('\0') {
        return Err(Error::damaged("This is not a text file, so it cannot be read as delimited text."));
    }
    let delim = o.delimiter.unwrap_or_else(|| detect_delimiter(&text));
    let mut rows = parse(&text, delim, usize::MAX);
    drop(text);
    o.ctl.check()?;
    let lead = rows.iter().take_while(|r| r.is_empty()).count();
    rows.drain(..lead);
    while rows.last().is_some_and(Vec::is_empty) {
        rows.pop();
    }
    if rows.is_empty() {
        return Err(Error::damaged("This file is empty."));
    }
    let mut ds = Dataset::default();
    if bad > 0 {
        ds.notes.push(text::unreadable(bad, enc));
    }
    let top: Vec<Vec<String>> = rows.iter().take(500).cloned().collect();
    let (n_head, note) = table::header_rows(&top, o.header_rows.or(labels.map(|_| 1)));
    if n_head > rows.len() {
        return Err(Error::settings(format!("This file has {}, fewer than the number of header rows chosen.", table::rows_word(rows.len()))));
    }
    ds.notes.extend(note);
    let data = rows.split_off(n_head);
    let cols = if n_head == 0 { data.iter().map(Vec::len).max().unwrap_or(0) } else { rows[0].len() };
    let (vars, note) = table::heads(&top, n_head, cols);
    ds.notes.extend(note);
    check_cells(data.len(), cols)?;
    let mut cells: Vec<Vec<Option<String>>> = vec![Vec::with_capacity(data.len()); cols];
    let (mut long, mut short, mut blank) = (0, 0, 0);
    let mut empty_end = 0;
    for r in data {
        // A line with nothing on it is a missing case only where there is one column.
        if r.is_empty() && cols > 1 {
            blank += 1;
            continue;
        }
        long += usize::from(r.iter().skip(cols).any(|c| !c.is_empty()));
        short += usize::from(r.len() < cols && cols > 1);
        empty_end = if r.iter().all(String::is_empty) && cols > 1 { empty_end + 1 } else { 0 };
        let mut f = r.into_iter();
        for c in &mut cells {
            c.push(f.next().filter(|v| !v.is_empty()));
        }
    }
    let rows_there = cells.first().map_or(0, Vec::len);
    if !o.raw && empty_end > 0 && told.cases != Some(rows_there) {
        cells.iter_mut().for_each(|c| c.truncate(c.len() - empty_end));
        blank += empty_end;
        short -= short.min(empty_end);
    }
    for (n, what) in [(blank, "Rows with nothing in them were left out"), (short, "Rows with fewer fields than there are names. The fields not there are missing")] {
        if n > 0 {
            ds.notes.push(Finding::changed_all(Topic::Structure, what, n));
        }
    }
    if long > 0 {
        ds.notes.push(Finding::lost_all(Topic::Structure, "Extra fields in rows that have more fields than there are names", long));
    }
    ds.n_rows = cells.first().map_or(0, Vec::len);
    for (k, (v, c)) in vars.into_iter().zip(cells).enumerate() {
        o.ctl.step(k * 1024, cols * 1024)?;
        ds.columns.push(match told.types.get(&v.name) {
            _ if o.raw => Column::new(v, ColumnData::Text(c)),
            Some(t) => table::as_type(v, c, *t, &mut ds.notes),
            None => table::typed(v, c, delim == ';', &mut ds.notes),
        });
    }
    if let Some(l) = labels {
        table::apply_labels(&mut ds, l);
    }
    Ok(ds)
}

pub fn prepare(ds: &Dataset, o: &WriteOptions) -> Prep {
    let mut p = Prep::new(ds, "delimited text", o.choices);
    p.list_extras(false);
    p.drop_letters();
    p.numbers(f64::MAX);
    p.blank_text(false);
    finish_labels(&mut p, o, "a second file");
    p
}

/// The findings for labels that go in a file or sheet beside the data, or nowhere.
pub fn finish_labels(p: &mut Prep, o: &WriteOptions, place: &str) {
    let has_file = !p.ds.label.is_empty();
    if has_file {
        p.file_label(0, prep::Unit::Chars);
    }
    let n = table::label_rows(&p.ds).len();
    if n == 0 {
        return;
    }
    if o.labels_file {
        p.findings.push(Finding::changed_all(Topic::Labels, format!("Labels, levels and missing codes go in {place}. The data hold the codes themselves"), n));
    } else {
        for c in &mut p.ds.columns {
            c.var.label.clear();
            c.var.level = None;
            c.var.value_labels.clear();
            c.var.missing = Missing::default();
        }
        // Without the list, a reader goes by what the cells hold.
        if p.target == "Excel" {
            let empty = |ds: &Dataset, r: usize| ds.columns.iter().all(|c| c.cell(r).is_none());
            let mut end = p.ds.n_rows;
            while end > 0 && empty(&p.ds, end - 1) {
                end -= 1;
            }
            if end < p.ds.n_rows {
                p.findings.push(Finding::lost_all(Topic::Structure, "Empty cases at the end", p.ds.n_rows - end));
                p.ds.keep_rows(&(0..end).collect::<Vec<_>>());
            }
            for c in &mut p.ds.columns {
                let none = (0..end).all(|r| c.cell(r).is_none());
                if let ColumnData::Num(x) = &mut c.data {
                    if !none && c.var.var_type == VarType::DateTime && x.iter().all(|x| x.is_nan() || x % dates::DAY == 0.0) {
                        x.iter_mut().for_each(|x| *x /= dates::DAY);
                        c.var.var_type = VarType::Date;
                    }
                }
                if none {
                    c.var.var_type = VarType::Number;
                    c.data = ColumnData::Num(vec![f64::NAN; end]);
                }
            }
        }
        p.findings.push(Finding::lost_all(Topic::Labels, "Labels, levels and missing codes, because their file was switched off. The data hold the codes themselves", n));
    }
}

fn put(out: &mut String, s: &str, delim: char, alone: bool) {
    let quote = s.contains([delim, '"', '\n', '\r']) || s.starts_with([' ', '\t']) || s.ends_with([' ', '\t']) || (alone && s.is_empty());
    if quote {
        out.push('"');
        out.push_str(&s.replace('"', "\"\""));
        out.push('"');
    } else {
        out.push_str(s);
    }
}

/// Writes the data, and the labels as a second file when there are any.
pub fn write(ds: &Dataset, o: &WriteOptions) -> Result<Output> {
    let d = o.delimiter;
    let mut s = String::new();
    let alone = ds.columns.len() == 1;
    for (k, c) in ds.columns.iter().enumerate() {
        if k > 0 {
            s.push(d);
        }
        put(&mut s, &c.var.name, d, alone);
    }
    s.push_str("\r\n");
    for r in 0..ds.n_rows {
        o.ctl.step(r, ds.n_rows)?;
        for (k, c) in ds.columns.iter().enumerate() {
            if k > 0 {
                s.push(d);
            }
            match &c.data {
                ColumnData::Text(v) => put(&mut s, v[r].as_deref().unwrap_or(""), d, alone),
                ColumnData::Num(_) => put(&mut s, &c.cell(r).unwrap_or_default(), d, alone),
            }
        }
        s.push_str("\r\n");
    }
    let mut out = Output { main: s.into_bytes(), beside: Vec::new() };
    let rows = table::label_rows(ds);
    if !rows.is_empty() {
        let mut s = table::LABEL_HEAD.join(",") + "\r\n";
        for (name, kind, value, label) in rows {
            for (k, t) in [name.as_str(), kind, &value.map_or_else(String::new, |v| v.display()), &label].into_iter().enumerate() {
                if k > 0 {
                    s.push(',');
                }
                put(&mut s, t, ',', false);
            }
            s.push_str("\r\n");
        }
        out.beside.push((format!("{}-labels.csv", o.stem), s.into_bytes()));
    }
    Ok(out)
}

/// The rows of a labels file this program wrote, or `None` for any other file.
pub fn label_file(b: &[u8]) -> Option<Vec<Vec<String>>> {
    let mut rows = parse(std::str::from_utf8(b).ok()?, ',', usize::MAX);
    (rows.first()?.iter().eq(table::LABEL_HEAD.iter())).then(|| rows.split_off(1))
}

/// Compares a written file with what was meant, cell by cell as text.
pub fn verify(want: &Dataset, main: &[u8], o: &WriteOptions) -> Result<Vec<String>> {
    let got = read(main, &ReadOptions { delimiter: Some(o.delimiter), encoding: Some("utf-8".into()), header_rows: Some(1), raw: true, ..Default::default() })?;
    let mut w = Dataset { n_rows: want.n_rows, ..Default::default() };
    for c in &want.columns {
        w.columns.push(Column::text(&c.var.name, (0..want.n_rows).map(|r| c.cell(r)).collect()));
    }
    Ok(compare::diff(&w, &got, compare::Exact { dictionary: false, levels: false }))
}

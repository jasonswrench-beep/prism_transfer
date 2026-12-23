//! Workbooks. Reads .xlsx, .xlsm, .xlsb, .xls and .ods with calamine; writes .xlsx with rust_xlsxwriter, with labels on
//! a second sheet named Labels. From Prism Codebook.

use crate::{csv, table};
use calamine::{open_workbook_auto_from_rs, Data, Reader, Sheets};
use rust_xlsxwriter::{DocProperties, ExcelDateTime, Format, Workbook, XlsxError};
use std::io::Cursor;
use transfer_model::dates::{days_from_civil, DAY};
use transfer_model::prep::{Prep, Unit};
use transfer_model::*;

/// Days from 30 December 1899, where Excel counts from, to 1 January 1970.
const DAYS_1900: f64 = 25_569.0;
/// 1 March 1900, the first day Excel and the calendar agree on.
const FIRST: f64 = -25_508.0;

fn open(b: &[u8]) -> Result<Sheets<Cursor<&[u8]>>> {
    if b.starts_with(b"PK") {
        crate::guard_zip(b)?;
    }
    open_workbook_auto_from_rs(Cursor::new(b)).map_err(|e| {
        let e = e.to_string();
        if e.to_lowercase().contains("password") {
            Error::unsupported("This workbook has a password. Open it in Excel, take the password off, save it, then open it here.")
        } else {
            Error::damaged("This workbook cannot be read. It may be damaged. Open it in Excel, save it again as .xlsx, then try once more.")
        }
    })
}

pub fn sheets(b: &[u8]) -> Result<Vec<String>> {
    Ok(open(b)?.sheet_names())
}

/// What a cell holds, with dates in the model's units.
enum Cell {
    Empty,
    Num(f64),
    Text(String),
    Bool(bool),
    Day(f64),
    Moment(f64),
    Clock(f64),
    Error,
}

fn cell(d: &Data) -> Cell {
    match d {
        Data::Empty => Cell::Empty,
        Data::Int(i) => Cell::Num(*i as f64),
        Data::Float(x) => Cell::Num(*x),
        Data::String(s) if s.is_empty() => Cell::Empty,
        Data::String(s) => Cell::Text(s.clone()),
        Data::Bool(b) => Cell::Bool(*b),
        Data::DateTime(t) if t.is_datetime() => {
            let x = t.as_f64();
            if (0.0..1.0).contains(&x) {
                return Cell::Clock((x * DAY * 1000.0).round() / 1000.0);
            }
            let (y, m, d, h, mi, s, ms) = t.to_ymd_hms_milli();
            let day = days_from_civil(i64::from(y), i64::from(m), i64::from(d)) as f64;
            let secs = f64::from(h) * 3600.0 + f64::from(mi) * 60.0 + f64::from(s) + f64::from(ms) / 1000.0;
            if secs == 0.0 { Cell::Day(day) } else { Cell::Moment(day * DAY + secs) }
        }
        Data::DateTime(t) => Cell::Clock((t.as_f64() * DAY * 1000.0).round() / 1000.0),
        Data::DateTimeIso(s) => match (dates::parse_date(s), dates::parse_datetime(s)) {
            (Some(d), _) => Cell::Day(d),
            (_, Some(t)) => Cell::Moment(t),
            _ => Cell::Text(s.clone()),
        },
        Data::DurationIso(s) => duration(s).map_or_else(|| Cell::Text(s.clone()), Cell::Clock),
        Data::Error(_) => Cell::Error,
    }
}

/// `PT07H30M00S` as seconds.
fn duration(s: &str) -> Option<f64> {
    let (h, r) = s.strip_prefix("PT")?.split_once('H')?;
    let (m, r) = r.split_once('M')?;
    Some(h.parse::<f64>().ok()? * 3600.0 + m.parse::<f64>().ok()? * 60.0 + r.strip_suffix('S')?.replace(',', ".").parse::<f64>().ok()?)
}

fn show(c: &Cell) -> Option<String> {
    match c {
        Cell::Empty | Cell::Error => None,
        Cell::Num(x) => Some(fmt_num(*x)),
        Cell::Text(s) => Some(s.clone()),
        Cell::Bool(b) => Some(if *b { "TRUE" } else { "FALSE" }.into()),
        Cell::Day(x) => Some(dates::show(VarType::Date, *x)),
        Cell::Moment(x) => Some(dates::show(VarType::DateTime, *x)),
        Cell::Clock(x) => Some(dates::show(VarType::Time, *x)),
    }
}

pub fn read(b: &[u8], o: &ReadOptions) -> Result<Dataset> {
    let mut wb = open(b)?;
    let names = wb.sheet_names();
    let name = match &o.sheet {
        Some(s) => names.iter().find(|n| *n == s).cloned().ok_or_else(|| Error::settings(format!("This workbook has no sheet named \"{s}\". Its sheets are {}.", prep::series(&names))))?,
        None => names.first().cloned().ok_or_else(|| Error::damaged("This workbook has no sheets."))?,
    };
    let unreadable = |_| Error::damaged(format!("The sheet \"{name}\" cannot be read. Open the workbook in Excel, save it again as .xlsx, then try once more."));
    // The labels this program puts on a second sheet say what the cells alone cannot.
    let labels: Option<Vec<Vec<String>>> = if names.first() == Some(&name) && names.iter().any(|n| n == "Labels") {
        let r = wb.worksheet_range("Labels").map_err(unreadable)?;
        let mut rows: Vec<Vec<String>> = r.rows().map(|r| r.iter().map(|c| show(&cell(c)).unwrap_or_default()).collect()).collect();
        rows.first().is_some_and(|r| r.iter().eq(table::LABEL_HEAD.iter())).then(|| rows.split_off(1))
    } else {
        None
    };
    let told = labels.as_deref().map(table::told).unwrap_or_default();
    let range = wb.worksheet_range(&name).map_err(unreadable)?;
    let mut rows: Vec<&[Data]> = range.rows().collect();
    let blank = |r: &&[Data]| r.iter().all(|c| matches!(cell(c), Cell::Empty));
    let lead = rows.iter().take_while(|r| blank(r)).count();
    rows.drain(..lead);
    while rows.last().is_some_and(blank) {
        rows.pop();
    }
    if rows.is_empty() {
        return Err(Error::unsupported(format!("The sheet \"{name}\" is empty. Choose another sheet under More options.")));
    }
    let cols = range.width();
    let top: Vec<Vec<String>> = rows.iter().take(500).map(|r| r.iter().map(|c| show(&cell(c)).unwrap_or_default()).collect()).collect();
    let mut ds = Dataset::default();
    let (n_head, note) = table::header_rows(&top, o.header_rows.or(labels.as_ref().map(|_| 1)));
    ds.notes.extend(note);
    if n_head > rows.len() {
        return Err(Error::settings(format!("This sheet has {}, fewer than the number of header rows chosen.", table::rows_word(rows.len()))));
    }
    let (vars, note) = table::heads(&top, n_head, cols);
    ds.notes.extend(note);
    let data = &rows[n_head..];
    ds.n_rows = told.cases.filter(|n| *n <= 1_048_575).unwrap_or(0).max(data.len());
    check_cells(ds.n_rows, cols)?;
    let mut errors = 0;
    for (k, mut var) in vars.into_iter().enumerate() {
        o.ctl.step(k * 1024, cols * 1024)?;
        let cells: Vec<Cell> = (0..ds.n_rows).map(|r| data.get(r).and_then(|r| r.get(k)).map_or(Cell::Empty, cell)).collect();
        // Counts of numbers, text, true or false, days, moments and clocks.
        let mut n = [0usize; 6];
        for c in &cells {
            match c {
                Cell::Empty => {}
                Cell::Num(_) => n[0] += 1,
                Cell::Text(_) => n[1] += 1,
                Cell::Bool(_) => n[2] += 1,
                Cell::Day(_) => n[3] += 1,
                Cell::Moment(_) => n[4] += 1,
                Cell::Clock(_) => n[5] += 1,
                Cell::Error => errors += 1,
            }
        }
        // A column with nothing in it, not even a name, is only formatting.
        if n == [0; 6] && top.iter().take(n_head).all(|r| r.get(k).is_none_or(String::is_empty)) {
            continue;
        }
        let total: usize = n.iter().sum();
        let t = if n[0] == total || n[2] == total {
            VarType::Number
        } else if n[3] == total {
            VarType::Date
        } else if n[3] + n[4] == total {
            VarType::DateTime
        } else if n[5] == total {
            VarType::Time
        } else {
            VarType::Text
        };
        let t = match told.types.get(&var.name) {
            Some(VarType::DateTime) if t == VarType::Date => VarType::DateTime,
            Some(known) if total == 0 => *known,
            _ => t,
        };
        var.var_type = t;
        let data = if t == VarType::Text {
            if n[1] < total {
                ds.notes.push(Finding::changed(Topic::Text, &var.name, "A column that mixes text with numbers or dates was read as text", total - n[1]));
            }
            ColumnData::Text(cells.iter().map(show).collect())
        } else {
            ColumnData::Num(
                cells
                    .iter()
                    .map(|c| match c {
                        Cell::Num(x) | Cell::Clock(x) | Cell::Moment(x) => *x,
                        Cell::Bool(b) => f64::from(*b),
                        Cell::Day(x) if t == VarType::DateTime => x * DAY,
                        Cell::Day(x) => *x,
                        _ => f64::NAN,
                    })
                    .collect(),
            )
        };
        if n[2] > 0 && t == VarType::Number {
            var.value_labels = crate::yes_no();
            var.level = Some(Level::Nominal);
            ds.notes.push(Finding::changed(Topic::Other, &var.name, "TRUE and FALSE became 1 and 0 with labels", 1));
        }
        ds.columns.push(Column::new(var, data));
    }
    if errors > 0 {
        ds.notes.push(Finding::changed_all(Topic::Missing, "Cells that show an error (such as #DIV/0!) were read as missing", errors));
    }
    if let Some(l) = labels {
        ds.columns.iter_mut().for_each(|c| c.var.value_labels.clear());
        table::apply_labels(&mut ds, &l);
    }
    Ok(ds)
}

pub fn prepare(ds: &Dataset, o: &WriteOptions) -> Prep {
    let mut p = Prep::new(ds, "Excel", o.choices);
    p.list_extras(false);
    p.drop_letters();
    p.numbers(f64::MAX);
    p.blank_text(false);
    p.milliseconds();
    // Excel's calendar starts in 1900, and its times cannot be negative.
    p.dates_to_text(|c| {
        let ok = |x: f64| match c.var.var_type {
            VarType::Date => (FIRST..=2_932_896.0).contains(&x),
            VarType::DateTime => (FIRST..=2_932_896.0).contains(&(x / DAY)),
            _ => (0.0..1e9).contains(&x),
        };
        !c.nums().unwrap_or(&[]).iter().all(|x| x.is_nan() || ok(*x))
    });
    p.long_text(32_767, Unit::Chars);
    csv::finish_labels(&mut p, o, "a second sheet named Labels");
    p
}

fn wrong(e: XlsxError) -> Error {
    Error::unsupported(format!("Excel cannot hold these data: {e}."))
}

pub fn write(ds: &Dataset, o: &WriteOptions) -> Result<Vec<u8>> {
    if ds.n_rows > 1_048_575 || ds.columns.len() > 16_384 {
        return Err(Error::unsupported("An Excel sheet holds 1,048,575 cases and 16,384 variables, and this file has more. Choose another format, or choose fewer under More options."));
    }
    let mut wb = Workbook::new();
    let made = ExcelDateTime::from_timestamp(o.stamp.clamp(0.0, 2e11) as i64).map_err(wrong)?;
    wb.set_properties(&DocProperties::new().set_creation_datetime(&made));
    let bold = Format::new().set_bold();
    let f = |s: &str| Format::new().set_num_format(s);
    let (day, moment, clock, long) = (f("yyyy-mm-dd"), f("yyyy-mm-dd hh:mm:ss"), f("hh:mm:ss"), f("[h]:mm:ss"));
    let ws = wb.add_worksheet();
    ws.set_name("Data").map_err(wrong)?;
    ws.set_freeze_panes(1, 0).map_err(wrong)?;
    for (k, c) in ds.columns.iter().enumerate() {
        o.ctl.step(k * 1024, ds.columns.len() * 1024)?;
        let k = k as u16;
        ws.write_string_with_format(0, k, text::cut_chars(&c.var.name, 32_767), &bold).map_err(wrong)?;
        match &c.data {
            ColumnData::Text(v) => {
                for (r, t) in v.iter().enumerate() {
                    if let Some(t) = t {
                        ws.write_string(r as u32 + 1, k, t).map_err(wrong)?;
                    }
                }
            }
            ColumnData::Num(v) => {
                let over = v.iter().any(|x| *x >= DAY);
                let (unit, shift, fm) = match c.var.var_type {
                    VarType::Date => (1.0, DAYS_1900, Some(&day)),
                    VarType::DateTime => (DAY, DAYS_1900, Some(&moment)),
                    VarType::Time => (DAY, 0.0, Some(if over { &long } else { &clock })),
                    _ => (1.0, 0.0, None),
                };
                // Excel shows ######## for a date wider than its column.
                if fm.is_some() {
                    ws.set_column_width(k, if c.var.var_type == VarType::DateTime { 20.0 } else { 12.0 }).map_err(wrong)?;
                }
                for (r, x) in v.iter().enumerate().filter(|(_, x)| !x.is_nan()) {
                    let r = r as u32 + 1;
                    match fm {
                        Some(fm) => ws.write_number_with_format(r, k, x / unit + shift, fm).map_err(wrong)?,
                        None => ws.write_number(r, k, *x).map_err(wrong)?,
                    };
                }
            }
        }
    }
    let rows = table::label_rows(ds);
    if !rows.is_empty() {
        let ws = wb.add_worksheet();
        ws.set_name("Labels").map_err(wrong)?;
        ws.set_freeze_panes(1, 0).map_err(wrong)?;
        for (k, h) in table::LABEL_HEAD.iter().enumerate() {
            ws.write_string_with_format(0, k as u16, *h, &bold).map_err(wrong)?;
        }
        for (r, (name, kind, value, label)) in rows.iter().enumerate() {
            let r = r as u32 + 1;
            ws.write_string(r, 0, name).map_err(wrong)?;
            ws.write_string(r, 1, *kind).map_err(wrong)?;
            match value {
                Some(Scalar::Num(x)) => drop(ws.write_number(r, 2, *x).map_err(wrong)?),
                Some(Scalar::Text(t)) => drop(ws.write_string(r, 2, t).map_err(wrong)?),
                None => {}
            }
            ws.write_string(r, 3, text::cut_chars(label, 32_767)).map_err(wrong)?;
        }
    }
    wb.save_to_buffer().map_err(wrong)
}

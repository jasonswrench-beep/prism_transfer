//! The data of a JASP file (version 0.17 and later): an archive whose `internal.sqlite` holds the columns. Each cell is
//! stored twice, as a number and as a key into the column's labels, whose `originalValueJson` is the value as it was
//! entered. From Prism Statistics's reader.

use rusqlite::{types::Value as Sql, Connection, OpenFlags};
use serde_json::Value as J;
use std::collections::HashMap;
use transfer_model::*;

#[derive(Clone)]
enum Orig {
    Num(f64),
    Text(String),
}

fn strings(j: Option<&str>) -> Option<Vec<String>> {
    let v: J = serde_json::from_str(j?).ok()?;
    Some(v.get("strings")?.as_array()?.iter().filter_map(|s| s.as_str().map(str::to_string)).collect())
}

pub fn read(b: &[u8], o: &ReadOptions) -> Result<Dataset> {
    let mut zip = crate::guard_zip(b)?;
    let db = crate::unzip(&mut zip, "internal.sqlite")?
        .ok_or_else(|| Error::unsupported("This .jasp file was saved by a version older than 0.17. Open it in a current version of JASP and save it again, then open it here."))?;
    // SQLite reads from a file, so the database goes to a temporary one, deleted afterwards. A read-only look through
    // `immutable` keeps SQLite from making files beside it.
    let io = |e| Error::io("A temporary file could not be made", e);
    let mut tmp = tempfile::Builder::new().prefix("prism-transfer-").suffix(".sqlite").tempfile().map_err(io)?;
    std::io::Write::write_all(&mut tmp, &db).map_err(io)?;
    let path = tmp.into_temp_path();
    let r = read_db(&path, o);
    drop(path);
    match r {
        Ok(d) => d,
        Err(_) => Err(Error::damaged("The data in this .jasp file cannot be read. It may be damaged. Open it in JASP and save it again, or export the data as CSV.")),
    }
}

fn read_db(path: &std::path::Path, o: &ReadOptions) -> rusqlite::Result<Result<Dataset>> {
    let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    // The file is not trusted: nothing in its schema may run functions with side effects.
    c.pragma_update(None, "trusted_schema", "OFF")?;
    c.set_db_config(rusqlite::config::DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
    let (id, empty): (i64, Option<String>) = c.query_row("SELECT id, emptyValuesJson FROM DataSets ORDER BY id LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let empty_all = strings(empty.as_deref()).unwrap_or_default();
    let table = format!("DataSet_{id}");
    struct Col {
        id: i64,
        name: String,
        title: String,
        kind: String,
        empty: Option<Vec<String>>,
        computed: bool,
    }
    let mut q = c.prepare("SELECT id, name, title, columnType, emptyValuesJson, codeType FROM Columns WHERE dataSet = ?1 ORDER BY colIdx")?;
    let cols: Vec<Col> = q
        .query_map([id], |r| {
            let ev: Option<String> = r.get(4)?;
            let custom = ev.as_deref().and_then(|s| serde_json::from_str::<J>(s).ok()).is_some_and(|v| v.get("custom").and_then(J::as_bool) == Some(true));
            let text = |k| r.get::<_, Option<String>>(k).map(Option::unwrap_or_default);
            Ok(Col { id: r.get(0)?, name: text(1)?, title: text(2)?, kind: text(3)?, empty: strings(ev.as_deref()).filter(|_| custom), computed: !text(5)?.is_empty() })
        })?
        .collect::<rusqlite::Result<_>>()?;
    let rows: i64 = c.query_row(&format!("SELECT COUNT(*) FROM \"{table}\""), [], |r| r.get(0))?;
    if let Err(e) = check_cells(rows as usize, cols.len()) {
        return Ok(Err(e));
    }
    let mut ds = Dataset { n_rows: rows as usize, ..Default::default() };
    let hidden: i64 = c.query_row(&format!("SELECT COUNT(*) FROM \"{table}\" WHERE Filter_1 = 0"), [], |r| r.get(0)).unwrap_or(0);
    if hidden > 0 {
        ds.notes.push(Finding::lost_all(Topic::Other, "The filter that hid some cases. Every case is kept", hidden as usize));
    }
    let computed = cols.iter().filter(|c| c.computed).count();
    if computed > 0 {
        ds.notes.push(Finding::changed_all(Topic::Other, "Computed columns became plain values", computed));
    }
    for (k, col) in cols.iter().enumerate() {
        if let Err(e) = o.ctl.step(k * 1024, cols.len() * 1024) {
            return Ok(Err(e));
        }
        let empty = col.empty.as_ref().unwrap_or(&empty_all);
        let mut q = c.prepare("SELECT value, label, originalValueJson FROM Labels WHERE columnId = ?1 ORDER BY ordering")?;
        let mut labels: Vec<(String, Orig)> = Vec::new();
        let mut by_key: HashMap<i64, usize> = HashMap::new();
        for r in q.query_map([col.id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?.unwrap_or_default(), r.get::<_, Option<String>>(2)?.unwrap_or_default())))? {
            let (key, label, orig) = r?;
            let orig = match serde_json::from_str::<J>(&orig) {
                Ok(J::Number(n)) => n.as_f64().map_or_else(|| Orig::Text(n.to_string()), Orig::Num),
                Ok(J::String(s)) => Orig::Text(s),
                _ => Orig::Text(orig.trim().to_string()),
            };
            by_key.entry(key).or_insert(labels.len());
            labels.push((label, orig));
        }
        let mut cells: Vec<Option<Orig>> = Vec::with_capacity(ds.n_rows);
        let mut q = c.prepare(&format!("SELECT \"Column_{0}_DBL\", \"Column_{0}_INT\" FROM \"{table}\" ORDER BY rowNumber", col.id))?;
        for r in q.query_map([], |r| Ok((r.get::<_, Sql>(0)?, r.get::<_, Option<i64>>(1)?)))? {
            let (dbl, key) = r?;
            cells.push(match key.filter(|k| *k != -1).and_then(|k| by_key.get(&k)).map(|i| &labels[*i].1) {
                Some(Orig::Text(t)) if t.is_empty() || empty.contains(t) => None,
                Some(v) => Some(v.clone()),
                None => match dbl {
                    Sql::Real(x) if x.is_finite() => Some(Orig::Num(x)),
                    Sql::Integer(x) => Some(Orig::Num(x as f64)),
                    _ => None,
                },
            });
        }
        let numeric = cells.iter().flatten().all(|v| matches!(v, Orig::Num(_)));
        let mut v = Variable::new(&col.name, if numeric { VarType::Number } else { VarType::Text });
        if col.title.trim() != col.name {
            v.label = col.title.trim().to_string();
        }
        v.level = match col.kind.as_str() {
            "scale" if numeric => Some(Level::Scale),
            "ordinal" => Some(Level::Ordinal),
            "nominal" | "nominalText" => Some(Level::Nominal),
            _ => None,
        };
        let plain = |v: &Orig| match v {
            Orig::Num(x) => fmt_num(*x),
            Orig::Text(t) => t.clone(),
        };
        for (label, orig) in labels {
            if label.is_empty() || label == plain(&orig) {
                continue;
            }
            let value = if numeric { if let Orig::Num(x) = orig { Scalar::Num(x) } else { continue } } else { Scalar::Text(plain(&orig)) };
            v.value_labels.push(ValueLabel { value, label });
        }
        let data = if numeric {
            ColumnData::Num(cells.iter().map(|c| if let Some(Orig::Num(x)) = c { *x } else { f64::NAN }).collect())
        } else {
            ColumnData::Text(cells.iter().map(|c| c.as_ref().map(plain)).collect())
        };
        ds.columns.push(Column::new(v, data));
    }
    Ok(Ok(ds))
}

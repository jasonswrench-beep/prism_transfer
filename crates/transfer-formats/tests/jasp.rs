//! A small .jasp file laid out as JASP 0.19 lays one out: an archive holding `internal.sqlite`.
mod common;
use std::io::Write;
use transfer_formats::jasp;
use transfer_model::*;

fn zipped(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (n, b) in files {
        z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(b).unwrap();
    }
    z.finish().unwrap().into_inner()
}

fn database() -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("a.sqlite");
    let c = rusqlite::Connection::open(&db).unwrap();
    c.execute_batch(
        r#"
        CREATE TABLE DataSets (id INTEGER PRIMARY KEY, dataFilePath TEXT, emptyValuesJson TEXT);
        CREATE TABLE Columns (id INTEGER PRIMARY KEY, dataSet INT, name TEXT, title TEXT, columnType TEXT, colIdx INT, codeType TEXT NULL, emptyValuesJson TEXT);
        CREATE TABLE Labels (id INTEGER PRIMARY KEY, columnId INT, value INT, ordering INT, label TEXT, originalValueJson TEXT);
        INSERT INTO DataSets VALUES (1, '', '{"custom": true, "strings": [".", "NA"]}');
        INSERT INTO Columns (id, dataSet, name, title, columnType, colIdx, codeType) VALUES
            (1, 1, 'score', 'Quiz score', 'scale', 0, ''), (2, 1, 'group', 'group', 'nominal', 1, ''), (3, 1, 'sex', 'sex', 'ordinal', 2, 'rCode');
        INSERT INTO Labels (columnId, value, ordering, label, originalValueJson) VALUES
            (2, 1, 0, 'Control', '1'), (2, 2, 1, 'Treatment', '2'), (3, 0, 0, 'Female', '"F"'), (3, 1, 1, 'M', '"M"'), (3, 2, 2, 'NA', '"NA"');
        CREATE TABLE DataSet_1 (rowNumber INTEGER PRIMARY KEY, Filter_1 INT, Column_1_DBL REAL, Column_1_INT INT, Column_2_DBL REAL, Column_2_INT INT, Column_3_DBL REAL, Column_3_INT INT);
        INSERT INTO DataSet_1 VALUES (1, 1, 4.5, -1, 1.0, 1, 'nan', 0), (2, 1, 'nan', -1, 2.0, 2, 'nan', 1), (3, 0, 3.25, -1, 'nan', -1, 'nan', 2), (4, 1, 5.0, -1, 2.0, 2, 'nan', 1);
        "#,
    )
    .unwrap();
    drop(c);
    std::fs::read(db).unwrap()
}

#[test]
fn values_labels_and_empty_cells() {
    let ds = jasp::read(&zipped(&[("manifest.json", b"{}"), ("internal.sqlite", &database())]), &ReadOptions::default()).unwrap();
    let cells = |k: usize| (0..4).map(|r| ds.columns[k].cell(r).unwrap_or_else(|| "-".into())).collect::<Vec<_>>();
    assert_eq!(cells(0), ["4.5", "-", "3.25", "5"]);
    assert_eq!(cells(1), ["1", "2", "-", "2"]);
    assert_eq!(cells(2), ["F", "M", "-", "M"]);
    let v = |k: usize| &ds.columns[k].var;
    assert_eq!((v(0).label.as_str(), v(1).label.as_str()), ("Quiz score", ""));
    assert_eq!((v(0).level, v(1).level, v(2).level), (Some(Level::Scale), Some(Level::Nominal), Some(Level::Ordinal)));
    assert_eq!(v(1).value_labels.iter().map(|l| l.label.as_str()).collect::<Vec<_>>(), ["Control", "Treatment"]);
    assert_eq!(v(2).value_labels, [ValueLabel { value: Scalar::Text("F".into()), label: "Female".into() }]);
    assert!(ds.notes.iter().any(|f| f.what.contains("filter")) && ds.notes.iter().any(|f| f.what.contains("Computed")));
}

#[test]
fn old_and_damaged_files_are_refused_plainly() {
    let e = jasp::read(&zipped(&[("manifest.json", b"{}")]), &ReadOptions::default()).unwrap_err();
    assert!(e.to_string().contains("older than 0.17"));
    assert!(jasp::read(b"nope", &ReadOptions::default()).is_err());
    let db = database();
    // Fewer tries than other formats: each one goes through a file on the disk.
    for k in 0..60 {
        let mut b = db.clone();
        for j in 0..20 {
            let at = (k * 7919 + j * 104_729) % b.len();
            b[at] = b[at].wrapping_add((k * 31 + j) as u8 | 1);
        }
        drop(jasp::read(&zipped(&[("internal.sqlite", &b[..b.len() - k * 40])]), &ReadOptions::default()));
    }
}

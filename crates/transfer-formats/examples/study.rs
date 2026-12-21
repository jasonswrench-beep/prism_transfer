//! `study <folder>` writes the invented study in every format, for the checks that open it in other programs.
//! `study show <file>` prints what a file reads as.
#[path = "../tests/common/mod.rs"]
mod common;
use transfer_formats::*;
use transfer_model::*;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a[0] == "show" {
        return show(&a[1]);
    }
    let dir = std::path::PathBuf::from(&a[0]);
    for (name, ds) in [("study", common::study()), ("letters", common::letters())] {
        let o = WriteOptions { stem: name.into(), stamp: 1_797_867_000.0, choices: Choices { long_text: LongText::Cut, ..Default::default() }, ..Default::default() };
        let put = |file: String, b: &[u8]| std::fs::write(dir.join(file), b).unwrap();
        let p = spss::prepare(&ds, &o).ready().unwrap().0;
        put(format!("{name}.sav"), &spss::write(&p, &o).unwrap());
        let p = stata::prepare(&ds, &o).ready().unwrap().0;
        put(format!("{name}.dta"), &stata::write(&p, &ds, &o).unwrap());
        let p = rds::prepare(&ds, &o).ready().unwrap().0;
        put(format!("{name}.rds"), &rds::write(&p, &o).unwrap());
        let p = excel::prepare(&ds, &o).ready().unwrap().0;
        put(format!("{name}.xlsx"), &excel::write(&p, &o).unwrap());
        let (p, f) = pstat::prepare(&ds, &o).ready().unwrap();
        put(format!("{name}.pstat"), &pstat::write(&p, "study.sav", &f, &o).unwrap());
        let p = csv::prepare(&ds, &o).ready().unwrap().0;
        put(format!("{name}.csv"), &csv::write(&p, &o).unwrap().main);
        for v in [5, 8] {
            let o = WriteOptions { xpt_version: v, ..o.clone() };
            let p = sas::prepare_xpt(&ds, &o).ready().unwrap().0;
            let out = sas::write_xpt(&p, &o).unwrap();
            put(format!("{name}{v}.xpt"), &out.main);
            put(format!("{name}{v}-formats.sas"), &out.beside[0].1);
        }
    }
}

fn show(path: &str) {
    let b = std::fs::read(path).unwrap();
    let o = ReadOptions::default();
    let r = match path.rsplit('.').next().unwrap() {
        "sav" | "zsav" => spss::read(&b, &o),
        "dta" => stata::read(&b, &o),
        "rds" => rds::read(&b, &o),
        "xpt" => sas::read_xpt(&b, &o),
        "sas7bdat" => sas::read(&b, std::fs::read(path.replace("sas7bdat", "sas7bcat")).ok().as_deref(), &o),
        "jasp" => jasp::read(&b, &o),
        "pstat" => pstat::read(&b, &o),
        "csv" => csv::read(&b, &o),
        _ => excel::read(&b, &o),
    };
    match r {
        Err(e) => println!("{path}: {e}"),
        Ok(d) => {
            println!("{path}: {} cases, {} variables, label {:?}", d.n_rows, d.columns.len(), d.label);
            for c in d.columns.iter().take(14) {
                let v = &c.var;
                let cells: Vec<String> = (0..d.n_rows.min(4)).map(|r| c.reasons.get(&(r as u32)).map_or_else(|| c.cell(r).unwrap_or_else(|| "-".into()).chars().take(22).collect(), |l| format!(".{l}"))).collect();
                println!("  {} {:?} {:?} {:?} {cells:?} labels {:?} {:?} {:?}", v.name, v.var_type, v.level, v.label, v.value_labels.iter().take(3).map(|l| format!("{}={}", l.value.display(), l.label)).collect::<Vec<_>>(), v.reason_labels, v.missing);
            }
            for f in d.notes {
                println!("  {:?} {:?}: {} ({})", f.kind, f.subject, f.what, f.count);
            }
        }
    }
}

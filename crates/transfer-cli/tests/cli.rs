use std::process::{Command, Output};

fn run(dir: &std::path::Path, args: &[&str]) -> (i32, String) {
    let o: Output = Command::new(env!("CARGO_BIN_EXE_prism-transfer-cli")).current_dir(dir).args(args).output().unwrap();
    (o.status.code().unwrap(), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
}

#[test]
fn every_command_and_its_exit_code() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    std::fs::write(p.join("a.csv"), "id,age\n1,20\n2,30\n").unwrap();
    std::fs::write(p.join("b.csv"), "id,if\n1,20\n").unwrap();
    assert_eq!(run(p, &["convert", "a.csv", "a.sav", "--save", "a.prismtransfer"]).0, 0);
    let (code, said) = run(p, &["convert", "a.csv", "a.sav"]);
    assert!(code == 3 && said.contains("already there"), "{said}");
    assert_eq!(run(p, &["run", "a.prismtransfer"]).0, 3);
    assert_eq!(run(p, &["run", "a.prismtransfer", "--overwrite", "--report", "r.txt"]).0, 0);
    assert!(std::fs::read_to_string(p.join("r.txt")).unwrap().contains("2 cases and 2 variables transferred. Nothing lost."));
    let (code, said) = run(p, &["check", "b.csv", "--to", "stata"]);
    assert!(code == 1 && said.contains("1 case and 2 variables to transfer. 1 name changed. Nothing lost."), "{said}");
    assert!(!p.join("b.dta").exists());
    let (code, said) = run(p, &["convert", "a.csv", "c.rds", "--where", "age > 25", "--rename", "age=years", "--keep", "age"]);
    assert!(code == 0 && said.contains("1 case and 1 variable transferred"), "{said}");
    let (code, said) = run(p, &["folder", ".", "--to", "stata", "--out", "out"]);
    assert!(code == 1 && p.join("out/a_2.dta").exists(), "{said}");
    assert_eq!(run(p, &["convert", "none.sav", "x.dta"]).0, 3);
    assert_eq!(run(p, &["convert"]).0, 3);
    assert_eq!(run(p, &["formats"]).0, 0);
}

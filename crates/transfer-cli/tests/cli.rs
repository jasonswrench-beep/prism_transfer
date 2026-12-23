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
    std::fs::write(p.join("t1.txt"), "Ann: One.\nBo: Two.\nAnn: Three.\n").unwrap();
    std::fs::write(p.join("t2.txt"), "Ann: One.\nBo: Two.\nAnn: Three.\n").unwrap();
    let (code, said) = run(p, &["convert", "t1.txt", "t2.txt", "t.qdpx", "--save", "t.prismtransfer"]);
    assert!(code == 0 && said.contains("2 documents and 4 cases transferred"), "{said}");
    let first = std::fs::read(p.join("t.qdpx")).unwrap();
    assert_eq!(run(p, &["run", "t.prismtransfer", "--overwrite"]).0, 0);
    assert_eq!(std::fs::read(p.join("t.qdpx")).unwrap(), first);
    // Replacing by a name without a folder keeps the labels file that goes with the new file.
    std::fs::write(p.join("l.csv"), "q\n1\n").unwrap();
    std::fs::write(p.join("l-labels.csv"), "variable,kind,value,label\nq,variable label,,Asked\nq,value label,1,Yes\n").unwrap();
    for _ in 0..2 {
        for (to, beside) in [("m.xpt", "m-formats.sas"), ("m.csv", "m-labels.csv")] {
            let (code, said) = run(p, &["convert", "l.csv", to, "--overwrite"]);
            assert!(code < 3 && said.contains(beside) && p.join(beside).exists(), "{said}");
        }
    }
    // A saved transfer that writes outside its own folder needs agreement here too.
    std::fs::create_dir(p.join("in")).unwrap();
    std::fs::write(p.join("in/s.prismtransfer"), "version = 1\n[input]\nfile = '../a.csv'\n[output]\nfile = '../far.sav'\n").unwrap();
    let (code, said) = run(p, &["run", "in/s.prismtransfer"]);
    assert!(code == 3 && said.contains("outside its own folder") && !p.join("far.sav").exists(), "{said}");
    assert_eq!(run(p, &["run", "in/s.prismtransfer", "--trust"]).0, 0);
    std::fs::write(p.join("codes.csv"), "Thing,Under\nCost,Barriers\nSafety,Barriers\n").unwrap();
    let (code, said) = run(p, &["convert", "codes.csv", "codes.qdc", "--columns", "code=Thing,parent=Under"]);
    assert!(code == 1 && said.contains("3 codes transferred"), "{said}");
}

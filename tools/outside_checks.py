"""Has programs that are not part of Prism Transfer read what it writes. run_tests.py uses this.

Each check returns (name, "passed" | "failed" | "skipped", detail, output). A program that is not on this computer means
"skipped", never "passed". The study is the invented one in tests/fixtures.
"""
import csv, datetime, glob, importlib.util, io, math, os, pathlib, re, shutil, subprocess, tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
STUDY = ROOT / "tests/fixtures/example-study.sav"
WHEN = datetime.datetime

# What the study holds, typed here and not taken from a program.
TRUST = [1, 5, -99, -98, None]
SCORE = [0.1, -2.5, 1e10, 1 / 3, None]
RANGED = [1, 2, 97, 98, 99]
SEX = ["f", "m", "", "m", "f"]
TOWN = ["Orléans", "São Paulo", "", "東京", "Coventry Town Centre"]


def run(cmd, **k):
    p = subprocess.run([str(c) for c in cmd], cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace", **k)
    return p.returncode, p.stdout


def find(name, *places):
    """The program on PATH, or the newest numbered version in its usual folder."""
    version = lambda f: [int(n) for n in re.findall(r"\d+", f)]
    return shutil.which(name) or max((f for p in places for f in glob.glob(p)), key=version, default=None)


def same(a, b):
    empty = lambda v: v is None or v == "" or (isinstance(v, float) and math.isnan(v))
    return len(a) == len(b) and all((empty(x) and empty(y)) or x == y for x, y in zip(a, b))


def compare(pairs):
    wrong = [f"{n}: {a} is not {b}" for n, a, b in pairs if not same(list(a), list(b))]
    return ("failed" if wrong else "passed"), f"{len(pairs)} comparisons, {len(wrong)} different", "\n".join(wrong)


def haven(d):
    r = find("Rscript", r"C:\Program Files\R\R-[0-9]*\bin\Rscript.exe")
    name = "R (haven, readRDS) reads .sav, .dta, .xpt and .rds"
    if not r:
        return name, "skipped", "R is not installed", ""
    code, out = run([r, "--vanilla", "tools/outside_checks.R", d.as_posix(), STUDY.as_posix()])
    if code == 77:
        return name, "skipped", "R is here without its haven package", ""
    return name, "failed" if code else "passed", (out.strip().splitlines() or ["no answer"])[-1], out


def pspp(d):
    p = find("pspp", r"C:\Program Files*\PSPP\bin\pspp.exe")
    name = "PSPP reads .sav"
    if not p:
        return name, "skipped", "PSPP is not installed", ""
    out = d / "pspp.csv"
    (d / "a.sps").write_text(
        f"GET FILE='{(d / 'study.sav').as_posix()}'.\nMISSING VALUES trust ranged ().\nSAVE TRANSLATE /OUTFILE='{out.as_posix()}' /TYPE=CSV /FIELDNAMES /KEEP=trust ranged sex town /CELLS=VALUES /REPLACE.\nDISPLAY DICTIONARY.\n", encoding="utf-8")
    code, text = run([p, "--syntax-encoding=UTF-8", "-O", "format=txt", d / "a.sps"], timeout=60)
    if code or not out.exists():
        return name, "failed", "PSPP did not read the file", text
    rows = list(csv.DictReader(io.StringIO(out.read_text(encoding="utf-8-sig"))))
    num = lambda c: [float(r[c]) if r[c].strip() else None for r in rows]
    result, detail, wrong = compare([("trust", num("trust"), TRUST), ("ranged", num("ranged"), RANGED), ("sex", [r["sex"].strip() for r in rows], SEX), ("town", [r["town"].strip() for r in rows], TOWN)])
    lost = [l for l in ("I trust my team", "Strongly agree", "Don't know", "North") if l not in text]
    return name, "failed" if lost else result, detail + (f", labels not found: {lost}" if lost else ", labels found"), wrong + text * bool(lost)


def pyreadstat(d):
    name = "pyreadstat reads .sav, .dta and .xpt"
    if not importlib.util.find_spec("pyreadstat"):
        return name, "skipped", "pyreadstat is not installed", ""
    import pyreadstat as p
    pairs = []
    a, m = p.read_sav(d / "study.sav", user_missing=True)
    pairs += [("sav trust", a.trust, TRUST), ("sav score", a.score, SCORE), ("sav ranged", a.ranged, RANGED), ("sav sex", a.sex, SEX), ("sav town", a.town, TOWN)]
    pairs += [("sav label", [m.column_names_to_labels["trust"]], ["I trust my team"]), ("sav value label", [m.variable_value_labels["trust"][-99.0]], ["Refused"])]
    a, m = p.read_dta(d / "study.dta", user_missing=True)
    # pyreadstat gives a random number here for a plain missing value in a column of whole numbers, so the last case of
    # trust is left to haven.
    pairs += [("dta trust", list(a.trust)[:4], [1, 5, "a", "b"]), ("dta score", a.score, SCORE), ("dta town", a.town, TOWN), ("dta value label", [m.variable_value_labels["trust"]["a"]], ["Refused"])]
    a, m = p.read_xport(d / "study.xpt")
    pairs += [("xpt score", a.score, SCORE), ("xpt town", a.town, TOWN), ("xpt label", [m.column_names_to_labels["trust"]], ["I trust my team"])]
    return (name, *compare(pairs))


def others(d):
    """The other way: files that haven and pyreadstat wrote, read here. A mistake that the reader and the writer of
    Prism Transfer share cannot show in a round trip."""
    name = "Prism Transfer reads files haven and pyreadstat wrote"
    long = "".join(f"{i:05d}" for i in range(120))
    want = {"half": ["0.5", "-10000000000", ""], "town": [long, "São Paulo", ""], "day": ["2026-12-21", "1960-01-01", ""]}
    made, by = [], []
    r = find("Rscript", r"C:\Program Files\R\R-[0-9]*\bin\Rscript.exe")
    code, text = run([r, "--vanilla", "tools/outside_checks.R", d.as_posix(), "write"]) if r else (77, "")
    if code not in (0, 77):
        return name, "failed", "haven did not write its files", text
    if not code:
        made += [d / f"haven.{e}" for e in ("sav", "dta", "xpt", "rds")]
        by.append("haven")
    if importlib.util.find_spec("pyreadstat"):
        import pandas, pyreadstat as p
        f = pandas.DataFrame({"q": [1.0, 2.0, -9.0], "half": [0.5, -1e10, None], "town": [long, "São Paulo", ""], "day": [datetime.date(2026, 12, 21), datetime.date(1960, 1, 1), None]})
        lab = {"column_labels": ["Trusts the team", "", "", ""], "variable_value_labels": {"q": {1: "Yes", 2: "No", -9: "Refused"}}}
        p.write_sav(f, d / "py.sav", missing_ranges={"q": [-9]}, **lab)
        p.write_dta(f, d / "py.dta", version=15, **lab)
        p.write_xport(f, d / "py.xpt", file_format_version=8, column_labels=lab["column_labels"])
        made += [d / f"py.{e}" for e in ("sav", "dta", "xpt")]
        by.append("pyreadstat")
    if not made:
        return name, "skipped", "neither is installed", ""
    pairs = []
    for f in made:
        out = d / f"{f.stem}-{f.suffix[1:]}.csv"
        code, text = run([CLI, "convert", f, out])
        if code >= 3:
            return name, "failed", f"{f.name} was not read", text
        rows = list(csv.DictReader(io.StringIO(out.read_text(encoding="utf-8-sig"))))
        pairs += [(f"{f.name} {k}", [r[k] for r in rows], v) for k, v in want.items()] + [(f"{f.name} q", [r["q"] for r in rows][:2], ["1", "2"])]
        beside = " ".join(x.read_text(encoding="utf-8-sig") for x in d.glob(f"{out.stem}*") if x != out)
        pairs.append((f"{f.name} label", ["Trusts the team" in beside], [True]))
        if f.suffix != ".xpt":
            pairs.append((f"{f.name} value label", ["Yes" in beside], [True]))
    result, detail, wrong = compare(pairs)
    return name, result, f"{detail}, {len(made)} files by {' and '.join(by)}", wrong


def excel(d):
    name = "openpyxl reads .xlsx"
    if not importlib.util.find_spec("openpyxl"):
        return name, "skipped", "openpyxl is not installed", ""
    import openpyxl
    w = openpyxl.load_workbook(d / "study.xlsx")
    rows = list(w["Data"].iter_rows(values_only=True))
    col = lambda n: [r[rows[0].index(n)] for r in rows[1:]]
    labels = [r for r in w["Labels"].iter_rows(values_only=True) if r[0] == "trust" and r[1] == "value label"]
    return (name, *compare([("trust", col("trust"), TRUST), ("score", col("score"), SCORE), ("ranged", col("ranged"), RANGED), ("sex", col("sex"), SEX), ("town", col("town"), TOWN),
                            ("visit", col("visit"), [WHEN(1970, 1, 1), WHEN(1960, 1, 1), WHEN(2026, 12, 21), None, WHEN(2000, 2, 29)]), ("labels", [r[2] for r in labels], [1, 5, -99, -98])]))


def pstat(d):
    name = "The PSTAT-1 checker passes .pstat"
    kit = os.environ.get("OPENSTAGE_CORE")
    js = kit and pathlib.Path(kit) / "packages/pstat/src/index.js"
    if not js or not js.exists():
        return name, "skipped", "OPENSTAGE_CORE does not name the folder that holds the checker", ""
    code = f"import {{checkPstat,readPstat}} from {js.as_uri()!r}; import fs from 'node:fs'; const b=fs.readFileSync({(d / 'study.pstat').as_posix()!r}); const c=checkPstat(b); console.log(JSON.stringify(c)); const n=readPstat(b).dataset.variables.length; if(n!==10||c.ok===false||c.valid===false||(c.errors??[]).length||(Array.isArray(c)&&c.length)) process.exit(1)"
    bad, out = run(["node", "--input-type=module", "-e", code])
    return name, "failed" if bad else "passed", "10 variables, no fault" if not bad else "see below", out


def schema(d):
    name = "The published schema accepts .qdpx"
    ps = shutil.which("powershell")
    if not ps:
        return name, "skipped", "the validator is part of Windows", ""
    files = [f for f in sorted(d.glob("*.qdpx"))]
    code, out = run([ps, "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "tools/qdpx/validate.ps1", *files])
    ok = not code and out.count("VALID ") == len(files) and "INVALID" not in out
    return name, "passed" if ok else "failed", f"{len(files)} projects written here", out


def missing(d):
    return "QualCoder and pyrefiqda open .qdpx", "skipped", "not installed here; TESTING-TODO.md has the steps for QualCoder", ""


def catalog(d):
    return "Value labels from a .sas7bcat", "skipped", "no invented catalog can be made without SAS; TESTING-TODO.md has the steps", ""


CHECKS = [haven, pspp, pyreadstat, others, excel, pstat, schema, missing, catalog]


def write_files(cli, d):
    """Writes the files the checks read. Returns what went wrong, or an empty text."""
    talk = d / "talk"
    talk.mkdir()
    (talk / "one.txt").write_text("Ann: One.\nBo: Two é.\n", encoding="utf-8")
    (talk / "two.txt").write_text("Ann: Three.\n", encoding="utf-8")
    jobs = [[STUDY, d / f"study.{f}"] for f in ("sav", "dta", "xpt", "rds", "xlsx", "pstat")]
    jobs += [[f, d / f"{f.stem}.qdpx"] for f in sorted((ROOT / "tests/fixtures").glob("*.qdpx"))]
    jobs += [[talk / "one.txt", talk / "two.txt", d / "talk.qdpx"], [d / "study.rds", d / "back.sav"]]
    for j in jobs:
        code, out = run([cli, "convert", *j])
        if code >= 3:
            return f"{j[-1].name}: {out}"
    return ""


def all_checks(cli, pool):
    global CLI
    CLI = cli
    d = pathlib.Path(tempfile.mkdtemp(prefix="prism-transfer-checks-"))
    try:
        wrong = write_files(cli, d)
        if wrong:
            return [("Files for the outside programs", "failed", "not written", wrong)]

        def one(f):
            try:
                return f(d)
            except Exception as e:
                return f.__name__, "failed", "the check stopped", repr(e)
        return list(pool.map(one, CHECKS))
    finally:
        shutil.rmtree(d, ignore_errors=True)


if __name__ == "__main__":
    import concurrent.futures, sys
    with concurrent.futures.ThreadPoolExecutor() as p:
        for r in all_checks(sys.argv[1], p):
            print(*r[:3], sep=" | ")
            if r[1] == "failed":
                print(r[3][-3000:])

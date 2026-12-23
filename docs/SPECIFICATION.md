# Prism Transfer: product and build specification

Version 1.0, 21 December 2026. Product owner: Jason S. Wrench.

Prism Transfer is a small, free desktop utility with one job: it turns a research data file from one format into another and keeps as much of the file's information as the new format allows. It handles statistics files and qualitative project files. It works on its own. Nobody needs another Prism app to use it.

This file is complete. A coding agent (Codex, Claude Code or another) can build the first release from it.

## Contents

1. How to work on this project
2. What it is
3. Starting code
4. Statistics formats
5. Qualitative formats
6. The internal models
7. The check and the result
8. Loss rules and defaults
9. Interface
10. Saved transfers, folders and the command line
11. Architecture
12. File safety and privacy
13. Testing
14. Acceptance tests
15. Build order
16. Out of scope
17. Later releases
18. Decisions already made
19. Format reference
20. References

---

## 1. How to work on this project

### Set-up

- Repository: `prism_transfer`, under the GitHub account `jasonswrench-beep`. Create it if it does not exist. Keep it private until the owner says otherwise.
- Put this file at `docs/SPECIFICATION.md`.
- Before any code, write the rules in this section into both `AGENTS.md` and `CLAUDE.md` at the repository root, with the same text in each.

### Rules

- **Keep building.** Do not stop to ask the owner to test or to choose between reasonable options. Pick the simpler option, record it in `docs/DECISIONS.md` with the reason, and go on. Stop only when a step could break the owner's computer, delete work, spend money, or publish something.
- **Commits** are authored by `jasonswrench-beep <324576087+jasonswrench-beep@users.noreply.github.com>`. Check `git config user.name` and `git config user.email` before committing.
- **No AI attribution.** No `Co-Authored-By` lines and no "Generated with" lines in commits, tags, pull requests or release notes.
- **No product comparisons.** Repository text never calls Prism Transfer an alternative to, or compares it with, a commercial product. Naming a format or the program that makes it is fine where a person needs it to pick a file ("SPSS data, .sav").
- **No real data.** Real study data and participant files are never committed, bundled or shared. Every fixture is synthetic.
- **Licences.** Dependencies are permissive only (MIT, BSD, Apache 2.0, ISC, Zlib, Unicode). The five MPL-2.0 crates the Tauri window needs (cssparser, cssparser-macros, dtoa-short, selectors, option-ext) are accepted unchanged. No GPL, LGPL or AGPL code ships. List everything in `THIRD-PARTY.md`.
- **Independent work.** Build from published format descriptions, this file and the owner's own repositories. Do not read, translate or copy the source of copyleft programs, and do not decompile any program.
- **Writing.** Plain words and no em dashes in the interface, help or documentation.
- **The owner does not use a terminal.** Anything he must run is a `.bat` file he can double-click. Instructions for him are numbered steps saying where to click and what to type.
- Commit and tag before building an installer, so the tag points at the exact source.

### Scripts at the repository root

| Script | What it does |
| --- | --- |
| `RUN PRISM TRANSFER.bat` | Starts the app from source |
| `TEST PRISM TRANSFER.bat` | Runs every test and the licence check, and writes a report |
| `BUILD PRISM TRANSFER INSTALLER.bat` | Builds the Windows installer from a tagged commit |

Follow the same three scripts in the `Prism-Codebook` repository. Signing is done by the owner with the signing `.bat` on his desktop, as for his other apps. Never ask for, store or print a signing password.

---

## 2. What it is

### Principles

- **Simple:** choose a file, choose a format, click Transfer.
- **Independent:** its own download, installer, help and update check. No account, no activation, no trial mode.
- **Honest:** it says what the new format cannot hold before it writes anything.
- **Private:** files stay on the computer.
- **Small:** it does not analyze, clean, code or edit data.

The test for any new feature: does it help someone turn one file into another? If not, it does not belong here.

### Who uses it

| User | Typical task |
| --- | --- |
| Student | Open an advisor's SPSS file in R, or send a Stata file to someone who uses SPSS |
| Researcher | Move an old project's data into the program a co-author uses |
| Instructor | Give a class one dataset in every format they might need |
| Data librarian | Convert a folder of files the same way in one run |
| Qualitative researcher | Move a codebook, a project or transcripts between programs |

---

## 3. Starting code

Much of the format code exists in the owner's public repositories, all Apache 2.0. Copy what is useful into this repository, with a line in `NOTICE` naming the source repository and commit. **Prism Transfer never depends on those repositories when it is built or run.** The paths below were checked on 21 December 2026.

All are under `https://github.com/jasonswrench-beep/`.

| Need | Source | What to know |
| --- | --- | --- |
| Data model | `Prism-Codebook`, `crates/prismcodebook-core/src` (`model`, `table`) | The base for the dataset model in section 6. Drop recipes, steps, profiles and projects |
| CSV, Excel and .ods reading; .xlsx writing | `Prism-Codebook`, `crates/prismcodebook-io/src/csv.rs`, `excel.rs`, `xlsx.rs` | Handles delimiters, encodings and extra survey header rows |
| SPSS .sav and .zsav | `Prism-Codebook`, `crates/prismcodebook-io/src/spss.rs` | Reads both. Check whether it writes .zsav; if not, write .sav |
| Stata .dta | `Prism-Codebook`, `crates/prismcodebook-io/src/stata.rs` | Reads 113 to 115 and 117 to 119; writes 118, or 119 past 32,767 variables |
| R .rds writing | `Prism-Codebook`, `crates/prismcodebook-io/src/rds.rs` | Writes labels in the haven layout |
| SAS .sas7bdat, .sas7bcat; JASP | `prism_statistics`, `crates/prism-engine/src/statfile.rs` | SAS uses the `sas7bdat` crate; JASP uses `rusqlite`. Reads into that app's model, so adapt the output |
| .pstat | `openstage-core`, `specs/pstat/PSTAT-1.md`, with `packages/pstat` and `specs/pstat/conformance` | The written specification is the authority, not either app's code. Use its checker in tests |
| .qdpx and .qdc | `prismqda`, `crates/prismqda-export/src/qdpx.rs`, `qdpx_import.rs`, `qdc.rs`, `qdc_import.rs` | **Not a straight copy.** See below |
| Transcripts | `prismqda`, `crates/prismqda-import/src` (`transcript.rs`, `docx.rs`, `text.rs`, `segment.rs`) | Speaker turns, WebVTT and SubRip |
| Transcripts written as .qdpx | `prism_transcription`, `crates/core/src/package.rs` | A working example of sources, sync points and one case per speaker |

Two cautions:

1. **The PrismQDA code reads into and writes from PrismQDA's own project database** (`prismqda_engine::Project`). Do not bring that database along. Keep the XML reading, the limits, the offset handling and the fixes for particular programs, and attach them to the in-memory model in section 6. Its tests and `docs/EXCHANGING-PROJECTS.md` record what each program does.
2. **The Codebook writers add private attributes** named `prismcodebook_*` to the files they write. Remove these. A converted file must not carry another app's private data. The one thing worth keeping is the original number behind a Stata extended missing value; section 8 says how.

---

## 4. Statistics formats

Any format in the Read column can go to any format in the Write column.

### First release

| Format | Read | Write | Notes |
| --- | --- | --- | --- |
| SPSS .sav, .zsav | Yes | .sav | Labels, missing codes and ranges, measurement level, long text |
| Stata .dta | 113 to 115, 117 to 119 | 118; 119 past 32,767 variables | 120 and 121 get a plain message: re-save without alias variables |
| SAS .sas7bdat with .sas7bcat | Yes | No | Look for a .sas7bcat beside the file and offer to use its labels |
| SAS transport .xpt, versions 5 and 8 | Yes | Yes, 8 by default | New code. If a file holds several datasets, show a picker |
| R .rds | Yes | Yes | Reading is new code: one data frame or tibble, with factors, dates and haven labels. Read gzip, bzip2 and xz |
| Excel .xlsx, .xlsm, .xls, .xlsb | Yes | .xlsx | Sheet picker; optional second sheet of labels |
| CSV, TSV, delimited text | Yes | Yes | Finds delimiter, encoding and extra header rows; writes UTF-8 |
| OpenDocument .ods | Yes | No | |
| JASP .jasp | Data only | No | Version 0.17 and later |
| Prism Statistics .pstat | Yes | Yes | Follows PSTAT-1: empty `operations` and `results`; every change listed in `source.report.notes` |

### Reading survey exports

Survey platforms often put two or three header rows above the data: names, question text, then an ID row. Detect these, use the first as names and the second as variable labels, and skip the third. Do this from the layout, not from a platform's name.

---

## 5. Qualitative formats

Qualitative files are in the first release and use the same three steps. There is no separate qualitative workspace.

REFI-QDA is the open XML standard for moving codebooks (.qdc) and whole projects (.qdpx) between qualitative analysis programs.

| From | To | What the person gets |
| --- | --- | --- |
| .qdpx from any program | .qdpx | A clean copy, with the known problems below fixed |
| .qdc | .qdc, .xlsx, .csv | The codebook as a table, one row per code |
| .xlsx or .csv codebook | .qdc | Columns: code, parent, definition, color |
| .qdpx | .sav, .dta, .xpt, .rds, .csv, .xlsx, .pstat | One row per case: its variables, then each code's presence (0 or 1) and count |
| .docx, .txt, .vtt, .srt transcripts | .qdpx | One source per file, speaker turns kept, one case per speaker |

When the input is a .xlsx or .csv, the format menu shows both statistics targets and "QDA codebook (.qdc)". Offer .qdc only when a column holds code names; let the person match the columns.

### One row per case

- The first variables are `case_id` and `case_name`, then the case's own variables.
- Next is `documents`: how many sources the case holds.
- Each code gives `code_<n>_present` and `code_<n>_count`, with the code's full path as the label ("Barriers > Cost").
- A coding counts for a case when it falls inside a source or selection that belongs to the case. Count distinct coded selections.
- A code's own codings are counted. Codings of its sub-codes are not, and the result says so.
- When the case holds no source, both values are system missing, not 0.
- When the project has no cases, use one row per source and say so.
- When written as .pstat, do not claim the profile `PrismQDA case table 1`. That name belongs to PrismQDA.

### Known problems to fix

All were found by testing real programs.

- QualCoder on Windows counts a line break as one character but saves two, so codings land early after each break.
- QualCoder measures PDF rectangles from the top left of the page. The standard uses the bottom left of the media box.
- ELAN names the project file `<project>.qde` instead of `project.qde`, writes `%20` for spaces in names, and stores a transcript's codings as a second source on the same file.
- Some readers need the coder on each selection, notes and transcripts as files in the package, and stored files named with their endings. Always write them that way.

Apply a fix only when the file's `origin` or its own content shows it is needed. List each fix in the result.

### Files that cannot be read

The native project files of commercial QDA programs are never read or written. Someone who drops one sees: "This is a project file only its own program can open. In that program, export the project as REFI-QDA (.qdpx), then open that file here."

---

## 6. The internal models

Every reader fills a model and every writer empties one. A new format then needs one reader or one writer, not a converter for every pair.

### Dataset

```rust
struct Dataset  { name: String, label: String, columns: Vec<Column>, notes: Vec<String> }
struct Column   { var: Variable, data: ColumnData, sys_reasons: Reasons }
enum ColumnData { Num(Vec<Option<f64>>), Text(Vec<Option<String>>) }

struct Variable {
    name: String,
    original_name: String,
    label: String,
    var_type: VarType,       // Number, Text, Date, DateTime, Time
    level: Option<Level>,    // Nominal, Ordinal, Scale; None when the source does not say
    value_labels: Vec<ValueLabel>,
    missing: Missing,        // declared codes with meanings, plus one optional range
    extras: FormatExtras,    // what one format knows and the model does not
}
```

This is a sketch. Keep the ideas and adjust the types.

- `sys_reasons` keeps why a cell is missing, such as a Stata `.a` with the label "Refused".
- `extras` holds things like an SPSS print format, a Stata storage type or a SAS format name. A writer of the same format puts them back. Other writers ignore them.
- Prism Codebook's model has dates but not times. Add DateTime and Time, so a time of day is never dropped without a word.

### Qualitative project

An in-memory model with: project details, coders, codes (tree, color, definition, whether it can be applied), sources (text, picture, PDF, audio, video, with their files), selections with positions, codings with their coder and time, notes, cases with variables, sets and links. Keep any element the model does not know as a counted item, so the result can name what was left out.

Count text positions in Unicode code points from 0, with the end left out.

---

## 7. The check and the result

**The check is the writer's dry run.** Before a transfer, the writer runs without writing and returns findings. After the transfer, the same findings are the result. Never write two separate lists: they would drift apart.

```rust
struct Finding { kind: Kind, subject: Option<String>, what: String, count: u64 }
enum Kind { Kept, Changed, Lost }
```

The first line of the result is one sentence: "412 cases and 86 variables transferred. 3 names shortened. Nothing lost."

The details open with a click and can be saved as a text file. They hold names, labels and counts, and never data values.

After writing, read the new file back and compare the numbers of cases and variables. If they do not match, delete the new file and say the transfer failed.

---

## 8. Loss rules and defaults

Defaults protect information. Each choice can be changed under Format settings.

| Situation | Default |
| --- | --- |
| Name too long or not allowed | Shorten by the rule below. Keep the old name as the label when there is no label. List every change |
| Several declared missing codes into Stata or SAS | Keep them apart as `.a`, `.b` and so on, labelled with their meanings. Never merge "refused" and "don't know" unless the person chooses to |
| Stata or SAS extended missing into SPSS or .pstat | Give each letter its own declared code with its label, using numbers not found in the variable, starting at -99 and going down. SPSS holds three codes; list any others as lost |
| Declared missing codes into R | Kept in haven's `na_values` and `na_range` |
| Declared missing codes into CSV or Excel | Keep the codes in the data. List them in the labels file or sheet |
| Value labels on text, into Stata or .pstat | Turn the text into numbered codes with labels |
| Value labels into CSV | Write the codes, plus a second file `<name>-labels.csv` |
| Value labels into Excel | Write the codes, plus a second sheet named Labels |
| Dates into a format with none | ISO text (2026-12-21), listed as a change |
| Excel dates | Converted with the workbook's own date system, 1900 or 1904 |
| Text longer than the target holds | Stop and ask. Cut only with the person's go-ahead |
| Whole numbers past 2^53 | Flag that digits may be lost |
| Characters that could not be read | Listed, with how many |
| A qualitative item the target cannot hold | Listed by kind and count |

**Shortening a name:** replace each character that is not allowed with `_`, put `v_` in front if the first character is not allowed, cut to the limit, then add `_2`, `_3` and so on until the name is unique, cutting further to make room.

**Stata extended missing values:** when a declared code becomes `.a`, write the original number into a Stata note on the variable in plain words ("Missing .a was -99, Refused"). When reading a file with that note, restore the number.

---

## 9. Interface

One window, one screen. Everything else sits under More options, closed until someone opens it.

```text
+------------------------------------------------------------+
|  Prism Transfer                                    Help  ? |
|                                                            |
|  From                                                      |
|  +------------------------------------------------------+  |
|  | wave1.sav                             [Choose file]  |  |
|  | SPSS data, 412 cases, 86 variables                   |  |
|  +------------------------------------------------------+  |
|                                                            |
|  To                                                        |
|  +------------------------------------------------------+  |
|  | Stata (.dta)                                      v  |  |
|  | Saves as wave1.dta in the same folder      [Change]  |  |
|  +------------------------------------------------------+  |
|                                                            |
|  ! 3 variable names will be shortened to fit Stata         |
|    See which ones                                          |
|                                                            |
|  [                       Transfer                       ]  |
|                                                            |
|  > More options                                            |
+------------------------------------------------------------+
```

### The ordinary transfer

1. The person drops a file on the window or clicks Choose file. The format is recognised from the contents. They are never asked what kind of file it is unless it cannot be told.
2. They pick the new format. The name and folder fill in.
3. They click Transfer. If anything will change or be lost, the window says so above the button first.
4. The result replaces the notice: one sentence, then Open folder, See details and Transfer another.

If the new file already exists, ask before replacing it, and offer a new name.

### The format menu

- The formats used last come first. Then three groups: Statistics, Spreadsheets and text, Qualitative.
- Typing filters the list, so "sas" shows only the SAS choice.
- Each format appears once. Versions are a choice under Format settings.
- Show only formats the open file can become.

### More options

| Section | What it does |
| --- | --- |
| Preview | A read-only look at the data, or the list of codes and sources |
| Variables | Keep, drop or rename, with search |
| Cases | Filter with a simple builder, or take a random sample |
| Format settings | Choices for the new format |
| Folder | Convert every file in a folder the same way |
| Saved transfers | Save this transfer, or run one again |

### Look and access

- Match the look of `Prism-Codebook`: navy prism branding and calm screens. Use its interface as the starting point for fonts, colors and controls.
- WCAG 2.1 AA: full keyboard use, screen-reader names, visible focus, a high-contrast theme, and never color alone for meaning.
- Messages say what happened and what to do next. Never show an error code alone.
- Long work shows progress and a Cancel button that leaves no partial file.
- Help (F1) has a short guide and one page per format saying what it keeps.

---

## 10. Saved transfers, folders and the command line

A saved transfer is a small TOML file ending in `.prismtransfer`. Double-clicking it opens the app with the transfer ready to run. It never runs on its own, and it can never start another program. Someone else may have made it, so it asks before it uses a network location, saves outside its own folder or takes in outside files, and before the answer nothing it names is opened. On the command line, `--trust` is the answer.

```toml
# Prism Transfer saved transfer
version = 1

[input]
file = "wave1.sav"

[output]
file = "wave1.dta"
format = "stata"

[variables]
drop = ["ip_address"]

[variables.rename]
q1 = "trust_1"

[cases]
where = "age >= 18"

[choices]
text_value_labels = "recode"
names = "shorten"
```

| Section | Keys |
| --- | --- |
| input | `file`; `format`; `sheet`; `encoding`; `header_rows` |
| output | `file`; `format`; settings for that format |
| variables | `keep` or `drop`; `rename` |
| cases | `where`; `sample` (percent or count) with `seed` |
| choices | `text_value_labels` (recode or drop); `names` (shorten or stop); `long_text` (cut or stop); `missing_codes` (separate or merge) |

- Paths are relative to the saved file when they can be.
- `where` allows comparisons, `and`, `or`, `not`, brackets, `in` and `missing(x)`. It is parsed by the app and never run as code.
- **Folder:** one format and one set of choices for every matching file. A damaged file fails alone and the rest go on. One result lists them all.

Command line, sharing the same engine:

```text
prism-transfer-cli convert wave1.sav wave1.dta
prism-transfer-cli check wave1.sav --to stata
prism-transfer-cli run weekly.prismtransfer
prism-transfer-cli folder ./in --to spss --out ./out
```

Exit codes: 0 nothing lost or changed, 1 something changed, 2 something lost, 3 failed. Existing files are replaced only with `--overwrite`.

---

## 11. Architecture

A Tauri 2 desktop app: Rust engine, React and TypeScript interface, Apache 2.0.

| Folder | Holds |
| --- | --- |
| `crates/transfer-model` | The dataset and qualitative models, and findings |
| `crates/transfer-formats` | One module per statistics format |
| `crates/transfer-qda` | .qdpx, .qdc, transcripts, and one row per case |
| `crates/transfer-engine` | Detection, the check, transfers, selection, saved transfers, folders |
| `crates/transfer-cli` | The command line |
| `app/src-tauri` | The window; calls the engine and holds no format logic |
| `app/ui` | The interface |
| `tests/fixtures` | Synthetic files and the scripts that make them |
| `docs` | This file, decisions, the user guide and the format pages |

Each format offers the same small contract:

```rust
trait Reader { fn detect(head: &[u8], name: &str) -> Confidence; fn read(src: &Path, opts: &ReadOptions) -> Result<Read>; }
trait Writer { fn check(data: &Content, opts: &WriteOptions) -> Vec<Finding>; fn write(data: &Content, out: &Path, opts: &WriteOptions) -> Result<Vec<Finding>>; }
```

- Start from libraries the owner's apps already use: calamine, rust_xlsxwriter, quick-xml, zip, encoding_rs, codepage, sas7bdat, rusqlite. Check current versions for security notices before pinning.
- No R, Python or C statistics library is needed to run the app.
- Files are read whole in this release, within a stated memory limit. A file too large gets a clear message, not a crash.
- Work runs off the window's thread, so the window never freezes.
- Windows 10 and 11 first. Keep the code portable, because a Mac version follows.

---

## 12. File safety and privacy

Every input is treated as untrusted.

- **Archives** (.xlsx, .ods, .qdpx, .pstat, .jasp): refuse paths with `..`, a drive letter or a leading slash. Cap the unpacked size and the number of entries.
- **XML:** never load DTDs or external entities. Cap the depth.
- **Outside files:** a file that a .qdpx points to outside the package is opened only after the person agrees, and never from a network location. If it is not opened, keep the pointer and say so.
- **Formulas:** text in .xlsx is written as text. CSV cells starting with `=`, `+`, `-` or `@` that are not numbers are listed in the result.
- **Writing:** write to a temporary file in the target folder, read it back, then rename it. Never change the original.
- **Network:** no telemetry. The only connection is Check for updates, made only when the person clicks it.
- **Crashes:** a damaged file gives a plain message. A reader must never panic on bad input. Fuzz every reader before release.

---

## 13. Testing

A format ships only when its round trips are exact and an independent reader agrees.

- **Fixtures:** synthetic files for each format, made by scripts in the repository.
- **Independent readers, used only in tests:** R's haven and `readRDS` for .sav, .dta, .xpt and .rds; PSPP for .sav; pyrefiqda, QualCoder and the standard's schema for .qdpx; the PSTAT-1 checker for .pstat. When a tool is not installed, skip its tests and say so in the report. Never count a skipped test as passed.
- **Round trips:** A to B to A gives the same values, labels and missing codes wherever both formats hold them.
- **Findings:** every difference a round trip finds must also appear in the findings. A silent loss is the worst bug this program can have.
- **Edge cases:** no rows; one column; 10,000 variables; long text; every date type; every kind of missing value; names that collide after shortening; accents, Chinese, Hebrew and emoji; Windows line endings; files from several versions of a program.
- `TEST PRISM TRANSFER.bat` runs everything and writes `docs/VALIDATION-REPORT.md`.
- What only a person can check goes in `TESTING-TODO.md`, as numbered steps.

---

## 14. Acceptance tests

The first release is done when these pass in the installed app on Windows 11, with synthetic files.

| Test | Passes when |
| --- | --- |
| Works alone | Installs and runs with no other Prism app and no internet connection |
| First use | A new person converts a .sav to .dta in under a minute without help |
| SPSS to Stata | haven reads the .dta with every value equal; "refused" and "don't know" are still separate |
| Stata to SPSS and back | Values, labels and missing values survive wherever both formats hold them |
| SAS to CSV | A .sas7bdat with its .sas7bcat gives a CSV and a labels file |
| SPSS to SAS transport | haven reads the .xpt with every value equal |
| R both ways | An .rds becomes a .sav and back with its labels |
| SPSS to .pstat | The file passes the PSTAT-1 checker |
| Survey export to SPSS | A CSV with two extra header rows becomes a labelled .sav |
| Check equals result | What the window says before the transfer matches what it says after |
| Folder | 20 files convert in one run; one damaged file fails alone |
| Saved transfer | A saved transfer, double-clicked, opens ready and gives the same file |
| Project from QualCoder | A .qdpx from QualCoder 4.0 on Windows converts with every coding on the same words |
| Transcripts | Two transcripts with speakers become one .qdpx that passes the schema and opens in PrismQDA and QualCoder |
| Codebook both ways | A .qdc goes to .xlsx and back with every code, parent, color and definition |
| Coding to statistics | A coded .qdpx becomes a .sav with the right count for every case and code |
| Accessibility | Every task can be done with the keyboard alone and with a screen reader |

---

## 15. Build order

Finish and test each step before the next. Commit as you go.

1. **Repository:** rules files, licence, workspace, the three scripts, and a window that opens.
2. **Models and findings:** sections 6 and 7, with tests.
3. **Existing statistics formats:** bring in SPSS, Stata, CSV, Excel, .ods, .rds writing, SAS, JASP and .pstat. Done when round trips pass from the command line.
4. **New statistics code:** .xpt reading and writing, and .rds reading.
5. **Engine and command line:** detection, the check, selection, saved transfers, folders.
6. **Qualitative formats:** the in-memory project, .qdpx, .qdc, transcripts, one row per case.
7. **Window:** the single screen, then More options, help and accessibility.
8. **Hardening:** fuzzing, damaged files, large files, and the licence check.
9. **Release:** installer, user guide, validation report, and a draft release for the owner to sign and publish.

The first useful check for the owner is step 5: a real conversion from the command line, run through a `.bat` file.

---

## 16. Out of scope

- Statistics, charts, coding or any other analysis.
- Cleaning, recoding, computing variables or merging files.
- De-identification.
- Codebook documents.
- Native project files of commercial QDA programs.
- A web or cloud version.
- Writing .sas7bdat files.

---

## 17. Later releases

Do not build these now. Do not make choices that rule them out.

| Release | Formats and features |
| --- | --- |
| Second | SPSS portable .por, Parquet, Arrow and Feather, R .RData, fixed-width text with SPSS, SAS or Stata syntax, Mplus files (write), streaming for very large files, the Mac version |
| If people ask | JSON, SQLite, DDI-Codebook, Triple-S, Matlab, dBASE, gretl, JSON-stat, writing .ods |

---

## 18. Decisions already made

| Question | Decision |
| --- | --- |
| Name | Prism Transfer |
| Part of the suite or on its own | On its own. Prism Hub may list it, and is never required |
| Statistics and qualitative together | Yes, both in the first release |
| Where the format code lives | In this repository, copied from the owner's apps |
| How many formats | The ones people use now. Others are added when someone asks |
| Survey exports | Recognised by layout, not by platform |
| Price | Free, Apache 2.0, no activation and no trial |

---

## 19. Format reference

Starting points. Confirm each against the format's own description or the starting code before relying on it.

### Recognising files

Use the contents, with the name only as a hint.

| Format | Test |
| --- | --- |
| SPSS .sav, .zsav | Starts `$FL2` or `$FL3` |
| Stata 117 and later | Starts `<stata_dta>` |
| Stata 113 to 115 | First byte 113 to 115, then 1 or 2, then 1 |
| SAS .sas7bdat | A fixed 32-byte magic number |
| SAS .xpt | `HEADER RECORD*******LIBRARY HEADER RECORD!!!!!!!`, or `LIBV8` in place of `LIBRARY` for version 8 |
| ZIP-based files | Starts `PK\x03\x04`. Tell apart by entries: `xl/workbook.xml` or `.bin` (Excel), `word/document.xml` (Word), `mimetype` (OpenDocument), a `.qde` file (.qdpx), `project.json` with the right `format` (.pstat), `internal.sqlite` (JASP) |
| Old Excel .xls | Starts `D0 CF 11 E0 A1 B1 1A E1` |
| R .rds | `X\n` once any gzip, bzip2 or xz layer is removed. `RDX2` or `RDX3` means .RData |
| .qdc | XML whose root element is `CodeBook` |
| WebVTT | Starts `WEBVTT` |

### Dates

| Format | Stored as |
| --- | --- |
| SPSS | Seconds since 14 October 1582 |
| Stata %td, %tc | Days, or milliseconds, since 1 January 1960. %tC also counts leap seconds |
| SAS | Dates in days, datetimes in seconds, since 1 January 1960 |
| R Date, POSIXct | Days, or seconds, since 1 January 1970 UTC |
| Excel 1900 | Days since 30 December 1899, from 1 March 1900 on. The system counts a 29 February 1900 that never was |
| Excel 1904 | Days since 1 January 1904 |
| .pstat, CSV | ISO text |

### Names

| Format | Rule |
| --- | --- |
| SPSS | Up to 64 bytes; starts with a letter; not ALL, AND, BY, EQ, GE, GT, LE, LT, NE, NOT, OR, TO or WITH |
| Stata | Up to 32 characters; letters, digits, underscore; not starting with a digit; not a reserved word (such as `_all`, `_n`, `byte`, `double`, `if`, `in`, `using`, `with`, `strL`, `alias`) |
| SAS, .xpt version 8 | Up to 32 characters; letters, digits, underscore; not starting with a digit |
| SAS .xpt version 5 | Up to 8 characters |
| .pstat | Up to 64 characters; starts with a letter; letters, digits, underscore; unique ignoring case |
| R, Excel, CSV | Any text |

### Missing values

| Format | What it can hold |
| --- | --- |
| SPSS | System missing; up to three codes, or a range plus one code; up to three short codes for text |
| Stata | `.` and `.a` to `.z` |
| SAS, .xpt | `.`, `._` and `.A` to `.Z` |
| R with haven | NA, tagged NA, `na_values`, `na_range` |
| .pstat | null, declared codes and declared ranges |
| CSV | An empty cell |

### Labels and limits

| Format | Rule |
| --- | --- |
| SPSS | Value labels on numbers and text, up to 120 bytes; variable labels up to 256 bytes; text up to 32,767 bytes |
| Stata | Value labels on whole numbers only; variable labels up to 80 characters; text to 2,045 bytes, then strL |
| SAS | Labels up to 256 characters in version 8 files, 40 in version 5 transport files. Transport files hold a format's name, not its value labels |
| SAS .xpt version 5 | Text up to 200 characters |
| .pstat | Value labels on numbers only |
| .xlsx | 1,048,576 rows, 16,384 columns, 32,767 characters in a cell |

SAS transport files cannot carry value labels. When writing one, offer a second file, `<name>-formats.sas`, holding a `PROC FORMAT` step that recreates them.

### REFI-QDA

- Namespace `urn:QDA-XML:project:1.0`. The package holds a `.qde` file and a `sources` folder.
- A selection's end is left out of it. The standard's text says "the last character", but its own example counts this way.
- PDF rectangles are in points from the lower left of the page's media box. Pages count from 0.
- Areas on pictures are rectangles. Other shapes become the rectangle around them, and the result says so.
- The same input always gives the same identifiers, so converting twice gives the same file.

---

## 20. References

- PSTAT-1: https://github.com/jasonswrench-beep/openstage-core/blob/main/specs/pstat/PSTAT-1.md
- PrismQDA's exchange notes: https://github.com/jasonswrench-beep/prismqda/blob/main/docs/EXCHANGING-PROJECTS.md
- The .prismtx package: https://github.com/jasonswrench-beep/prism_transcription/blob/main/docs/PRISMTX.md
- The REFI-QDA standard: https://www.qdasoftware.org
- haven: https://haven.tidyverse.org
- Stata's own description of .dta files: in Stata, type `help dta`

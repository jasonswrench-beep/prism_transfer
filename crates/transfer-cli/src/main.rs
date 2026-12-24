//! The command line. It uses the same engine as the window.

use clap::{Args, Parser, Subcommand, ValueEnum};
use std::path::{Path, PathBuf};
use transfer_engine::{folder, open::{self, open, open_all}, saved, select::Sample, transfer, Format, Selection, Target};
use transfer_model::*;

#[derive(Parser)]
#[command(name = "prism-transfer-cli", version, about = "Converts statistics and qualitative research files from one format to another.", after_help = "Exit codes: 0 nothing lost or changed, 1 something changed, 2 something lost, 3 failed.")]
struct Cli {
    #[command(subcommand)]
    what: What,
}

#[derive(Subcommand)]
enum What {
    /// Convert one file, or several transcripts into one project
    Convert {
        /// The file to read (or several transcripts), then the file to write
        #[arg(num_args = 2.., required = true, value_names = ["INPUT", "OUTPUT"])]
        files: Vec<PathBuf>,
        /// The new format, when the file ending does not say it
        #[arg(long)]
        to: Option<String>,
        /// Save this transfer to run again
        #[arg(long, value_name = "FILE")]
        save: Option<PathBuf>,
        #[command(flatten)]
        o: Opts,
    },
    /// Say what a transfer would change or lose, without writing anything
    Check {
        input: PathBuf,
        #[arg(long)]
        to: String,
        #[command(flatten)]
        o: Opts,
    },
    /// Run a saved transfer (.prismtransfer)
    Run {
        file: PathBuf,
        /// Replace a file that is already there
        #[arg(long)]
        overwrite: bool,
        /// Agree to what a saved transfer from someone else must ask for: other folders, networks and outside documents
        #[arg(long)]
        trust: bool,
        /// Save the details as a text file
        #[arg(long, value_name = "FILE")]
        report: Option<PathBuf>,
    },
    /// Convert every file in a folder the same way
    Folder {
        input: PathBuf,
        #[arg(long)]
        to: String,
        /// The folder for the new files
        #[arg(long)]
        out: PathBuf,
        #[command(flatten)]
        o: Opts,
    },
    /// List the formats
    Formats,
}

#[derive(Args)]
struct Opts {
    /// Replace files that are already there
    #[arg(long)]
    overwrite: bool,
    /// Save the details as a text file
    #[arg(long, value_name = "FILE")]
    report: Option<PathBuf>,
    /// The format of the file to read, when it cannot be told
    #[arg(long, value_name = "FORMAT")]
    from: Option<String>,
    /// The sheet of a workbook, or the dataset of a transport file
    #[arg(long)]
    sheet: Option<String>,
    /// The text encoding of the file, such as utf-8 or windows-1252
    #[arg(long)]
    encoding: Option<String>,
    /// How many rows stand above the data
    #[arg(long)]
    header_rows: Option<usize>,
    /// What separates the columns of the file to read
    #[arg(long, value_name = "CHARACTER")]
    read_delimiter: Option<String>,
    /// Do not use a SAS catalog found beside the file
    #[arg(long)]
    no_catalog: bool,
    /// Variables to keep, separated by commas
    #[arg(long, value_delimiter = ',')]
    keep: Vec<String>,
    /// Variables to leave out, separated by commas
    #[arg(long, value_delimiter = ',')]
    drop: Vec<String>,
    /// New names, as old=new, separated by commas
    #[arg(long, value_delimiter = ',')]
    rename: Vec<String>,
    /// Keep the cases for which this is true, as in "age >= 18 and not missing(trust)"
    #[arg(long = "where", value_name = "FILTER")]
    filter: Option<String>,
    /// A random sample: a number of cases, or a share such as 10%
    #[arg(long)]
    sample: Option<String>,
    /// The number that fixes which cases a sample takes
    #[arg(long)]
    seed: Option<u64>,
    /// What separates columns in new text files: comma, semicolon, tab or bar
    #[arg(long)]
    delimiter: Option<String>,
    /// The version of new SAS transport files
    #[arg(long, value_parser = clap::value_parser!(u8).range(5..=8))]
    xpt_version: Option<u8>,
    /// Do not write labels in a second file or sheet
    #[arg(long)]
    no_labels_file: bool,
    /// Take in the files a QDA project points to outside its package
    #[arg(long)]
    outside_files: bool,
    /// Write each case of a QDA project as a code too, because NVivo takes the text of a case from there
    #[arg(long)]
    case_codes: bool,
    /// The columns of a codebook in a table, as code=Name,parent=Group,definition=Notes,color=Shade
    #[arg(long, value_delimiter = ',')]
    columns: Vec<String>,
    #[arg(long, value_enum, default_value = "recode")]
    text_value_labels: TextArg,
    #[arg(long, value_enum, default_value = "shorten")]
    names: NamesArg,
    #[arg(long, value_enum, default_value = "stop")]
    long_text: LongArg,
    #[arg(long, value_enum, default_value = "separate")]
    missing_codes: MissArg,
}

#[derive(Clone, Copy, ValueEnum)]
enum TextArg {
    Recode,
    Drop,
}
#[derive(Clone, Copy, ValueEnum)]
enum NamesArg {
    Shorten,
    Stop,
}
#[derive(Clone, Copy, ValueEnum)]
enum LongArg {
    Stop,
    Cut,
}
#[derive(Clone, Copy, ValueEnum)]
enum MissArg {
    Separate,
    Merge,
}

impl Opts {
    fn saved(&self, inputs: &[PathBuf], output: &Path, to: Format) -> Result<saved::Saved> {
        let mut rename = std::collections::BTreeMap::new();
        for r in &self.rename {
            let (a, b) = r.split_once('=').ok_or_else(|| Error::settings(format!("\"{r}\" is not a new name. Write old=new.")))?;
            rename.insert(a.trim().into(), b.trim().into());
        }
        let mut book = saved::Book::default();
        for c in &self.columns {
            let (what, name) = c.split_once('=').ok_or_else(|| Error::settings(format!("\"{c}\" does not name a column. Write code=Name.")))?;
            let place = match what.trim() {
                "code" => &mut book.code,
                "parent" => &mut book.parent,
                "definition" => &mut book.definition,
                "color" | "colour" => &mut book.color,
                _ => return Err(Error::settings(format!("\"{what}\" is not a part of a codebook. The parts are code, parent, definition and color."))),
            };
            *place = Some(name.trim().into());
        }
        let text = |p: &PathBuf| p.to_string_lossy().into_owned();
        Ok(saved::Saved {
            version: 1,
            input: saved::Input {
                file: inputs.first().map(text).unwrap_or_default(),
                more: inputs.iter().skip(1).map(text).collect(),
                format: self.from.clone(),
                sheet: self.sheet.clone(),
                encoding: self.encoding.clone(),
                header_rows: self.header_rows,
                delimiter: self.read_delimiter.clone(),
                catalog: self.no_catalog.then_some(false),
            },
            output: saved::Out {
                file: output.to_string_lossy().into(),
                format: Some(to.id().into()),
                delimiter: self.delimiter.clone(),
                xpt_version: self.xpt_version,
                labels_file: self.no_labels_file.then_some(false),
                outside_files: self.outside_files.then_some(true),
                case_codes: self.case_codes.then_some(true),
            },
            codebook: book,
            variables: saved::Variables { keep: self.keep.clone(), drop: self.drop.clone(), rename },
            cases: saved::Cases { filter: self.filter.clone(), sample: self.sample.as_deref().map(Sample::parse), seed: self.seed },
            choices: Choices {
                text_value_labels: if matches!(self.text_value_labels, TextArg::Drop) { TextLabels::Drop } else { TextLabels::Recode },
                names: if matches!(self.names, NamesArg::Stop) { NameChoice::Stop } else { NameChoice::Shorten },
                long_text: if matches!(self.long_text, LongArg::Cut) { LongText::Cut } else { LongText::Stop },
                missing_codes: if matches!(self.missing_codes, MissArg::Merge) { MissingChoice::Merge } else { MissingChoice::Separate },
            },
        })
    }
}

fn keep_report(path: Option<&PathBuf>, text: &str) -> Result<()> {
    path.map_or(Ok(()), |p| std::fs::write(p, text).map_err(|e| Error::io("The details could not be saved", e)))
}

fn one(s: &saved::Saved, overwrite: bool, report: Option<&PathBuf>) -> Result<i32> {
    let src = open_all(&s.inputs(), s.input_format()?, &s.read_options()?)?;
    let mut t = s.target()?;
    t.overwrite = overwrite;
    let d = transfer::transfer(&src, &s.selection(), &t, Path::new(&s.output.file))?;
    println!("{}", transfer::sentence(&d.size, &d.findings, true));
    print!("{}", transfer::list(&d.findings));
    println!("\nWritten: {}", d.path.display());
    for p in &d.beside {
        println!("Beside it: {}", p.display());
    }
    keep_report(report, &transfer::report(&src, &t, &d.size, &d.findings, Some(&d)))?;
    Ok(transfer::exit_code(&d.findings))
}

fn run(cli: Cli) -> Result<i32> {
    match cli.what {
        What::Convert { mut files, to, save, o } => {
            let output = files.pop().unwrap_or_default();
            let ext = output.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
            let to = match to {
                Some(f) => saved::word(&f)?,
                None => Format::from_ext(&ext).ok_or_else(|| Error::settings("The ending of the new file does not say its format. Add --to, as in --to stata."))?,
            };
            let s = o.saved(&files, &output, to)?;
            let code = one(&s, o.overwrite, o.report.as_ref())?;
            if let Some(p) = save {
                s.store(&p)?;
                println!("Saved: {}", p.display());
            }
            Ok(code)
        }
        What::Check { input, to, o } => {
            let f = saved::word(&to)?;
            let s = o.saved(std::slice::from_ref(&input), &input.with_extension(f.ext()), f)?;
            let src = open(&input, s.input_format()?, &s.read_options()?)?;
            let t = s.target()?;
            let c = transfer::check(&src, &s.selection(), &t)?;
            println!("{}", transfer::sentence(&c.size, &c.findings, false));
            print!("{}", transfer::list(&c.findings));
            for q in &c.questions {
                println!("\nDecide first: {}", q.message);
            }
            keep_report(o.report.as_ref(), &transfer::report(&src, &t, &c.size, &c.findings, None))?;
            Ok(if c.questions.is_empty() { transfer::exit_code(&c.findings) } else { 3 })
        }
        What::Run { file, overwrite, trust, report } => {
            let s = saved::Saved::load(&file)?;
            let mut asks = s.asks(&file);
            if s.output.outside_files == Some(true) {
                asks.push("It copies documents from this computer into the new file, if the project names them.".into());
            }
            if !trust && !asks.is_empty() {
                return Err(Error::settings(format!("This saved transfer needs your agreement.\n  {}\nIf you trust it, run it again with --trust.", asks.join("\n  "))));
            }
            one(&s, overwrite, report.as_ref())
        }
        What::Folder { input, to, out, o } => {
            let f = saved::word(&to)?;
            let s = o.saved(std::slice::from_ref(&input), &out.join(format!("x.{}", f.ext())), f)?;
            let mut t: Target = s.target()?;
            t.overwrite = o.overwrite;
            let sel: Selection = s.selection();
            let list = folder::files(&input, f)?;
            if list.is_empty() {
                return Err(Error::settings("This folder has no files that can become this format."));
            }
            let items = folder::convert(&list, &out, &s.read_options()?, &sel, &t, |k, n, p| eprintln!("{} of {n}: {}", k + 1, open::file_name(p)))?;
            print!("{}", folder::report(&items).replace("\r\n", "\n").trim_start_matches("Prism Transfer\n\n"));
            keep_report(o.report.as_ref(), &folder::report(&items))?;
            Ok(items.iter().map(|i| i.result.as_ref().map_or(3, |d| transfer::exit_code(&d.findings))).max().unwrap_or(0))
        }
        What::Formats => {
            for f in Format::ALL {
                println!("{:<11} {:<38} {}", f.id(), f.name(), if f.writes() { "read and write" } else { "read only" });
            }
            Ok(0)
        }
    }
}

fn main() {
    // A fault in a reader becomes a plain message, so its own report is not shown.
    std::panic::set_hook(Box::new(|_| ()));
    let cli = Cli::try_parse().unwrap_or_else(|e| {
        let code = if e.use_stderr() { 3 } else { 0 };
        drop(e.print());
        std::process::exit(code)
    });
    std::process::exit(run(cli).unwrap_or_else(|e| {
        eprintln!("{e}");
        3
    }))
}

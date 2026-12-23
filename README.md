# Prism Transfer

A small, free desktop program with one job: it turns a research data file from one format into another and keeps as much of the file's information as the new format allows. It handles statistics files and qualitative project files, works on its own, and keeps files on your computer.

Choose a file, choose a format, click Transfer. Before anything is written, the window says what the new format cannot hold.

- `RUN PRISM TRANSFER.bat` starts the program from this source.
- `TEST PRISM TRANSFER.bat` runs every test and writes `docs/VALIDATION-REPORT.md`.
- `BUILD PRISM TRANSFER INSTALLER.bat` builds the Windows installer from a tagged commit.
- `.github/workflows/mac.yml` tests and builds the version for Apple silicon Macs on GitHub.

## Formats

| Reads and writes | Reads only |
| --- | --- |
| SPSS .sav, Stata .dta, SAS transport .xpt, R .rds, PrismStat .pstat, Excel .xlsx, delimited text, QDA projects .qdpx, codebooks .qdc | SPSS .zsav, SAS .sas7bdat, JASP .jasp, Excel .xls and .xlsb, OpenDocument .ods, transcripts (.docx, .txt, .vtt, .srt) |

The guide is in [docs/guide/guide.md](docs/guide/guide.md), and is also the help inside the program. A Quick Start and a User Guide with pictures are in [docs/illustrated-guide](docs/illustrated-guide). What was checked, and what was not, is in [docs/VALIDATION-REPORT.md](docs/VALIDATION-REPORT.md) and [TESTING-TODO.md](TESTING-TODO.md).

The full description is in `docs/SPECIFICATION.md`. Licensed under the Apache License 2.0; see `LICENSE`, `NOTICE` and `THIRD-PARTY.md`.

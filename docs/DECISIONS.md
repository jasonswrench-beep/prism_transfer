# Decisions

Choices made while building, each with its reason. The specification comes first; an entry says so when it changes a default.

1. **Release number 0.1.0** until the owner publishes the first release.
2. **Builds run on CPUs 16 to 31** when a computer has 32 or more, as in the sibling Prism tools, because the performance cores of the owner's computer are unstable under long builds.
3. **The window has its own Cargo workspace**, as in the sibling tools, so the engine's tests stay fast and never need a window.
4. **Compressed SPSS files (.zsav) are read, and .sav is written.** The .sav file is already compressed, opens in more programs, and holds the same things.
5. **Many missing letters become one SPSS range.** SPSS declares at most three missing codes, or a range and one code. A Stata or SAS variable may use up to 27 missing letters. Three or fewer become codes from -99 down. More become numbers side by side, declared as one range, so every reason stays separate and labelled. The specification said to keep three and list the rest as lost; this keeps them all. Where the variable already declares too many codes, the cells become ordinary missing values and the list says so.
6. **Labels on numbers that are not whole do not go to Stata.** Stata labels whole numbers only. The value stays as it is and the label is listed as lost.
7. **Each writer first makes a copy the format can hold exactly.** The check and the result come from the same step, so they cannot disagree. The new file is read back and compared with that copy before it takes its name.
8. **Stata notes carry the numbers of missing codes.** When -99 becomes `.a`, a note on the variable says "Missing .a was -99, Refused". People can read it in Stata, and Prism Transfer uses it to give the number back.
9. **Labelled text with more than 255 other answers stays text.** Stata and .pstat label numbers only, so labelled text becomes numbered codes. A variable with a few labelled words among hundreds of different answers is not a coded variable. Its text stays and its labels are listed as lost.
10. **Labels travel beside a CSV file in one plain table.** `<name>-labels.csv` has four columns: variable, kind, value, label. Excel workbooks hold the same table on a second sheet named Labels. Prism Transfer reads both back, so a round trip loses nothing. A person can read them too.
11. **R files keep the measurement level in a plain attribute**, `measurement_level`, because R has no usual place for it. Factors come back as factors.
12. **R files are written in version 2 form**, which every R since 2.3 opens.
13. **SAS transport files do not name custom formats.** A transport file cannot hold value labels, and SAS stops with an error when a file names a format it cannot find. The labels go in `<name>-formats.sas`, which makes the formats and attaches them.
14. **Version 5 transport files can hide empty cases at the end.** The format fills its last record with blanks and does not say how many cases it has. Version 8, the default, says so.
15. **JASP text categories keep the value that was typed**, with JASP's label as a value label, so nothing is replaced.
16. **Security notices are checked against osv.dev** for every pinned package, by public package name and version only. On 2026-12-21, 515 packages had none.
17. **Columns whose values do not show what they are get a "type" row in the labels list.** An empty date column, text that looks like numbers, or empty cases at the end would otherwise read back as something else.
18. **A labels file left from an earlier transfer is replaced or removed with its CSV**, once the person agrees to replace. An old one would give the new file the wrong labels.
19. **A comparison with a missing value is neither true nor false**, as in SPSS and SAS. A case stays only when the whole filter is true. A code declared missing counts as missing unless the filter names it: `q1 = -99` finds the refusals.
20. **Choosing fewer variables or cases is not a loss.** The result says how many went across, under "Good to know", and the exit code stays 0.
21. **In a folder, two files with one name** (wave1.sav and wave1.csv) become wave1 and wave1_2.
22. **Tests make up datasets and send each through every format.** Any difference that the findings do not mention fails the test. `PT_SEEDS=from-to` runs more of them.
23. **A QDA project is held as the standard's own tree of elements**, checked against its rules, not as a set of new types. Everything the standard knows goes through a copy untouched, and everything else is counted and listed. The specification's list of parts (coders, codes, sources and so on) is the list of elements.
24. **A `.txt` file is a transcript when it has speaker names or reads as sentences**, and a table when its lines hold the same separators. "Read this file as" settles a wrong guess.
25. **Several transcripts opened together make one project.** A speaker name found in two of them makes two cases, because "Interviewer" or "P1" need not be the same person.
26. **ELAN's second copy of a transcript goes back on the recording's transcript**, between sync points. A sync point made for this has a place in the text and no time, because the time is not known.
27. **A selection coded by several people becomes one selection for each**, at the same place, since some programs take the coder from the selection. The case table counts places, so its counts do not change.
28. **Documents' own variables go to their case** when all the documents of the case agree. Otherwise they are listed as lost.
29. **Outside files are taken in only when agreed, only from drives of this computer, and only documents, pictures and recordings.** A project cannot use this to collect other files.
30. **The parent in a codebook table is a name**, or the whole path ("Barriers > Cost") when several codes share the name. A parent with no row of its own becomes a group.
31. **The PDF reader `hayro-syntax`** (MIT or Apache 2.0) reads page sizes only, to put areas from QualCoder right.
32. **The window's settings are a saved transfer.** What is shown, saved and run is one thing, so a saved transfer cannot do something else than the window did.
33. **Check for updates opens the download page in the browser.** The program itself then has no code that connects to anything.
34. **The help pages are the files in `docs/guide`**, built into the program, so the two cannot differ.
35. **If the file changed since it was opened, it is read again** before the check and the transfer.
36. **Variables and cases can be chosen when the new file is a table.** A project or a codebook is copied whole.
37. **The fuzzer is a program of this repository** (`crates/transfer-engine/examples/fuzz.rs`) that damages sound files, also inside archives and compressed data. The usual coverage-guided tools need a nightly Rust compiler. It first proves that it sees a planted fault. `.xls` and `.xlsb` files have no synthetic sample to start from, so for them only wrong and damaged beginnings are tried.
38. **Measured limits.** A CSV of 1,000,000 cases and 30 variables (134 MB) opens in about 7 seconds in the window and is written as .sav in about 2. Memory reached 1.8 GB on the command line. Files past 2 GB, or that unpack to more than 4 GB, get a plain message.
39. **Long SPSS text fills all 255 bytes of each piece.** The code brought in from Prism Codebook used 252 of them, in the reader and the writer alike, so its own round trips agreed while text over 255 bytes from other programs lost characters. PSPP and haven settled it. A `.sav` written by a version of Prism Codebook with that fault shows three spaces inside long text here, as it does in other programs.
40. **Outside programs are checked in both directions:** they read what is written here, and files they wrote are read here. A round trip alone cannot find a mistake that the reader and the writer share.
41. **`SIGN PRISM TRANSFER INSTALLER.bat`** builds and signs in one step, because every program inside the installer is signed as well. Only the owner runs it. Replaced by entry 44.
42. **The icon is the owner's official set, in its charcoal version**, for the program, the installer, the Mac bundle and the window's header. The other Prism programs use the same dark tile, and the Mac file comes only that way. The transparent version is for the website.
43. **Release number 0.1.1** carries the official icons. The `v0.1.0` tag was already on GitHub, and a pushed tag does not move.
44. **The signing file is not kept in this repository.** The owner signs with his own release file, as for his other apps: it builds from a clean checkout of the newest version tag, signs in only for the build, and signs out at the end. It runs `app/BUILD-INSTALLER.ps1 -Sign`, which stays here.
45. **A saved transfer is treated as a file from a stranger.** It asks before it reads or writes on another computer, saves outside its own folder, or takes in documents a project names, and it asks each time, because the file cannot prove who made it. A yes to a project's documents is for that project only, and is not carried into a folder conversion. The command line needs `--trust` for the same things.
46. **A new file always has an ending of its format.** Otherwise text could be saved as a program, such as a `.bat`. A `.dat` file of text is therefore refused; `.txt` does the same work. Names with a colon or a hidden character are refused as well, because Windows reads them as another name.
47. **Converting a folder never replaces an original**, even when the person agreed to replace files. The new file gets a number instead, and so does a file whose labels file another new file already has.
48. **Release number 0.1.2** carries the fixes from the security review of 0.1.1.
49. **The Mac version is built by GitHub** (`.github/workflows/mac.yml`), for Apple silicon and macOS 11 or later. Every push to `main` runs the tests on a Mac and opens the program once. A version tag makes the signed and notarized `.dmg` and puts it on a draft release. Publishing is always the owner's step.
50. **The questions a saved transfer asks work the same on a Mac.** A Mac leaves the `..` in a path, so the program takes it out itself before anything is checked, shown or used. `/net` and `/Network` count as other computers there, because using a name in them connects. A shared folder that is already connected looks like any other folder on a Mac, so it is treated as one.
51. **Release number 0.1.3** is the first with a Mac version. Nothing else changes on Windows.
52. **The illustrated guide is kept in `docs/illustrated-guide`** as PDF and Word: a Quick Start of nine exercises and a full User Guide, both for 0.1.3. They are made in OpenStage Capture, and these are copies, so changes are made in the project there and exported again. The help inside the program stays in `docs/guide`. All the data in the pictures is invented.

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

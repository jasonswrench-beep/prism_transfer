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

# CSV and delimited text (.csv, .tsv, .txt)

**Reads** text with columns separated by commas, tabs, semicolons or another character, and finds out which. **Writes** UTF-8.

## What it keeps

- Names and values
- Labels and missing codes, in a second file named after the first with `-labels.csv`. Keep the two together: Prism Transfer reads both back.

## Good to know

- Dates are written as 2026-12-21.
- Survey exports often have two or three rows above the data. Prism Transfer finds them and uses the question text as labels.
- If letters look wrong, choose another encoding under Format settings.
- Cells that begin with `=`, `+`, `-` or `@` are listed, because a spreadsheet program may run them as formulas.

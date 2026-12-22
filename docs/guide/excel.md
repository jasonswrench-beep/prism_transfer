# Excel and OpenDocument (.xlsx, .xlsm, .xls, .xlsb, .ods)

**Reads** one sheet of a workbook. **Writes** .xlsx.

## What it keeps

- Names, numbers, text, dates and times
- Labels and missing codes, on a second sheet named Labels. Prism Transfer reads that sheet back.

## Good to know

- If a workbook has several sheets, choose one on the window.
- Survey exports often have two or three rows above the data: names, question text, and an ID row. Prism Transfer finds them and uses the question text as labels. You can set the number of rows under Format settings.
- Text that begins with `=` is written as text, so it never runs as a formula.
- A sheet holds 1,048,576 rows and 16,384 columns.

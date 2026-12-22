# QDA codebook (.qdc)

The open REFI-QDA standard for codebooks. **Reads and writes** .qdc.

## What it keeps

- Codes, the codes under them, definitions and colors

## As a table

A codebook becomes a table with one row for each code, and the columns **code**, **parent**, **definition** and **color**. A table with a column of code names becomes a codebook.

- The parent is the name of the code above. When several codes share that name, write the whole path, as in `Barriers > Cost`.
- Colors look like `#FF8800`.
- If your columns have other names, open Format settings and say which column holds the codes.

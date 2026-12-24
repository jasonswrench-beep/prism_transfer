# QDA project (.qdpx)

The open REFI-QDA standard for moving a whole project between programs for qualitative analysis. **Reads and writes** .qdpx.

## What a copy keeps

- Everything the standard describes: coders, codes, documents, selections, codings, notes, cases, variables, sets and links
- It also repairs known problems, such as codings that sit a few letters off because of line breaks. Each repair is listed.

## As a table

A project can also become a file for statistics, with one row for each case:

- `case_id`, `case_name`, and the variables of the case
- `documents`, the number of documents the case holds
- for each code, `code_1_present` (0 or 1) and `code_1_count`, with the code's full name as the label

A code's count holds its own codings, and not those of the codes under it. A case without a document has missing values, not 0. NVivo writes the text of a case as a code with the name of the case; that code is used for the row and gets no columns. If the project has no cases, there is one row for each document.

## Good to know

- A project without codes gets one, named "New code", because some programs cannot open a project without any. Rename it or delete it.
- In NVivo, tick "Import code colors" when you open the project, or the colors stay behind.
- NVivo takes the names of the cases, but not which passages belong to them. To give it both, open **More options**, then **Format settings**, and tick "For NVivo: write each case as a code too". Leave it off for other programs, which would show each case in the list of codes.
- QualCoder takes the names of the cases only, and MAXQDA leaves the cases out. Texts, codes and codings arrive in all three.
- Some projects point to recordings outside the file. They stay outside unless you choose to take them in, under Format settings. A saved transfer that takes them in shows you their names and asks each time.
- Project files that only one program can open are not read. In that program, export the project as REFI-QDA.

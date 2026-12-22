# SAS transport (.xpt) and SAS data (.sas7bdat)

**Reads** .sas7bdat, and .xpt versions 5 and 8. **Writes** .xpt, version 8 unless you choose 5.

## What it keeps

- Names up to 32 characters and labels up to 256 (version 5: 8 and 40)
- Missing reasons, `._` and `.A` to `.Z`
- Dates, times, and dates with times

## Good to know

- A transport file has no place for value labels. They go in a second file, named after the first with `-formats.sas`. Run it in SAS to make the formats and attach them.
- Labels of a .sas7bdat live in a catalog, a .sas7bcat file. When one with the same name is beside your file, its labels are used.
- If a transport file holds several datasets, choose one on the window.
- Version 5 cannot tell empty cases at the end of the file from its own filling. Version 8 can.

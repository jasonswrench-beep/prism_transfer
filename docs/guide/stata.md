# Stata (.dta)

**Reads** versions 113 to 115 and 117 to 119. **Writes** version 118, which Stata 14 and later open, or 119 when there are more than 32,767 variables.

## What it keeps

- Names up to 32 characters, with letters of any language
- Variable labels up to 80 characters, and labels on whole numbers
- Up to 26 missing reasons for each variable, `.a` to `.z`, with their labels
- Dates, times, and dates with times
- Measurement levels, as notes on the variables

## Good to know

- Missing codes become `.a`, `.b` and so on, so "Refused" and "Don't know" stay separate. A note on the variable keeps the number each one had, and Prism Transfer uses it to give the number back.
- Stata cannot label text. Text with labels becomes numbered codes with the same labels, unless you choose otherwise under Format settings.
- A file saved as version 120 or 121 has alias variables. In Stata, save it again without them.

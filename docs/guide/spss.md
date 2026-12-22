# SPSS (.sav, .zsav)

**Reads** .sav and .zsav. **Writes** .sav, which is already compressed.

## What it keeps

- Variable names up to 64 bytes, variable labels and value labels
- Missing codes with their meanings: up to three codes, or one range and one code
- Measurement level (nominal, ordinal, scale)
- Dates, times, and dates with times
- Text up to 32,767 bytes

## Good to know

- Missing reasons from Stata or SAS, such as `.a` for "Refused", become their own missing codes with their labels, starting at -99 and going down. More than three become one range, so each reason stays separate.

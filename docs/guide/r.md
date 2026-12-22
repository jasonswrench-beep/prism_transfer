# R (.rds)

**Reads** a file that holds one data frame or tibble. **Writes** a data frame that every R since 2.3 opens with `readRDS`.

## What it keeps

- Names of any length, variable labels and value labels
- Missing codes and ranges, in the way the haven package stores them
- Missing reasons such as `.a`
- Factors, dates, times, and dates with times
- The measurement level, in an attribute named `measurement_level`

## Good to know

- To see labels in R, load the haven package. The data opens without it.

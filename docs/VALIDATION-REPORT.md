# Validation report

Written by `TEST PRISM TRANSFER.bat` on 2026-12-23, from commit 688a234 with changes not yet committed.

Every file used is invented. A check whose program is not on this computer is reported as skipped.

| Check | Result | Detail |
| --- | --- | --- |
| Engine tests | passed | 70 passed, 0 failed, in 19 seconds |
| Licences | passed | every dependency has an accepted licence |
| Window interface | passed | type check and build |
| Contrast of text and controls | passed | 3 looks pass |
| R (haven, readRDS) reads .sav, .dta, .xpt and .rds | passed | 173 comparisons, 0 different |
| PSPP reads .sav | passed | 4 comparisons, 0 different, labels found |
| pyreadstat reads .sav, .dta and .xpt | passed | 14 comparisons, 0 different |
| Prism Transfer reads files haven and pyreadstat wrote | passed | 40 comparisons, 0 different, 7 files by haven and pyreadstat |
| openpyxl reads .xlsx | passed | 7 comparisons, 0 different |
| The PSTAT-1 checker passes .pstat | passed | 10 variables, no fault |
| The published schema accepts .qdpx | passed | 3 projects written here |
| QualCoder and pyrefiqda open .qdpx | skipped | not installed here; TESTING-TODO.md has the steps for QualCoder |
| Value labels from a .sas7bcat | skipped | no invented catalog can be made without SAS; TESTING-TODO.md has the steps |
| Damaged files | passed | 196470 damaged files read, 65656 of them still sound enough to open; No panic, no hang and no runaway memory |

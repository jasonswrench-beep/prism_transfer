# Reads files Prism Transfer wrote with R and haven, and compares each with the invented study it was made from.
#   Rscript tools/outside_checks.R <folder with study.sav, .dta, .xpt, .rds and back.sav> <the original .sav>
# With "write" in place of the original it writes haven-made files to the folder instead, for Prism Transfer to read.
if (!requireNamespace("haven", quietly = TRUE)) quit(status = 77)
library(haven)
a <- commandArgs(TRUE); at <- function(f) file.path(a[1], f)
if (a[2] == "write") {
  long <- paste(sprintf("%05d", 0:119), collapse = "")
  num <- function(...) labelled(c(1, 2, ...), c(Yes = 1, No = 2), label = "Trusts the team")
  text <- c(long, "S\u00e3o Paulo", ""); day <- as.Date(c("2026-12-21", "1960-01-01", NA)); half <- c(0.5, -1e10, NA)
  made <- function(q) data.frame(q = q, half = half, town = I(text), day = day)
  plain <- function(d) { d$town <- as.character(d$town); d }
  write_sav(plain(made(labelled_spss(c(1, 2, -9), c(Yes = 1, No = 2, Refused = -9), na_values = -9, label = "Trusts the team"))), at("haven.sav"))
  write_dta(plain(made(num(tagged_na("a")))), at("haven.dta"))
  write_xpt(plain(made(num(tagged_na("A")))), at("haven.xpt"), version = 8)
  saveRDS(plain(made(num(tagged_na("a")))), at("haven.rds"))
  quit(status = 0)
}
from <- read_sav(a[2], user_na = TRUE)
bad <- 0; seen <- 0
same <- function(what, x, y) {
  seen <<- seen + 1
  if (!isTRUE(r <- all.equal(x, y, tolerance = 0, check.attributes = FALSE))) { bad <<- bad + 1; cat("DIFFERENT ", what, ": ", paste(r, collapse = "; "), "\n", sep = "") }
}
bare <- function(x) if (is.character(x)) ifelse(is.na(x), "", as.character(x)) else as.numeric(x)
label <- function(x) { l <- attr(x, "label", exact = TRUE); if (is.null(l)) "" else l }
labels <- function(x) { l <- attr(x, "labels", exact = TRUE); if (is.null(l)) character() else setNames(as.character(unclass(l)), names(l)) }
coded <- c("trust", "ranged")

# SPSS and R keep everything: values, labels, value labels, declared missing codes and ranges.
for (f in c("study.sav", "study.rds", "back.sav")) {
  d <- if (grepl("rds$", f)) readRDS(at(f)) else read_sav(at(f), user_na = TRUE)
  same(paste(f, "names"), names(d), names(from))
  for (n in names(from)) {
    same(paste(f, n), bare(d[[n]]), bare(from[[n]]))
    same(paste(f, n, "label"), label(d[[n]]), label(from[[n]]))
    same(paste(f, n, "value labels"), labels(d[[n]]), labels(from[[n]]))
    same(paste(f, n, "names of labels"), names(labels(d[[n]])), names(labels(from[[n]])))
  }
  if (f != "back.sav") {
    same(paste(f, "missing codes"), as.numeric(attr(d$trust, "na_values")), c(-99, -98))
    same(paste(f, "missing range"), as.numeric(attr(d$ranged, "na_range")), c(97, Inf))
  }
}
# Stata and SAS keep missing codes apart as .a, .b and .c.
for (f in c("study.dta", "study.xpt")) {
  d <- if (grepl("dta$", f)) read_dta(at(f)) else read_xpt(at(f))
  same(paste(f, "names"), names(d), names(from))
  # Stata cannot label text, so labelled text is labelled numbers there, and its times count from 1960.
  asked <- if (grepl("dta$", f)) c("sex", "site_name", "wake") else character()
  for (n in setdiff(names(from), c(coded, asked))) same(paste(f, n), bare(d[[n]]), bare(from[[n]]))
  for (n in names(from)) same(paste(f, n, "label"), label(d[[n]]), label(from[[n]]))
  same(paste(f, "trust"), as.numeric(d$trust), c(1, 5, NA, NA, NA))
  same(paste(f, "why trust is missing"), tolower(na_tag(d$trust)), c(NA, NA, "a", "b", NA))
  same(paste(f, "why ranged is missing"), tolower(na_tag(d$ranged)), c(NA, NA, "a", "b", "c"))
}
d <- read_dta(at("study.dta"))
same("study.dta sex", as.character(as_factor(d$sex)), c("Female", "Male", NA, "Male", "Female"))
same("study.dta site_name", as.character(as_factor(d$site_name))[1:4], c("North", "South", NA, "North"))
same("study.dta wake", as.numeric(d$wake) - as.numeric(as.POSIXct("1960-01-01", tz = "UTC")), as.numeric(from$wake))
l <- attr(d$trust, "labels")
same("study.dta value labels", names(l)[match(c(1, 5), as.numeric(l))], c("Strongly disagree", "Strongly agree"))
same("study.dta missing labels", names(l)[match(c("a", "b"), na_tag(l))], c("Refused", "Don't know"))
cat(seen, "comparisons,", bad, "different\n")
quit(status = if (bad) 1 else 0)

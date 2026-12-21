//! One module per statistics format. Each reader fills a [`Dataset`]. Each writer has two halves: `prepare` fits a copy
//! of the dataset to the format and says what that changes or loses, and `write` puts the copy in a file unchanged.

pub mod spss;
pub mod stata;

pub(crate) const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// A date is a whole day. A part of a day under a date format is dropped, and said.
pub(crate) fn whole_days(name: &str, x: &mut [f64]) -> Option<transfer_model::Finding> {
    let mut n = 0;
    for y in x.iter_mut().filter(|y| y.fract() != 0.0 && !y.is_nan()) {
        *y = y.floor();
        n += 1;
    }
    (n > 0).then(|| transfer_model::Finding::lost(transfer_model::Topic::Dates, name, "Parts of a day under a format that shows dates only", n))
}

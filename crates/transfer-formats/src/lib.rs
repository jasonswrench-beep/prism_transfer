//! One module per statistics format. Each reader fills a [`Dataset`]. Each writer has two halves: `prepare` fits a copy
//! of the dataset to the format and says what that changes or loses, and `write` puts the copy in a file unchanged.

pub mod csv;
pub mod excel;
pub mod jasp;
pub mod pstat;
pub mod rds;
pub mod sas;
pub mod spss;
pub mod stata;
pub mod table;

use std::io::{Cursor, Read};
use transfer_model::*;

pub(crate) const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// A date is a whole day. A part of a day under a date format is dropped, and said.
pub(crate) fn whole_days(name: &str, x: &mut [f64]) -> Option<Finding> {
    let mut n = 0;
    for y in x.iter_mut().filter(|y| y.fract() != 0.0 && !y.is_nan()) {
        *y = y.floor();
        n += 1;
    }
    (n > 0).then(|| Finding::lost(Topic::Dates, name, "Parts of a day under a format that shows dates only", n))
}

/// The labels of a true or false variable.
pub(crate) fn yes_no() -> Vec<ValueLabel> {
    vec![ValueLabel { value: Scalar::Num(0.0), label: "FALSE".into() }, ValueLabel { value: Scalar::Num(1.0), label: "TRUE".into() }]
}

/// Opens an archive after checking that it is of a sane size once unpacked.
pub fn guard_zip(b: &[u8]) -> Result<zip::ZipArchive<Cursor<&[u8]>>> {
    let mut z = zip::ZipArchive::new(Cursor::new(b)).map_err(|_| Error::damaged("This file is damaged: the archive inside it cannot be opened."))?;
    if z.len() > limits::ENTRIES {
        return Err(Error::too_large("This file holds more than 50,000 parts, more than this release can work with."));
    }
    // Deflate cannot pack more than about 1,032 to 1, so a small archive needs no counting.
    if (b.len() as u64).saturating_mul(1_100) > limits::UNPACKED {
        let mut total = 0;
        for i in 0..z.len() {
            let Ok(f) = z.by_index(i) else { continue };
            total += std::io::copy(&mut f.take(limits::UNPACKED - total + 1), &mut std::io::sink()).unwrap_or(0);
            if total > limits::UNPACKED {
                return Err(Error::too_large("This file unpacks to more than 4 GB, more than this release can work with."));
            }
        }
    }
    Ok(z)
}

/// One part of an archive, or `None` when it has no such part.
pub fn unzip(z: &mut zip::ZipArchive<Cursor<&[u8]>>, name: &str) -> Result<Option<Vec<u8>>> {
    let Ok(f) = z.by_name(name) else { return Ok(None) };
    let mut out = Vec::new();
    f.take(limits::UNPACKED + 1).read_to_end(&mut out).map_err(|_| Error::damaged("This file is damaged: a part of it cannot be unpacked."))?;
    if out.len() as u64 > limits::UNPACKED {
        return Err(Error::too_large("This file unpacks to more than 4 GB, more than this release can work with."));
    }
    Ok(Some(out))
}

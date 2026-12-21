//! What every reader fills and every writer empties: the dataset model, the findings that say what a transfer keeps,
//! changes or loses, and the changes several writers share (names, missing values, labels, dates).

pub mod compare;
pub mod dates;
pub mod error;
pub mod finding;
pub mod model;
pub mod names;
pub mod options;
pub mod prep;
pub mod text;

pub use error::{Error, ErrorKind, Result};
pub use finding::{summary, Finding, Kind, Topic};
pub use model::*;
pub use options::*;

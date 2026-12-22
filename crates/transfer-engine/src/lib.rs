//! What the window and the command line share: recognising files, the check, transfers, choosing variables and cases,
//! saved transfers and folders.

pub mod detect;
pub mod expr;
pub mod folder;
pub mod format;
pub mod open;
pub mod saved;
pub mod select;
pub mod session;
pub mod transfer;

pub use format::Format;
pub use open::{open, open_all, Opened};
pub use select::Selection;
pub use transfer_qda::codebook::Columns;
pub use transfer::{check, transfer, Checked, Done, Target};

/// Runs a reader or writer, turning a panic into a plain message. Readers should never panic; this keeps the window
/// alive if one from another project does.
pub(crate) fn guarded<T>(what: &str, f: impl FnOnce() -> transfer_model::Result<T>) -> transfer_model::Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| Err(transfer_model::Error::damaged(what)))
}

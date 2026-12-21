//! Errors in plain words. Every message says what happened and, where there is something to do, what to do next.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// The file is damaged, or is not what its name says.
    Damaged,
    /// The file is sound, and this release does not read or write it.
    Unsupported,
    /// The file is past the stated limits.
    TooLarge,
    /// The person has to decide something first. The name is the choice in [`crate::Choices`] that settles it.
    Needs(&'static str),
    Cancelled,
    /// The disk or the operating system refused.
    Io,
    /// A setting or a saved transfer is wrong.
    Settings,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub kind: ErrorKind,
    pub message: String,
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Error { kind, message: message.into() }
    }
    pub fn damaged(m: impl Into<String>) -> Self {
        Self::new(ErrorKind::Damaged, m)
    }
    pub fn unsupported(m: impl Into<String>) -> Self {
        Self::new(ErrorKind::Unsupported, m)
    }
    pub fn too_large(m: impl Into<String>) -> Self {
        Self::new(ErrorKind::TooLarge, m)
    }
    pub fn settings(m: impl Into<String>) -> Self {
        Self::new(ErrorKind::Settings, m)
    }
    pub fn io(what: &str, e: std::io::Error) -> Self {
        let why = match e.kind() {
            std::io::ErrorKind::NotFound => "it is not there. It may have been moved, renamed or deleted.".to_string(),
            std::io::ErrorKind::PermissionDenied => "the computer did not allow it. Close the file if another program has it open, or choose another folder.".to_string(),
            std::io::ErrorKind::StorageFull => "the disk is full. Make some room, or choose another folder.".to_string(),
            _ => format!("the computer said: {e}."),
        };
        Self::new(ErrorKind::Io, format!("{what}: {why}"))
    }
    pub fn cancelled() -> Self {
        Self::new(ErrorKind::Cancelled, "The transfer was cancelled. No file was written.")
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

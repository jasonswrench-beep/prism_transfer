//! Qualitative files: REFI-QDA projects (.qdpx) and codebooks (.qdc), transcripts, and one row per case.
//!
//! A project is held as the tree of elements of the REFI-QDA standard, checked against the standard's own rules when it
//! is read ([`schema`]). Nothing the standard knows is lost on the way through, and what it does not know is counted.

pub mod cases;
pub mod codebook;
mod fixes;
pub mod project;
pub mod schema;
pub mod transcript;
pub mod xml;

pub use codebook::Codebook;
pub use project::Project;

/// The `origin` of every file this program writes.
pub const ORIGIN: &str = "Prism Transfer";

/// An identifier in the form the standard wants, always the same for the same words.
pub fn guid(parts: &[&str]) -> String {
    use sha2::Digest;
    let mut h = sha2::Sha256::new();
    for p in parts {
        h.update((p.len() as u64).to_le_bytes());
        h.update(p.as_bytes());
    }
    let mut b: Vec<u8> = h.finalize()[..16].to_vec();
    b[6] = (b[6] & 0x0f) | 0x50;
    b[8] = (b[8] & 0x3f) | 0x80;
    let x: String = b.iter().map(|b| format!("{b:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &x[..8], &x[8..12], &x[12..16], &x[16..20], &x[20..])
}

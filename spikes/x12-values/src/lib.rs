//! X12: a value followed through calls, priced
//!
//! Reads the facts a value's chain through calls needs beside reef's own (`values`), lines them
//! up with a commit's files and call sites as an ingest resolves them (`repo`), follows a value's
//! steps (`chains`), draws a blind sample of them to judge by hand (`sample`), scores it
//! (`score`), and prices the facts' size and time (`price`).

pub mod chains;
pub mod price;
pub mod repo;
pub mod sample;
pub mod score;
pub mod values;

/// Writes a file, making its directory first
///
/// # Arguments
///
/// * `path` - Where it goes
/// * `bytes` - What it holds
pub fn write(path: &std::path::Path, bytes: impl AsRef<[u8]>) -> anyhow::Result<()> {
    // its directory, then the file
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, bytes)?;
    Ok(())
}

//! Anti-bomb guards and disk-space preflight (§5.3 #2).
//!
//! Ready-made [`Limits::default`] applies the ship-time thresholds; every method
//! returns [`ArchiveError::LimitExceeded`] / [`ArchiveError::DiskFull`] so the
//! caller can surface a stable error code.

use crate::ArchiveError;
use std::path::Path;

/// Maximum number of entries in a single archive.
pub const MAX_ENTRIES: u64 = 1_000_000;
/// A single entry may write at most this many bytes beyond its declared size.
pub const WRITE_TOLERANCE_BYTES: u64 = 16;
/// Compression-ratio bomb threshold (`uncompressed / compressed`).
pub const RATIO_LIMIT: u64 = 1000;
/// Ratio guard only engages once an entry exceeds this uncompressed size (1 GB).
pub const RATIO_MIN_BYTES: u64 = 1_000_000_000;
/// Free space that must remain on the target volume after extraction (1 GB).
pub const DISK_RESERVE_BYTES: u64 = 1_000_000_000;

/// Tunable guard thresholds. Use [`Limits::default`] for production values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub max_entries: u64,
    pub write_tolerance: u64,
    pub ratio_limit: u64,
    pub ratio_min_bytes: u64,
    pub disk_reserve: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_entries: MAX_ENTRIES,
            write_tolerance: WRITE_TOLERANCE_BYTES,
            ratio_limit: RATIO_LIMIT,
            ratio_min_bytes: RATIO_MIN_BYTES,
            disk_reserve: DISK_RESERVE_BYTES,
        }
    }
}

impl Limits {
    /// Reject archives that declare more than [`Limits::max_entries`] entries.
    pub fn check_entry_count(&self, count: u64) -> Result<(), ArchiveError> {
        if count > self.max_entries {
            return Err(ArchiveError::LimitExceeded(format!(
                "entry count {count} exceeds limit {}",
                self.max_entries
            )));
        }
        Ok(())
    }

    /// Reject an entry that writes far more bytes than its header declared
    /// (tolerance: [`Limits::write_tolerance`]).
    pub fn check_entry_write(&self, declared: u64, written: u64) -> Result<(), ArchiveError> {
        if written > declared.saturating_add(self.write_tolerance) {
            return Err(ArchiveError::LimitExceeded(format!(
                "entry wrote {written} bytes, declared {declared} (tolerance {})",
                self.write_tolerance
            )));
        }
        Ok(())
    }

    /// Reject a compression-ratio bomb: ratio over the limit **and** the entry
    /// expands past [`Limits::ratio_min_bytes`].
    pub fn check_ratio(&self, compressed: u64, uncompressed: u64) -> Result<(), ArchiveError> {
        if uncompressed > self.ratio_min_bytes {
            let over_limit =
                compressed == 0 || uncompressed > compressed.saturating_mul(self.ratio_limit);
            if over_limit {
                return Err(ArchiveError::LimitExceeded(format!(
                    "compression ratio too high: {compressed} compressed -> {uncompressed} bytes"
                )));
            }
        }
        Ok(())
    }

    /// Ensure the volume holding `path` keeps at least [`Limits::disk_reserve`]
    /// free after reserving `needed` bytes for this extraction.
    pub fn ensure_disk_space(&self, path: &Path, needed: u64) -> Result<(), ArchiveError> {
        let available = available_space(path)?;
        if available < needed.saturating_add(self.disk_reserve) {
            return Err(ArchiveError::DiskFull(format!(
                "need {needed} bytes + {} reserve, only {available} available",
                self.disk_reserve
            )));
        }
        Ok(())
    }
}

/// Free bytes available to the current user on the volume holding `path`.
///
/// Thin wrapper over `fs4::available_space`.
pub fn available_space(path: &Path) -> Result<u64, ArchiveError> {
    fs4::available_space(path).map_err(ArchiveError::from)
}

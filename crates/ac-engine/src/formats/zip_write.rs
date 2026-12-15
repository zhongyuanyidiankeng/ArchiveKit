//! ZIP create backend (M2b: smart Stored, levels, AES-256).
//!
//! Verified against `zip = 9.9.0` (see the probes in `examples/api_probe.rs`
//! and `docs/HANDOFF.md`):
//! * `ZipWriter::new(W: Write + Seek)`, `start_file_with_options(options.name(&[u8]))`,
//!   `add_directory(name, options)` (forces Stored, never encrypted),
//!   `finish() -> W`.
//! * `SimpleFileOptions::{compression_method, compression_level(Option<i64>),
//!   last_modified_time(DateTime), large_file}`; level `None` is mandatory for
//!   `Stored` (the writer rejects a level on stored entries).
//! * Deflate levels 1..=9 use `flate2`; >9 switches to zopfli, so §5.5's
//!   1/6/9 map cleanly onto levels 1/6/9.
//! * `with_aes_encryption(AesMode::Aes256, &str)` writes WinZip AE-2 (CRC forced
//!   to 0, size in the 0x9901 extra field).
//! * The UTF-8 name flag (bit 11) is set only for names that are valid UTF-8
//!   **and** non-ASCII; ASCII names stay unflagged (ASCII is identical in UTF-8
//!   and CP437). The crate exposes no way to force the flag for ASCII names.

use std::fs::File;
use std::io::{BufWriter, Read, Write};
use std::path::Path;
use std::sync::atomic::Ordering;

use zip::result::ZipError;
use zip::write::SimpleFileOptions;
use zip::{AesMode, CompressionMethod, DateTime, ZipWriter};

use crate::error::{map_io, ArchiveError};
use crate::limits::Limits;
use crate::plan::{invalid, plan_entries, temp_path, PlannedEntry};
use crate::progress::ThrottledProgress;
use crate::{CreateReport, CreateRequest, Level, Progress, TaskCtx};

/// Streaming copy buffer (§5.4: 256 KiB, never load whole files).
const BUF_SIZE: usize = 256 * 1024;

/// §5.4 smart-stored list: formats that are already compressed.
const PRECOMPRESSED_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "webp", "mp3", "mp4", "mkv", "avi", "mov", "zip", "7z", "rar", "gz",
    "xz", "bz2", "zst", "docx", "xlsx", "pptx", "apk", "jar",
];

/// Entries at or above 4 GiB need a ZIP64 local header.
const ZIP64_ENTRY_THRESHOLD: u64 = u32::MAX as u64;

/// Create a ZIP archive from `req.inputs`.
pub fn create_zip(req: &CreateRequest, ctx: &TaskCtx<'_>) -> Result<CreateReport, ArchiveError> {
    if req.encrypt_names {
        return Err(ArchiveError::UnsupportedMethod(String::from(
            "ZIP cannot encrypt file names; use 7z for that",
        )));
    }
    let password = req.password.as_deref().filter(|value| !value.is_empty());
    let (entries, warnings) = plan_entries(&req.inputs)?;
    if entries.is_empty() {
        return Err(invalid("no input files to archive"));
    }
    Limits::default().check_entry_count(entries.len() as u64)?;
    let mut names = std::collections::HashSet::with_capacity(entries.len());
    for entry in &entries {
        if !names.insert(entry.archive_name.as_str()) {
            return Err(invalid(format!(
                "duplicate entry name {:?} (overlapping inputs?)",
                entry.archive_name
            )));
        }
    }

    let files = entries.iter().filter(|entry| !entry.is_dir).count() as u64;
    let dirs = entries.len() as u64 - files;
    let bytes_in: u64 = entries.iter().map(|entry| entry.size).sum();

    if let Some(parent) = req.dest_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(map_io)?;
        }
    }

    let temp = temp_path(&req.dest_path);
    let _ = std::fs::remove_file(&temp);
    if let Err(err) = write_archive(&temp, req.level, password, &entries, bytes_in, ctx) {
        let _ = std::fs::remove_file(&temp);
        return Err(err);
    }
    if let Err(err) = std::fs::rename(&temp, &req.dest_path) {
        let _ = std::fs::remove_file(&temp);
        return Err(map_io(err));
    }

    let bytes_out = std::fs::metadata(&req.dest_path).map_err(map_io)?.len();
    Ok(CreateReport {
        output_path: req.dest_path.clone(),
        entries: entries.len() as u64,
        files,
        dirs,
        bytes_in,
        bytes_out,
        warnings,
    })
}

/// Write every planned entry into `path`.
fn write_archive(
    path: &Path,
    level: Level,
    password: Option<&str>,
    entries: &[PlannedEntry],
    bytes_in: u64,
    ctx: &TaskCtx<'_>,
) -> Result<(), ArchiveError> {
    let file = File::create(path).map_err(map_io)?;
    let mut writer = ZipWriter::new(BufWriter::with_capacity(BUF_SIZE, file));
    let mut progress = ThrottledProgress::new(|sample: Progress| (ctx.on_progress)(sample));
    let mut done: u64 = 0;
    let mut buffer = vec![0u8; BUF_SIZE];

    for entry in entries {
        if ctx.cancel.load(Ordering::Relaxed) {
            return Err(ArchiveError::Cancelled);
        }
        let modified = dos_datetime(entry.mtime);
        if entry.is_dir {
            let mut options = SimpleFileOptions::default();
            if let Some(modified) = modified {
                options = options.last_modified_time(modified);
            }
            writer
                .add_directory(entry.archive_name.as_str(), options)
                .map_err(map_write_error)?;
            continue;
        }

        let stored = entry.size == 0 || is_precompressed(&entry.archive_name);
        let method = if stored {
            CompressionMethod::Stored
        } else {
            CompressionMethod::Deflated
        };
        let mut options = SimpleFileOptions::default()
            .compression_method(method)
            .large_file(entry.size >= ZIP64_ENTRY_THRESHOLD);
        if let Some(modified) = modified {
            options = options.last_modified_time(modified);
        }
        if !stored {
            options = options.compression_level(Some(level.zip_deflate_level()));
        }
        if let Some(password) = password {
            options = options.with_aes_encryption(AesMode::Aes256, password);
        }
        writer
            .start_file_with_options(options.name(entry.archive_name.as_bytes()))
            .map_err(map_write_error)?;

        let mut input = File::open(&entry.disk_path).map_err(map_io)?;
        loop {
            if ctx.cancel.load(Ordering::Relaxed) {
                return Err(ArchiveError::Cancelled);
            }
            let read = input.read(&mut buffer).map_err(map_io)?;
            if read == 0 {
                break;
            }
            writer.write_all(&buffer[..read]).map_err(map_io)?;
            done += read as u64;
            progress.emit(Progress {
                bytes_done: done,
                bytes_total: bytes_in,
                current: Some(entry.archive_name.clone()),
            });
        }
    }

    let mut buffered = writer.finish().map_err(map_write_error)?;
    buffered.flush().map_err(map_io)?;
    progress.finish(Progress {
        bytes_done: done,
        bytes_total: bytes_in,
        current: None,
    });
    Ok(())
}

/// `true` for the §5.4 already-compressed extensions (case-insensitive).
fn is_precompressed(name: &str) -> bool {
    let file_name = name.rsplit('/').next().unwrap_or(name);
    let Some((_, extension)) = file_name.rsplit_once('.') else {
        return false;
    };
    let extension = extension.to_ascii_lowercase();
    PRECOMPRESSED_EXTENSIONS.contains(&extension.as_str())
}

/// Convert Unix seconds to a DOS timestamp (treated as UTC, like the reader).
fn dos_datetime(unix_seconds: Option<i64>) -> Option<DateTime> {
    let seconds = unix_seconds?;
    let days = seconds.div_euclid(86_400);
    let within_day = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    DateTime::from_date_and_time(
        u16::try_from(year).ok()?,
        u8::try_from(month).ok()?,
        u8::try_from(day).ok()?,
        u8::try_from(within_day / 3_600).ok()?,
        u8::try_from((within_day % 3_600) / 60).ok()?,
        u8::try_from(within_day % 60).ok()?,
    )
    .ok()
}

/// Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    (if month <= 2 { year + 1 } else { year }, month, day)
}

/// Map write-side `zip` errors onto [`ArchiveError`].
fn map_write_error(err: ZipError) -> ArchiveError {
    match err {
        ZipError::Io(err) => map_io(err),
        ZipError::UnsupportedArchive(message) => {
            ArchiveError::UnsupportedMethod(message.to_owned())
        }
        other => ArchiveError::Internal(other.to_string()),
    }
}

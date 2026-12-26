//! ZIP read backend (M2a: list + extract).
//!
//! Verified against `zip = 9.9.0` (see `examples/api_probe.rs`):
//! * ZipIterable preserves duplicate names in central-directory order.
//! * Entry accessors used here: `name_raw`, `encrypted`, `size`, `compressed_size`,
//!   `is_dir`, `is_symlink`, `last_modified` (`DateTime -> (u16, u16)`).
//! * `ZipError::{InvalidArchive, UnsupportedArchive, InvalidPassword,
//!   CompressionMethodNotSupported, Io, FileNotFound}`.
//! * `ZipFile::flags()` is unusable outside the crate (the flag type lives in a
//!   private module), so the language-encoding bit is read from the local header.

use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use zip::result::ZipError;
use zip::unstable::read::ZipIterable;
use zip::ZipReadOptions;

use crate::encoding::FilenameDecoder;
use crate::error::{map_io, ArchiveError};
use crate::progress::ThrottledProgress;
use crate::safe_path::{has_reparse_ancestor, safe_join, to_verbatim};
use crate::{
    ArchiveReader, Entry, ExtractReport, ExtractRequest, OpenOptions, Overwrite, Progress, TaskCtx,
};

/// Stream buffer size (§5.4: 256 KiB, never load the whole archive).
const BUF_SIZE: usize = 256 * 1024;
/// General-purpose bit flag 11: file name is UTF-8.
const UTF8_FLAG: u16 = 0x0800;
/// Offset of the general-purpose flags inside a local file header.
const LOCAL_FLAGS_OFFSET: u64 = 6;

/// ZIP reader borrowing a `BufReader<File>` over the archive.
pub struct ZipReader {
    archive: ZipIterable<BufReader<File>>,
    /// Separate handle used to read raw local-header flags per entry.
    flag_file: File,
    body: BufReader<File>,
    decoder: FilenameDecoder,
    path: PathBuf,
}

impl ZipReader {
    /// Open a ZIP archive for reading.
    pub fn open(path: &Path, opts: &OpenOptions) -> Result<Self, ArchiveError> {
        let decoder = FilenameDecoder::from_override(opts.filename_encoding.as_deref())?;
        let file = File::open(path).map_err(map_io)?;
        let flag_file = File::open(path).map_err(map_io)?;
        let archive =
            ZipIterable::try_new(BufReader::with_capacity(BUF_SIZE, file), Default::default())
                .map_err(map_zip_error)?;
        Ok(Self {
            archive,
            flag_file,
            body: BufReader::with_capacity(BUF_SIZE, File::open(path).map_err(map_io)?),
            decoder,
            path: path.to_path_buf(),
        })
    }

    /// Archive path (kept for diagnostics / future re-open paths).
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Raw general-purpose flags from the entry's local header (`0` on any IO error).
    fn read_flags(file: &mut File, header_start: u64) -> u16 {
        let mut buf = [0u8; 2];
        if file
            .seek(SeekFrom::Start(
                header_start.saturating_add(LOCAL_FLAGS_OFFSET),
            ))
            .is_err()
            || file.read_exact(&mut buf).is_err()
        {
            return 0;
        }
        u16::from_le_bytes(buf)
    }
}

impl ArchiveReader for ZipReader {
    fn list(&mut self) -> Result<Vec<Entry>, ArchiveError> {
        let count = self.archive.len();
        crate::limits::Limits::default().check_entry_count(count as u64)?;
        let mut entries = Vec::with_capacity(count.min(4096));
        for item in self.archive.files().map_err(map_zip_error)? {
            let entry = item.map_err(map_zip_error)?;
            let (raw_name, utf8_flag, is_dir, size, packed, mtime, encrypted) = {
                let flags = Self::read_flags(&mut self.flag_file, entry.header_start());
                (
                    entry.name_raw().to_vec(),
                    flags & UTF8_FLAG != 0,
                    entry.is_dir(),
                    entry.size(),
                    entry.compressed_size(),
                    dos_to_unix(entry.last_modified()),
                    entry.encrypted(),
                )
            };
            let path = normalise_path(&self.decoder.decode_name(&raw_name, utf8_flag));
            entries.push(Entry {
                path,
                is_dir,
                size,
                packed_size: Some(packed),
                mtime,
                encrypted,
            });
        }
        Ok(entries)
    }

    fn extract(
        &mut self,
        req: &ExtractRequest,
        ctx: &TaskCtx<'_>,
    ) -> Result<ExtractReport, ArchiveError> {
        let count = self.archive.len();
        req.limits.check_entry_count(count as u64)?;
        std::fs::create_dir_all(&req.dest_dir).map_err(map_io)?;

        let mut bytes_total = 0u64;
        for item in self.archive.files().map_err(map_zip_error)? {
            if ctx.cancel.load(Ordering::Relaxed) {
                return Err(ArchiveError::Cancelled);
            }
            let item = item.map_err(map_zip_error)?;
            if !item.is_dir() && !item.is_symlink() {
                if req.entries.is_some() {
                    let flags = Self::read_flags(&mut self.flag_file, item.header_start());
                    let name = normalise_path(
                        &self
                            .decoder
                            .decode_name(item.name_raw(), flags & UTF8_FLAG != 0),
                    );
                    if !selected(req.entries.as_deref(), &name) {
                        continue;
                    }
                }
                bytes_total = bytes_total.saturating_add(item.size());
            }
        }
        req.limits.ensure_disk_space(&req.dest_dir, bytes_total)?;

        let mut report = ExtractReport::default();
        let mut done: u64 = 0;
        let mut progress = ThrottledProgress::new(|sample: Progress| (ctx.on_progress)(sample));

        for item in self.archive.files().map_err(map_zip_error)? {
            let entry = item.map_err(map_zip_error)?;
            if ctx.cancel.load(Ordering::Relaxed) {
                return Err(ArchiveError::Cancelled);
            }

            let (name, is_dir, is_symlink, declared, packed, encrypted) = {
                let flags = Self::read_flags(&mut self.flag_file, entry.header_start());
                (
                    normalise_path(
                        &self
                            .decoder
                            .decode_name(entry.name_raw(), flags & UTF8_FLAG != 0),
                    ),
                    entry.is_dir(),
                    entry.is_symlink(),
                    entry.size(),
                    entry.compressed_size(),
                    entry.encrypted(),
                )
            };

            if !selected(req.entries.as_deref(), &name) {
                continue;
            }

            let joined = match safe_join(&req.dest_dir, &name) {
                Ok(joined) => joined,
                Err(reason) => {
                    report.skipped += 1;
                    report
                        .warnings
                        .push(format!("skipped entry {name:?}: {reason}"));
                    continue;
                }
            };

            if is_symlink {
                report.skipped += 1;
                report
                    .warnings
                    .push(format!("skipped symlink entry {name:?}"));
                continue;
            }

            if has_reparse_ancestor(&req.dest_dir, &joined) {
                report.skipped += 1;
                report.warnings.push(format!(
                    "skipped entry {name:?}: parent is a reparse point (symlink/junction)"
                ));
                continue;
            }

            if is_dir {
                let verbatim = to_verbatim(&joined);
                std::fs::create_dir_all(&verbatim).map_err(map_io)?;
                continue;
            }

            let mut target = joined.clone();
            if target.exists() {
                match req.overwrite {
                    Overwrite::Skip => {
                        report.skipped += 1;
                        continue;
                    }
                    Overwrite::Overwrite => {}
                    Overwrite::Rename => target = unique_path(&joined),
                }
            }

            if let Some(parent) = target.parent() {
                let parent = to_verbatim(parent);
                std::fs::create_dir_all(&parent).map_err(map_io)?;
            }

            req.limits.check_ratio(packed, declared)?;

            // Open the entry before creating the output file, so a wrong password
            // or a corrupt entry never leaves an empty partial file behind.
            let password = req.password.as_deref().map(str::as_bytes);
            if encrypted && password.is_none() {
                return Err(ArchiveError::PasswordRequired);
            }
            let mut entry = entry
                .with_reader(&mut self.body, ZipReadOptions::new().password(password))
                .map_err(map_zip_error)?;
            let mut buffer = vec![0u8; BUF_SIZE];
            let mut written: u64 = 0;
            crate::layout::write_entry(&to_verbatim(&target), req.overwrite, |output| {
                loop {
                    if ctx.cancel.load(Ordering::Relaxed) {
                        return Err(ArchiveError::Cancelled);
                    }
                    let read = match entry.read(&mut buffer) {
                        Ok(0) => break,
                        Ok(read) => read,
                        Err(err) => {
                            return Err(map_entry_read_error(err, encrypted, password.is_some()))
                        }
                    };
                    output.write_all(&buffer[..read]).map_err(map_io)?;
                    written += read as u64;
                    req.limits.check_entry_write(declared, written)?;
                    done += read as u64;
                    progress.emit(Progress {
                        bytes_done: done,
                        bytes_total,
                        current: Some(name.clone()),
                    });
                }
                Ok(())
            })?;

            report.extracted += 1;
            report.bytes_written += written;
        }

        progress.finish(Progress {
            bytes_done: done,
            bytes_total,
            current: None,
        });
        Ok(report)
    }
}

/// `true` when the entry is selected by an optional path filter.
fn selected(filter: Option<&[String]>, name: &str) -> bool {
    let Some(filter) = filter else {
        return true;
    };
    filter.iter().any(|wanted| {
        let wanted = normalise_path(wanted);
        let wanted = wanted.trim_end_matches('/');
        name == wanted || name.starts_with(&format!("{wanted}/"))
    })
}

/// Convert `\` separators to `/` for the contract (`Entry.path`).
fn normalise_path(name: &str) -> String {
    name.replace('\\', "/")
}

/// Append ` (n)` before the extension until the target does not exist.
fn unique_path(path: &Path) -> PathBuf {
    let parent = path.parent().unwrap_or_else(|| Path::new(""));
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let extension = path
        .extension()
        .map(|ext| ext.to_string_lossy().into_owned());
    for index in 1..10_000u32 {
        let candidate_name = match &extension {
            Some(extension) => format!("{stem} ({index}).{extension}"),
            None => format!("{stem} ({index})"),
        };
        let candidate = parent.join(candidate_name);
        if !candidate.exists() {
            return candidate;
        }
    }
    path.to_path_buf()
}

/// Convert an optional DOS timestamp to Unix seconds (treated as UTC).
fn dos_to_unix(datetime: Option<zip::DateTime>) -> Option<i64> {
    let (datepart, timepart): (u16, u16) = datetime?.into();
    if datepart == 0 && timepart == 0 {
        return None;
    }
    let year = 1980 + i64::from((datepart >> 9) & 0x7f);
    let month = i64::from((datepart >> 5) & 0x0f);
    let day = i64::from(datepart & 0x1f);
    let hour = i64::from(timepart >> 11);
    let minute = i64::from((timepart >> 5) & 0x3f);
    let second = i64::from(timepart & 0x1f) * 2;
    if month == 0 || day == 0 {
        return None;
    }
    let days = days_from_civil(year, month, day);
    Some(days * 86_400 + hour * 3_600 + minute * 60 + second)
}

/// Days since 1970-01-01 for a proleptic Gregorian date (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month_prime = (month + 9) % 12;
    let day_of_year = (153 * month_prime + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// Map `zip` errors onto the unified [`ArchiveError`] model.
fn map_zip_error(err: ZipError) -> ArchiveError {
    match err {
        ZipError::InvalidArchive(message) => ArchiveError::Corrupt(message.into_owned()),
        ZipError::UnsupportedArchive(message) if message == ZipError::PASSWORD_REQUIRED => {
            ArchiveError::PasswordRequired
        }
        ZipError::UnsupportedArchive(message) => {
            ArchiveError::UnsupportedMethod(message.to_owned())
        }
        ZipError::FileNotFound => {
            ArchiveError::Corrupt(String::from("entry missing from central directory"))
        }
        ZipError::InvalidPassword => ArchiveError::WrongPassword,
        ZipError::CompressionMethodNotSupported(method) => {
            ArchiveError::UnsupportedMethod(format!("compression method {method}"))
        }
        ZipError::DecompressedSizeLimitExceeded { size, limit } => {
            ArchiveError::LimitExceeded(format!("declared size {size} exceeds limit {limit}"))
        }
        ZipError::DecompressedSizeUnknown => ArchiveError::LimitExceeded(String::from(
            "decompressed size unknown, cannot enforce a limit",
        )),
        ZipError::Io(err) => map_io(err),
        _ => ArchiveError::Internal(String::from("unexpected zip error")),
    }
}

/// Errors while reading entry data: for encrypted entries a supplied password
/// that fails the CRC / decoder means "wrong password", not "corrupt archive"
/// (§5.4: the 1-byte ZipCrypto header is not authoritative).
fn map_entry_read_error(
    err: std::io::Error,
    encrypted: bool,
    password_supplied: bool,
) -> ArchiveError {
    if encrypted && password_supplied {
        use std::io::ErrorKind;
        if matches!(
            err.kind(),
            ErrorKind::InvalidData | ErrorKind::InvalidInput | ErrorKind::UnexpectedEof
        ) {
            return ArchiveError::WrongPassword;
        }
    }
    map_io(err)
}

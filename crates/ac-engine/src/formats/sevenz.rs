//! 7Z read backend (M3: list + extract).
//!
//! Verified against `sevenz-rust2 = 0.28.0` (see `examples/sevenz_probe.rs` and
//! `docs/HANDOFF.md`):
//! * `ArchiveReader::new(R: Read + Seek, Password)` — there is no `SevenZReader`;
//!   `archive()` exposes `files: Vec<ArchiveEntry>`, `is_solid` and
//!   `is_file_encrypted(index)`.
//! * `for_each_entries_with_decision(|&ArchiveEntry, &mut dyn Read| -> Result<EntryDecision, Error>)`:
//!   `Continue` drains + CRC-checks whatever the callback left unread, `SkipBlock`
//!   drops the remaining entries of the current **solid** block (so it is never
//!   returned here) and `Stop` ends iteration without draining.
//! * `Error::{BadSignature, NextHeaderCrcMismatch, ChecksumVerificationFailed,
//!   Io(err, _), PasswordRequired, MaybeBadPassword, UnsupportedCompressionMethod, ..}`.
//! * `NtTime` holds Windows FILETIME ticks (100 ns since 1601); converting via
//!   `SystemTime` can panic, so the raw `u64` is converted here instead.

use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use sevenz_rust2::Error as SzError;
use sevenz_rust2::{ArchiveEntry, ArchiveReader as SevenzArchive, EntryDecision, Password};

use crate::error::{map_io, ArchiveError};
use crate::progress::ThrottledProgress;
use crate::safe_path::{has_reparse_ancestor, safe_join, to_verbatim};
use crate::{
    ArchiveReader, Entry, ExtractReport, ExtractRequest, OpenOptions, Overwrite, Progress, TaskCtx,
};

/// Streaming copy buffer (§5.4: 256 KiB, never load an entry into memory).
const BUF_SIZE: usize = 256 * 1024;
/// FILETIME ticks per second.
const FILETIME_PER_SEC: u64 = 10_000_000;
/// Seconds between the FILETIME epoch (1601-01-01) and the Unix epoch.
const FILETIME_UNIX_EPOCH_SECS: u64 = 11_644_473_600;

/// 7Z reader over a buffered file handle.
pub struct SevenzReader {
    archive: SevenzArchive<BufReader<File>>,
    path: PathBuf,
}

impl SevenzReader {
    /// Open a 7Z archive for reading.
    ///
    /// `opts.password` is needed when the archive header is encrypted
    /// (`encrypt_names`); content-only encryption opens and lists fine without it.
    pub fn open(path: &Path, opts: &OpenOptions) -> Result<Self, ArchiveError> {
        let file = File::open(path).map_err(map_io)?;
        let password = Password::from(opts.password.as_deref().unwrap_or_default());
        let source = BufReader::with_capacity(BUF_SIZE, file);
        let archive = SevenzArchive::new(source, password).map_err(map_open_error)?;
        Ok(Self {
            archive,
            path: path.to_path_buf(),
        })
    }

    /// Archive path (kept for diagnostics).
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl ArchiveReader for SevenzReader {
    fn list(&mut self) -> Result<Vec<Entry>, ArchiveError> {
        let archive = self.archive.archive();
        let solid = archive.is_solid;
        let mut entries = Vec::with_capacity(archive.files.len().min(4096));
        for (index, file) in archive.files.iter().enumerate() {
            entries.push(Entry {
                path: normalise_path(file.name()),
                is_dir: file.is_directory,
                size: file.size,
                // A solid block stores one packed size for many entries, so a
                // per-entry requirement would be a guess.
                packed_size: if solid {
                    None
                } else {
                    Some(file.compressed_size)
                },
                mtime: entry_mtime(file),
                encrypted: archive.is_file_encrypted(index),
            });
        }
        Ok(entries)
    }

    fn extract(
        &mut self,
        req: &ExtractRequest,
        ctx: &TaskCtx<'_>,
    ) -> Result<ExtractReport, ArchiveError> {
        std::fs::create_dir_all(&req.dest_dir).map_err(map_io)?;

        let (entry_count, bytes_total, encrypted, solid) = {
            let archive = self.archive.archive();
            let total = archive
                .files
                .iter()
                .filter(|file| file.has_stream)
                .map(|file| file.size)
                .fold(0u64, u64::saturating_add);
            (
                archive.files.len(),
                total,
                (0..archive.files.len()).any(|index| archive.is_file_encrypted(index)),
                archive.is_solid,
            )
        };
        req.limits.check_entry_count(entry_count as u64)?;
        req.limits.ensure_disk_space(&req.dest_dir, bytes_total)?;

        let password_supplied = req
            .password
            .as_deref()
            .is_some_and(|value| !value.is_empty());
        let mut report = ExtractReport::default();
        let mut done: u64 = 0;
        let mut progress = ThrottledProgress::new(|sample: Progress| (ctx.on_progress)(sample));
        let mut failure: Option<ArchiveError> = None;
        let mut partial: Option<PathBuf> = None;

        let iteration = self.archive.for_each_entries_with_decision(|entry, data| {
            if ctx.cancel.load(Ordering::Relaxed) {
                failure = Some(ArchiveError::Cancelled);
                return Ok(EntryDecision::Stop);
            }
            let outcome = write_entry(
                entry,
                data,
                req,
                ctx,
                EntryContext {
                    solid,
                    encrypted,
                    password_supplied,
                    bytes_total,
                },
                &mut report,
                &mut done,
                &mut progress,
                &mut partial,
            );
            match outcome {
                Ok(()) => Ok(EntryDecision::Continue),
                Err(err) => {
                    failure = Some(err);
                    Ok(EntryDecision::Stop)
                }
            }
        });

        if let Some(err) = failure {
            // A partial file is never left behind (the ZIP reader does the same).
            if let Some(path) = partial {
                let _ = std::fs::remove_file(to_verbatim(&path));
            }
            return Err(err);
        }
        iteration.map_err(|err| map_read_error(err, encrypted, password_supplied))?;

        progress.finish(Progress {
            bytes_done: done,
            bytes_total,
            current: None,
        });
        Ok(report)
    }
}

/// Per-archive facts `write_entry` needs but must not re-derive per entry.
struct EntryContext {
    solid: bool,
    encrypted: bool,
    password_supplied: bool,
    bytes_total: u64,
}

/// Extract one entry into `req.dest_dir`, honouring filters / overwrite / limits.
#[allow(clippy::too_many_arguments)]
fn write_entry<F: FnMut(Progress)>(
    entry: &ArchiveEntry,
    data: &mut dyn Read,
    req: &ExtractRequest,
    ctx: &TaskCtx<'_>,
    context: EntryContext,
    report: &mut ExtractReport,
    done: &mut u64,
    progress: &mut ThrottledProgress<F>,
    partial: &mut Option<PathBuf>,
) -> Result<(), ArchiveError> {
    let name = normalise_path(entry.name());
    if !selected(req.entries.as_deref(), &name) {
        // Returning `Continue` lets the crate drain and validate the bytes we do
        // not read; `SkipBlock` would silently drop the rest of a solid block.
        return Ok(());
    }

    let joined = match safe_join(&req.dest_dir, &name) {
        Ok(joined) => joined,
        Err(reason) => {
            report.skipped += 1;
            report
                .warnings
                .push(format!("skipped entry {name:?}: {reason}"));
            return Ok(());
        }
    };

    if has_reparse_ancestor(&req.dest_dir, &joined) {
        report.skipped += 1;
        report.warnings.push(format!(
            "skipped entry {name:?}: parent is a reparse point (symlink/junction)"
        ));
        return Ok(());
    }

    if entry.is_directory {
        std::fs::create_dir_all(to_verbatim(&joined)).map_err(map_io)?;
        return Ok(());
    }

    let mut target = joined.clone();
    if target.exists() {
        match req.overwrite {
            Overwrite::Skip => {
                report.skipped += 1;
                return Ok(());
            }
            Overwrite::Overwrite => {}
            Overwrite::Rename => target = unique_path(&joined),
        }
    }

    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(to_verbatim(parent)).map_err(map_io)?;
    }

    // Solid blocks report one packed size for many entries; a per-entry ratio
    // guard would fire on honest archives there, so it is only applied when the
    // packed size really belongs to this entry.
    if !context.solid {
        req.limits.check_ratio(entry.compressed_size, entry.size)?;
    }

    let verbatim = to_verbatim(&target);
    let mut output = File::create(&verbatim).map_err(map_io)?;
    *partial = Some(target);

    let mut buffer = vec![0u8; BUF_SIZE];
    let mut written: u64 = 0;
    loop {
        if ctx.cancel.load(Ordering::Relaxed) {
            return Err(ArchiveError::Cancelled);
        }
        let read = match data.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(err) => {
                return Err(map_read_io(
                    &err,
                    context.encrypted,
                    context.password_supplied,
                ))
            }
        };
        output.write_all(&buffer[..read]).map_err(map_io)?;
        written += read as u64;
        req.limits.check_entry_write(entry.size, written)?;
        *done += read as u64;
        progress.emit(Progress {
            bytes_done: *done,
            bytes_total: context.bytes_total,
            current: Some(name.clone()),
        });
    }
    output.flush().map_err(map_io)?;
    drop(output);

    *partial = None;
    report.extracted += 1;
    report.bytes_written += written;
    Ok(())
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

/// 7Z stores names with `/`, but archives made on Windows may use `\`.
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

/// Last-modified time as Unix seconds (pre-1970 timestamps report `None`).
fn entry_mtime(entry: &ArchiveEntry) -> Option<i64> {
    if !entry.has_last_modified_date {
        return None;
    }
    nt_to_unix(u64::from(entry.last_modified_date()))
}

/// FILETIME (100 ns ticks since 1601-01-01) to Unix seconds.
fn nt_to_unix(file_time: u64) -> Option<i64> {
    let seconds = file_time / FILETIME_PER_SEC;
    if seconds < FILETIME_UNIX_EPOCH_SECS {
        return None;
    }
    i64::try_from(seconds - FILETIME_UNIX_EPOCH_SECS).ok()
}

/// Map `sevenz-rust2` errors onto the unified [`ArchiveError`] model.
fn map_open_error(err: SzError) -> ArchiveError {
    map_error_ref(&err)
}

/// Reference form of [`map_open_error`] (the crate hides decoder failures inside
/// `io::Error`, so the same mapping has to run on borrowed errors).
fn map_error_ref(err: &SzError) -> ArchiveError {
    match err {
        SzError::PasswordRequired => ArchiveError::PasswordRequired,
        SzError::MaybeBadPassword(_) => ArchiveError::WrongPassword,
        SzError::BadSignature(signature) => {
            ArchiveError::Corrupt(format!("bad 7z signature {signature:02X?}"))
        }
        SzError::UnsupportedVersion { major, minor } => {
            ArchiveError::UnsupportedFormat(format!("7z version {major}.{minor}"))
        }
        SzError::ChecksumVerificationFailed => {
            ArchiveError::Corrupt(String::from("7z checksum mismatch"))
        }
        SzError::NextHeaderCrcMismatch => {
            ArchiveError::Corrupt(String::from("7z next-header CRC mismatch"))
        }
        SzError::BadTerminatedStreamsInfo(_)
        | SzError::BadTerminatedUnpackInfo
        | SzError::BadTerminatedPackInfo(_)
        | SzError::BadTerminatedSubStreamsInfo
        | SzError::BadTerminatedHeader(_) => {
            ArchiveError::Corrupt(String::from("malformed 7z header"))
        }
        SzError::ExternalUnsupported => {
            ArchiveError::UnsupportedMethod(String::from("external 7z header stream"))
        }
        SzError::UnsupportedCompressionMethod(method) => {
            ArchiveError::UnsupportedMethod(method.clone())
        }
        SzError::Unsupported(feature) => ArchiveError::UnsupportedMethod(feature.to_string()),
        SzError::MaxMemLimited { max_kb, actaul_kb } => ArchiveError::LimitExceeded(format!(
            "7z decoder needs {actaul_kb} KiB, limit {max_kb} KiB"
        )),
        SzError::EntryLimitExceeded { max, actual } => {
            ArchiveError::LimitExceeded(format!("{actual} entries exceeds limit {max}"))
        }
        SzError::TotalSizeLimitExceeded { max, actual } => {
            ArchiveError::LimitExceeded(format!("declared size {actual} exceeds limit {max}"))
        }
        SzError::FileNotFound => {
            ArchiveError::Corrupt(String::from("entry missing from the 7z archive"))
        }
        SzError::Io(err, _) | SzError::FileOpen(err, _) => map_source_io(err),
        SzError::Other(message) => ArchiveError::Corrupt(message.to_string()),
    }
}

/// IO errors raised while parsing or decoding the container. The crate wraps its
/// own `Error` inside `io::Error::other`, so unwrap that first; a short read is
/// corruption, not a plain IO failure.
fn map_source_io(err: &std::io::Error) -> ArchiveError {
    if let Some(inner) = err
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<SzError>())
    {
        return map_error_ref(inner);
    }
    if err.kind() == std::io::ErrorKind::UnexpectedEof {
        return ArchiveError::Corrupt(String::from("truncated 7z stream"));
    }
    // Preserve the raw OS code so map_io can still recognise DiskFull
    // (ERROR_DISK_FULL 112 / ENOSPC 39) and PermissionDenied.
    match err.raw_os_error() {
        Some(code) => map_io(std::io::Error::from_raw_os_error(code)),
        None => map_io(std::io::Error::new(err.kind(), err.to_string())),
    }
}

/// Read-side mapping: with a password supplied on an encrypted archive, a
/// decoder / CRC failure means "wrong password", not "corrupt archive" (§5.4).
fn map_read_error(err: SzError, encrypted: bool, password_supplied: bool) -> ArchiveError {
    demote_to_wrong_password(map_open_error(err), encrypted, password_supplied)
}

/// [`map_read_error`] for failures that surface through `Read::read` itself.
fn map_read_io(err: &std::io::Error, encrypted: bool, password_supplied: bool) -> ArchiveError {
    demote_to_wrong_password(map_source_io(err), encrypted, password_supplied)
}

fn demote_to_wrong_password(
    mapped: ArchiveError,
    encrypted: bool,
    password_supplied: bool,
) -> ArchiveError {
    if encrypted && password_supplied {
        match mapped {
            ArchiveError::Corrupt(_) | ArchiveError::Io(_) => ArchiveError::WrongPassword,
            other => other,
        }
    } else {
        mapped
    }
}

//! RAR read backend (M4: list + extract for RAR4 / RAR5, never create).
//!
//! The engine-facing [`RarReader`] is a thin adapter over [`RarBackend`]; the one
//! concrete backend, [`UnrarBackend`], wraps the `unrar` crate (RARLAB's UnRAR C++
//! code through `unrar_sys`) and is gated behind the default-on `rar-unrar`
//! feature.
//!
//! API verified against `unrar = 0.5.8` (probe kept in `examples/rar_probe.rs`,
//! findings written to `docs/HANDOFF.md`):
//! * `Archive::new(path)` / `Archive::with_password(path, &pw)`.
//! * `open_for_listing()` iterates `Result<FileHeader, UnrarError>`.
//! * `open_for_processing()` -> `read_header()` -> `OpenArchive<Process, CursorBeforeFile>`;
//!   `extract_to(path)` makes unrar write **straight to that path** via
//!   `RARProcessFileW(handle, RAR_EXTRACT, NULL, dest)`. `read()` / `read_bytes()`
//!   would pull the whole entry into memory and are never used here.
//! * `FileHeader { filename: PathBuf, unpacked_size, file_crc, file_time, method,
//!   file_attr }` + `is_directory()` / `is_encrypted()`; there is no packed size.
//! * `UnrarError { code: Code, when: When }`, `Code::{MissingPassword, BadPassword,
//!   BadData, BadArchive, EOpen, ECreate, EWrite, ..}`, `When::{Open, Read, Process}`.
//!
//! Anti-OOM flow (sect. 5.4): `safe_join` validates the name, the engine creates
//! the parent directory, unrar writes to a temp file **in the same directory** as
//! the final target, and the engine renames it into place afterwards.

use std::path::Path;

use crate::{
    ArchiveError, ArchiveReader, Entry, ExtractReport, ExtractRequest, OpenOptions, TaskCtx,
};

/// Swappable RAR implementation behind the engine adapter.
///
/// The trait lives here so a future pure-Rust RAR reader (M8) can replace
/// [`UnrarBackend`] without touching [`RarReader`] or the rest of the engine.
pub trait RarBackend: Send {
    fn list(&mut self) -> Result<Vec<Entry>, ArchiveError>;
    fn extract(
        &mut self,
        req: &ExtractRequest,
        ctx: &TaskCtx<'_>,
    ) -> Result<ExtractReport, ArchiveError>;
}

/// `ArchiveReader` adapter over a [`RarBackend`].
pub struct RarReader {
    backend: Box<dyn RarBackend>,
}

impl RarReader {
    /// Open a RAR archive for reading.
    ///
    /// `opts.password` is needed for archives with encrypted headers; content
    /// encryption alone sleeps until extraction.
    pub fn open(path: &Path, opts: &OpenOptions) -> Result<Self, ArchiveError> {
        #[cfg(feature = "rar-unrar")]
        {
            Ok(Self {
                backend: Box::new(unrar_backend::UnrarBackend::open(path, opts)?),
            })
        }
        #[cfg(not(feature = "rar-unrar"))]
        {
            let _ = (path, opts);
            Err(ArchiveError::UnsupportedFormat(String::from(
                "rar reader requires the `rar-unrar` feature",
            )))
        }
    }
}

impl ArchiveReader for RarReader {
    fn list(&mut self) -> Result<Vec<Entry>, ArchiveError> {
        self.backend.list()
    }

    fn extract(
        &mut self,
        req: &ExtractRequest,
        ctx: &TaskCtx<'_>,
    ) -> Result<ExtractReport, ArchiveError> {
        self.backend.extract(req, ctx)
    }
}

#[cfg(feature = "rar-unrar")]
mod unrar_backend {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::Ordering;

    use super::RarBackend;
    use crate::error::map_io;
    use crate::progress::ThrottledProgress;
    use crate::safe_path::{has_reparse_ancestor, safe_join, to_verbatim};
    use crate::{
        ArchiveError, Entry, ExtractReport, ExtractRequest, OpenOptions, Overwrite, Progress,
        TaskCtx,
    };
    use unrar::error::{Code, UnrarError, When};
    use unrar::{Archive, CursorBeforeFile, CursorBeforeHeader, FileHeader, OpenArchive, Process};

    /// `unrar` crate backend.
    pub struct UnrarBackend {
        path: PathBuf,
        /// Header password supplied at `open()` time (`OpenOptions.password`).
        password: Option<String>,
    }

    impl UnrarBackend {
        /// Validate the container and remember the archive path / password.
        pub fn open(path: &Path, opts: &OpenOptions) -> Result<Self, ArchiveError> {
            let password = checked_password(opts.password.as_deref())?.map(str::to_owned);
            // `open_for_listing` reads the archive header, so a file that only
            // starts with the RAR magic still fails here as `Corrupt`.
            let archive = archive_for(path, password.as_deref())
                .open_for_listing()
                .map_err(|err| map_unrar_error(err, false))?;
            drop(archive);
            Ok(Self {
                path: path.to_path_buf(),
                password,
            })
        }

        fn effective_password<'a>(
            &'a self,
            req: &'a ExtractRequest,
        ) -> Result<Option<&'a str>, ArchiveError> {
            match req.password.as_deref() {
                Some(pw) => Ok(checked_password(Some(pw))?),
                None => Ok(self.password.as_deref()),
            }
        }
    }

    impl RarBackend for UnrarBackend {
        fn list(&mut self) -> Result<Vec<Entry>, ArchiveError> {
            let mut archive = archive_for(&self.path, self.password.as_deref())
                .open_for_listing()
                .map_err(|err| map_unrar_error(err, false))?;
            let mut entries = Vec::new();
            for item in archive.by_ref() {
                let header = item.map_err(|err| map_unrar_error(err, false))?;
                entries.push(entry_from_header(&header));
            }
            Ok(entries)
        }

        fn extract(
            &mut self,
            req: &ExtractRequest,
            ctx: &TaskCtx<'_>,
        ) -> Result<ExtractReport, ArchiveError> {
            if ctx.cancel.load(Ordering::Relaxed) {
                return Err(ArchiveError::Cancelled);
            }
            fs::create_dir_all(&req.dest_dir).map_err(map_io)?;

            let password = self.effective_password(req)?;
            let password_supplied = password.is_some();

            // Pass 1 (listing only): apply the entry-count and disk-space guards
            // before a single byte is written.
            let (entry_count, bytes_total) = scan_listing(&self.path, password)?;
            req.limits.check_entry_count(entry_count)?;
            req.limits.ensure_disk_space(&req.dest_dir, bytes_total)?;

            // Pass 2: stream each entry into a same-directory temp file.
            let mut archive = archive_for(&self.path, password)
                .open_for_processing()
                .map_err(|err| map_unrar_error(err, false))?;
            let mut report = ExtractReport::default();
            let mut done: u64 = 0;
            let mut temp_seq: u64 = 0;
            let mut progress = ThrottledProgress::new(|sample: Progress| (ctx.on_progress)(sample));

            loop {
                if ctx.cancel.load(Ordering::Relaxed) {
                    return Err(ArchiveError::Cancelled);
                }
                let header = match archive.read_header() {
                    Ok(Some(header)) => header,
                    Ok(None) => break,
                    Err(err) => return Err(map_unrar_error(err, false)),
                };

                let name = normalised_name(header.entry());
                let is_dir = header.entry().is_directory();
                let encrypted = header.entry().is_encrypted();
                let declared = header.entry().unpacked_size;

                if !selected(req.entries.as_deref(), &name) {
                    archive = skip_entry(header)?;
                    continue;
                }

                let joined = match safe_join(&req.dest_dir, &name) {
                    Ok(joined) => joined,
                    Err(reason) => {
                        report.skipped += 1;
                        report
                            .warnings
                            .push(format!("skipped entry {name:?}: {reason}"));
                        archive = skip_entry(header)?;
                        continue;
                    }
                };

                if has_reparse_ancestor(&req.dest_dir, &joined) {
                    report.skipped += 1;
                    report.warnings.push(format!(
                        "skipped entry {name:?}: parent is a reparse point (symlink/junction)"
                    ));
                    archive = skip_entry(header)?;
                    continue;
                }

                if is_dir {
                    fs::create_dir_all(to_verbatim(&joined)).map_err(map_io)?;
                    archive = skip_entry(header)?;
                    continue;
                }

                let mut target = joined.clone();
                if target.exists() {
                    match req.overwrite {
                        Overwrite::Skip => {
                            report.skipped += 1;
                            archive = skip_entry(header)?;
                            continue;
                        }
                        Overwrite::Overwrite => {}
                        Overwrite::Rename => target = unique_path(&joined),
                    }
                }

                if let Some(parent) = target.parent() {
                    fs::create_dir_all(to_verbatim(parent)).map_err(map_io)?;
                }

                let temp = temp_path_for(&target, temp_seq);
                temp_seq += 1;
                let temp_verbatim = to_verbatim(&temp);

                let next = match header.extract_to(&temp_verbatim) {
                    Ok(next) => next,
                    Err(err) => {
                        let _ = fs::remove_file(&temp_verbatim);
                        return Err(map_unrar_error(err, encrypted && password_supplied));
                    }
                };

                let actual = match fs::metadata(&temp_verbatim) {
                    Ok(meta) => meta.len(),
                    Err(err) => {
                        let _ = fs::remove_file(&temp_verbatim);
                        return Err(map_io(err));
                    }
                };
                if let Err(err) = req.limits.check_entry_write(declared, actual) {
                    let _ = fs::remove_file(&temp_verbatim);
                    return Err(err);
                }
                if let Err(err) = fs::rename(&temp_verbatim, to_verbatim(&target)) {
                    let _ = fs::remove_file(&temp_verbatim);
                    return Err(map_io(err));
                }

                archive = next;
                report.extracted += 1;
                report.bytes_written += actual;
                done += actual;
                progress.emit(Progress {
                    bytes_done: done,
                    bytes_total,
                    current: Some(name),
                });
            }

            progress.finish(Progress {
                bytes_done: done,
                bytes_total,
                current: None,
            });
            Ok(report)
        }
    }

    /// Build the `Archive` handle with or without a password.
    fn archive_for<'a>(path: &'a Path, password: Option<&'a str>) -> Archive<'a> {
        match password {
            Some(password) => Archive::with_password(path, password),
            None => Archive::new(path),
        }
    }

    /// Reject a NUL byte before `unrar`'s `CString::new(..).unwrap()` can panic.
    fn checked_password(password: Option<&str>) -> Result<Option<&str>, ArchiveError> {
        match password {
            Some(pw) if pw.contains('\0') => Err(ArchiveError::WrongPassword),
            Some("") => Ok(None),
            other => Ok(other),
        }
    }

    /// Entry count and the sum of declared unpacked sizes (the progress total).
    fn scan_listing(path: &Path, password: Option<&str>) -> Result<(u64, u64), ArchiveError> {
        let mut archive = archive_for(path, password)
            .open_for_listing()
            .map_err(|err| map_unrar_error(err, false))?;
        let mut count: u64 = 0;
        let mut total: u64 = 0;
        for item in archive.by_ref() {
            let header = item.map_err(|err| map_unrar_error(err, false))?;
            count += 1;
            if !header.is_directory() {
                total = total.saturating_add(header.unpacked_size);
            }
        }
        Ok((count, total))
    }

    /// Advance past the current entry without writing it.
    fn skip_entry(
        header: OpenArchive<Process, CursorBeforeFile>,
    ) -> Result<OpenArchive<Process, CursorBeforeHeader>, ArchiveError> {
        header.skip().map_err(|err| map_unrar_error(err, false))
    }

    fn entry_from_header(header: &FileHeader) -> Entry {
        Entry {
            path: normalised_name(header),
            is_dir: header.is_directory(),
            size: header.unpacked_size,
            // `FileHeader` carries no packed size; reporting `None` is honest
            // (same shape as 7Z solid blocks) and documented in HANDOFF.
            packed_size: None,
            mtime: dos_to_unix(header.file_time),
            encrypted: header.is_encrypted(),
        }
    }

    /// RAR stores `\` separators; the contract uses `/`, and directory entries
    /// may carry a trailing separator.
    fn normalised_name(header: &FileHeader) -> String {
        let raw = header.filename.to_string_lossy();
        raw.replace('\\', "/").trim_end_matches('/').to_owned()
    }

    /// `true` when the entry is selected by an optional path filter.
    fn selected(filter: Option<&[String]>, name: &str) -> bool {
        let Some(filter) = filter else {
            return true;
        };
        filter.iter().any(|wanted| {
            let wanted = wanted.replace('\\', "/");
            let wanted = wanted.trim_end_matches('/');
            name == wanted || name.starts_with(&format!("{wanted}/"))
        })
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

    /// Temp file in the target's own directory (same volume, so `rename` is atomic).
    fn temp_path_for(target: &Path, seq: u64) -> PathBuf {
        let parent = target.parent().unwrap_or_else(|| Path::new(""));
        let pid = std::process::id();
        for attempt in 0..1_000u32 {
            let candidate = parent.join(format!(".archivekit-{pid}-{seq}-{attempt}.tmp"));
            if !candidate.exists() {
                return candidate;
            }
        }
        parent.join(format!(".archivekit-{pid}-{seq}.tmp"))
    }

    /// Map an `unrar` error onto the unified [`ArchiveError`] model.
    ///
    /// `demote_bad_data` is `true` when a CRC/data failure happened inside an
    /// encrypted entry with a password supplied: unrar normally reports
    /// `BadPassword`, but older paths surface it as `BadData@Process`, which is
    /// "wrong password", not "corrupt archive" (sect. 5.4).
    fn map_unrar_error(err: UnrarError, demote_bad_data: bool) -> ArchiveError {
        match err.code {
            Code::MissingPassword => ArchiveError::PasswordRequired,
            Code::BadPassword => ArchiveError::WrongPassword,
            Code::BadData => {
                if demote_bad_data && err.when == When::Process {
                    ArchiveError::WrongPassword
                } else {
                    ArchiveError::Corrupt(err.to_string())
                }
            }
            Code::BadArchive => ArchiveError::Corrupt(String::from("not a RAR archive")),
            Code::UnknownFormat => ArchiveError::UnsupportedMethod(err.to_string()),
            Code::EOpen if err.when == When::Process => {
                ArchiveError::Corrupt(String::from("missing RAR volume"))
            }
            Code::NoMemory => ArchiveError::Io(format!("unrar: {err}")),
            Code::EOpen | Code::ECreate | Code::EClose | Code::ERead | Code::EWrite => {
                ArchiveError::Io(format!("unrar: {err}"))
            }
            Code::EReference => {
                ArchiveError::UnsupportedMethod(String::from("RAR reference records"))
            }
            Code::SmallBuf => ArchiveError::Internal(format!("unrar: {err}")),
            Code::Success | Code::EndArchive | Code::Unknown => {
                ArchiveError::Internal(format!("unexpected unrar result: {err}"))
            }
        }
    }

    /// DOS date/time packed in the high/low 16 bits of `FileHeader::file_time`
    /// to Unix seconds (UTC interpretation, same as the ZIP reader).
    fn dos_to_unix(file_time: u32) -> Option<i64> {
        let datepart = (file_time >> 16) as u16;
        let timepart = (file_time & 0xffff) as u16;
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
}

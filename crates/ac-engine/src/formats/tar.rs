//! TAR / TAR.GZ backend (M2c): `list` + `extract` + `create`.
//!
//! Verified against `tar = 0.4.46` (see `examples/tar_probe.rs` and
//! `docs/HANDOFF.md`):
//! * `Archive::new(R)`, `entries()` → `Entry` with `path_bytes()` (raw bytes,
//!   GNU long-name `L` and pax `path=` records already applied by the crate),
//!   `header().entry_type()`, `entry.size()`, `header().mtime()`.
//! * `EntryType::{Regular, Directory, Symlink, Link, Char, Block, Fifo,
//!   Continuous, GNUSparse}`.
//! * `Archive::entries()` returns `Ok(None)` at a clean EOF but also when the
//!   archive is cut short at a block boundary, and a truncated entry simply
//!   reads fewer bytes than `size()`. This backend therefore compares the
//!   copied byte count against the declared size and reports `Corrupt`.
//! * A bad header checksum surfaces as `ErrorKind::Other("archive header
//!   checksum mismatch")`.
//! * Writing: `Header::new_gnu()`, `set_path`, `set_size`, `set_mode`,
//!   `set_mtime`, `set_entry_type`, `set_cksum`, `as_gnu_mut().name` (for the
//!   truncated name that accompanies a GNU long-name `L` entry).
//!
//! Progress (§5.4) is driven by a [`CountingReader`] over the *compressed*
//! bytes: `bytes_done` / `bytes_total` = bytes consumed / archive size on disk.

use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use flate2::read::MultiGzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use tar::{Archive, EntryType, Header};

use crate::encoding::FilenameDecoder;
use crate::error::{map_io, ArchiveError};
use crate::limits::Limits;
use crate::plan::{invalid, plan_entries, temp_path, PlannedEntry};
use crate::progress::{CountingReader, ThrottledProgress};
use crate::safe_path::{has_reparse_ancestor, safe_join, to_verbatim};
use crate::{
    ArchiveReader, CreateReport, CreateRequest, Entry, ExtractReport, ExtractRequest, FormatKind,
    Level, OpenOptions, Overwrite, Progress, TaskCtx,
};

/// Streaming buffer (§5.4: 256 KiB, never load a whole entry into memory).
const BUF_SIZE: usize = 256 * 1024;
/// GNU tar stores the path in a 100-byte field (long names use an `L` entry).
const GNU_NAME_LEN: usize = 100;
/// Name of the GNU long-name pseudo entry.
const GNU_LONG_NAME: &str = "././@LongLink";

/// Decoder chain: the tar archive plus the shared compressed-byte counter and
/// the archive size on disk.
type TarStream = (Archive<Box<dyn Read>>, Arc<AtomicU64>, u64);

/// TAR reader (`kind` is either [`FormatKind::Tar`] or [`FormatKind::TarGz`]).
pub struct TarReader {
    path: PathBuf,
    kind: FormatKind,
    decoder: FilenameDecoder,
}

impl TarReader {
    /// Open a TAR or TAR.GZ archive for reading.
    pub fn open(path: &Path, opts: &OpenOptions, kind: FormatKind) -> Result<Self, ArchiveError> {
        let decoder = FilenameDecoder::from_override(opts.filename_encoding.as_deref())?;
        Ok(Self {
            path: path.to_path_buf(),
            kind,
            decoder,
        })
    }

    /// Build a fresh decoder chain: file → (gzip) → tar blocks.
    fn stream(&self) -> Result<TarStream, ArchiveError> {
        let file = File::open(&self.path).map_err(map_io)?;
        let size = file.metadata().map_err(map_io)?.len();
        let counting = CountingReader::new(BufReader::with_capacity(BUF_SIZE, file));
        let counter = counting.counter();
        let reader: Box<dyn Read> = match self.kind {
            FormatKind::Tar => Box::new(counting),
            _ => Box::new(MultiGzDecoder::new(counting)),
        };
        Ok((Archive::new(reader), counter, size))
    }
}

impl ArchiveReader for TarReader {
    fn list(&mut self) -> Result<Vec<Entry>, ArchiveError> {
        let limits = Limits::default();
        let (mut archive, _counter, _size) = self.stream()?;
        let mut out = Vec::new();
        for entry in archive.entries().map_err(map_tar_error)? {
            let entry = entry.map_err(map_tar_error)?;
            limits.check_entry_count(out.len() as u64 + 1)?;
            let name = normalise_path(&self.decoder.decode_name(&entry.path_bytes(), false));
            let header = entry.header();
            let is_dir = header.entry_type().is_dir();
            let size = if is_dir { 0 } else { entry.size() };
            let mtime = match header.mtime() {
                Ok(0) | Err(_) => None,
                Ok(seconds) => i64::try_from(seconds).ok(),
            };
            out.push(Entry {
                path: name,
                is_dir,
                size,
                packed_size: None,
                mtime,
                encrypted: false,
            });
        }
        Ok(out)
    }

    fn extract(
        &mut self,
        req: &ExtractRequest,
        ctx: &TaskCtx<'_>,
    ) -> Result<ExtractReport, ArchiveError> {
        if req
            .password
            .as_deref()
            .is_some_and(|value| !value.is_empty())
        {
            return Err(ArchiveError::UnsupportedMethod(String::from(
                "tar archives cannot be encrypted",
            )));
        }
        std::fs::create_dir_all(&req.dest_dir).map_err(map_io)?;

        let (mut archive, counter, bytes_total) = self.stream()?;
        let mut progress = ThrottledProgress::new(|sample: Progress| (ctx.on_progress)(sample));
        let mut buffer = vec![0u8; BUF_SIZE];
        let mut report = ExtractReport::default();
        let mut seen: u64 = 0;
        let mut done: u64 = 0;

        {
            let walk = archive.entries().map_err(map_tar_error)?;
            for entry in walk {
                let mut entry = entry.map_err(map_tar_error)?;
                seen += 1;
                req.limits.check_entry_count(seen)?;

                let raw = entry.path_bytes();
                let name = normalise_path(&self.decoder.decode_name(&raw, false));
                if !selected(req.entries.as_deref(), &name) {
                    continue;
                }

                let entry_type = entry.header().entry_type();
                if entry_type.is_symlink() || entry_type.is_hard_link() {
                    report.skipped += 1;
                    report.warnings.push(format!("skipped link entry {name:?}"));
                    continue;
                }
                if entry_type.is_character_special()
                    || entry_type.is_block_special()
                    || entry_type.is_fifo()
                {
                    report.skipped += 1;
                    report
                        .warnings
                        .push(format!("skipped special entry {name:?}"));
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

                if entry_type.is_dir() {
                    let verbatim = to_verbatim(&joined);
                    std::fs::create_dir_all(&verbatim).map_err(map_io)?;
                    continue;
                }

                if has_reparse_ancestor(&req.dest_dir, &joined) {
                    report.skipped += 1;
                    report.warnings.push(format!(
                        "skipped entry {name:?}: parent is a reparse point (symlink/junction)"
                    ));
                    continue;
                }

                let declared = entry.size();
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
                    std::fs::create_dir_all(to_verbatim(parent)).map_err(map_io)?;
                }

                let verbatim_target = to_verbatim(&target);
                let mut output = File::create(&verbatim_target).map_err(map_io)?;
                let mut written: u64 = 0;
                let copy_result: Result<(), ArchiveError> = (|| {
                    loop {
                        if ctx.cancel.load(Ordering::Relaxed) {
                            return Err(ArchiveError::Cancelled);
                        }
                        let read = match entry.read(&mut buffer) {
                            Ok(0) => break,
                            Ok(read) => read,
                            Err(err) => return Err(map_tar_error(err)),
                        };
                        output.write_all(&buffer[..read]).map_err(map_io)?;
                        written += read as u64;
                        req.limits.check_entry_write(declared, written)?;
                        done = counter.load(Ordering::Relaxed);
                        progress.emit(Progress {
                            bytes_done: done,
                            bytes_total,
                            current: Some(name.clone()),
                        });
                    }
                    output.flush().map_err(map_io)
                })();

                if let Err(err) = copy_result {
                    drop(output);
                    let _ = std::fs::remove_file(&verbatim_target);
                    return Err(err);
                }
                if written != declared {
                    drop(output);
                    let _ = std::fs::remove_file(&verbatim_target);
                    return Err(ArchiveError::Corrupt(format!(
                    "tar entry {name:?} is truncated: declared {declared} bytes, read {written}"
                )));
                }

                report.extracted += 1;
                report.bytes_written += written;
            }
        }

        // Drain the tail (trailing zero blocks / gzip trailer) so the progress
        // counter reaches the archive size and a truncated gzip trailer still
        // surfaces as `Corrupt`.
        let mut inner = archive.into_inner();
        let mut sink = std::io::sink();
        std::io::copy(&mut inner, &mut sink).map_err(map_tar_error)?;

        progress.finish(Progress {
            bytes_done: counter.load(Ordering::Relaxed),
            bytes_total,
            current: None,
        });
        Ok(report)
    }
}

/// Create a TAR (`compressed == false`) or TAR.GZ (`compressed == true`) archive.
pub fn create_tar(
    req: &CreateRequest,
    ctx: &TaskCtx<'_>,
    compressed: bool,
) -> Result<CreateReport, ArchiveError> {
    if req.encrypt_names {
        return Err(ArchiveError::UnsupportedMethod(String::from(
            "tar archives cannot encrypt file names",
        )));
    }
    if req
        .password
        .as_deref()
        .is_some_and(|value| !value.is_empty())
    {
        return Err(ArchiveError::UnsupportedMethod(String::from(
            "tar / tar.gz archives cannot be encrypted",
        )));
    }

    let (entries, warnings) = plan_entries(&req.inputs)?;
    if entries.is_empty() {
        return Err(invalid("no input files to archive"));
    }
    Limits::default().check_entry_count(entries.len() as u64)?;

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
    if let Err(err) = write_archive(&temp, compressed, req.level, &entries, bytes_in, ctx) {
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

/// Write the whole tar stream into `path`, optionally through gzip.
fn write_archive(
    path: &Path,
    compressed: bool,
    level: Level,
    entries: &[PlannedEntry],
    bytes_in: u64,
    ctx: &TaskCtx<'_>,
) -> Result<(), ArchiveError> {
    let file = File::create(path).map_err(map_io)?;
    let buffered = std::io::BufWriter::with_capacity(BUF_SIZE, file);
    if compressed {
        let mut encoder = GzEncoder::new(buffered, Compression::new(level.gzip_level()));
        write_body(&mut encoder, entries, bytes_in, ctx)?;
        let mut buffered = encoder.finish().map_err(map_io)?;
        buffered.flush().map_err(map_io)?;
    } else {
        let mut buffered = buffered;
        write_body(&mut buffered, entries, bytes_in, ctx)?;
        buffered.flush().map_err(map_io)?;
    }
    Ok(())
}

/// Emit headers + payload for every planned entry, then the end-of-archive
/// marker (two zero blocks).
fn write_body<W: Write>(
    out: &mut W,
    entries: &[PlannedEntry],
    bytes_in: u64,
    ctx: &TaskCtx<'_>,
) -> Result<(), ArchiveError> {
    let mut progress = ThrottledProgress::new(|sample: Progress| (ctx.on_progress)(sample));
    let mut done: u64 = 0;
    let mut buffer = vec![0u8; BUF_SIZE];

    for entry in entries {
        if ctx.cancel.load(Ordering::Relaxed) {
            return Err(ArchiveError::Cancelled);
        }
        if entry.is_dir {
            write_header(out, &entry.archive_name, 0, true, entry.mtime)?;
            continue;
        }

        let mut input = File::open(&entry.disk_path).map_err(map_io)?;
        write_header(out, &entry.archive_name, entry.size, false, entry.mtime)?;
        let mut written: u64 = 0;
        loop {
            if ctx.cancel.load(Ordering::Relaxed) {
                return Err(ArchiveError::Cancelled);
            }
            let read = input.read(&mut buffer).map_err(map_io)?;
            if read == 0 {
                break;
            }
            out.write_all(&buffer[..read]).map_err(map_io)?;
            written += read as u64;
            done += read as u64;
            progress.emit(Progress {
                bytes_done: done,
                bytes_total: bytes_in,
                current: Some(entry.archive_name.clone()),
            });
        }
        if written != entry.size {
            return Err(ArchiveError::Corrupt(format!(
                "input {} changed size while archiving ({} -> {})",
                entry.disk_path.display(),
                entry.size,
                written
            )));
        }
        write_padding(out, written)?;
    }

    // End-of-archive: two zero blocks (POSIX). Readers stop at the first.
    out.write_all(&[0u8; 1024]).map_err(map_io)?;
    progress.finish(Progress {
        bytes_done: done,
        bytes_total: bytes_in,
        current: None,
    });
    Ok(())
}

/// Write one GNU header, adding a `L` (long-name) entry when needed.
fn write_header<W: Write>(
    out: &mut W,
    name: &str,
    size: u64,
    is_dir: bool,
    mtime: Option<i64>,
) -> Result<(), ArchiveError> {
    let bytes = name.as_bytes();
    let mut header = Header::new_gnu();
    header.set_entry_type(if is_dir {
        EntryType::Directory
    } else {
        EntryType::Regular
    });
    header.set_size(size);
    header.set_mode(if is_dir { 0o755 } else { 0o644 });
    header.set_uid(0);
    header.set_gid(0);
    header.set_mtime(u64::try_from(mtime.unwrap_or(0)).unwrap_or(0));

    if bytes.len() <= GNU_NAME_LEN {
        header.set_path(name).map_err(map_tar_error)?;
    } else {
        // GNU long name: an `L` entry carries the full path, the real header a
        // truncated (UTF-8 safe) prefix that readers ignore.
        let mut payload = Vec::with_capacity(bytes.len() + 1);
        payload.extend_from_slice(bytes);
        payload.push(0);
        let mut long = Header::new_gnu();
        long.set_entry_type(EntryType::GNULongName);
        long.set_size(payload.len() as u64);
        long.set_mode(0o644);
        long.set_mtime(u64::try_from(mtime.unwrap_or(0)).unwrap_or(0));
        long.set_path(GNU_LONG_NAME).map_err(map_tar_error)?;
        long.set_cksum();
        out.write_all(long.as_bytes()).map_err(map_io)?;
        out.write_all(&payload).map_err(map_io)?;
        write_padding(out, payload.len() as u64)?;

        let mut end = GNU_NAME_LEN;
        while end > 0 && !name.is_char_boundary(end) {
            end -= 1;
        }
        header.set_path(&name[..end]).map_err(map_tar_error)?;
    }

    header.set_cksum();
    out.write_all(header.as_bytes()).map_err(map_io)
}

/// Pad a payload to the next 512-byte block.
fn write_padding<W: Write>(out: &mut W, len: u64) -> Result<(), ArchiveError> {
    let remaining = 512 - (len % 512);
    if remaining < 512 {
        out.write_all(&[0u8; 512][..remaining as usize])
            .map_err(map_io)?;
    }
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

/// Map tar/gzip stream errors onto [`ArchiveError`].
///
/// `UnexpectedEof` (truncated gzip / deflate stream), `InvalidData` (bad CRC
/// or deflate payload) and `Other` (the crate's "archive header checksum
/// mismatch") all mean the archive is corrupt, not that the OS failed.
fn map_tar_error(err: std::io::Error) -> ArchiveError {
    use std::io::ErrorKind;
    match err.kind() {
        ErrorKind::PermissionDenied | ErrorKind::NotFound => map_io(err),
        ErrorKind::UnexpectedEof
        | ErrorKind::InvalidData
        | ErrorKind::InvalidInput
        | ErrorKind::Other => ArchiveError::Corrupt(err.to_string()),
        _ => map_io(err),
    }
}

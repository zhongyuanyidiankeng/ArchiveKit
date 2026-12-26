//! Bare `.gz` backend (M2c): a single-file gzip stream.
//!
//! Verified against `flate2 = 1.1.11` (see `examples/tar_probe.rs`):
//! * `MultiGzDecoder::new(R)`, `header() -> Option<&GzHeader>` (`filename()`,
//!   `mtime()`), `get_ref()`; concatenated members are handled.
//! * Truncated / corrupt streams surface as `UnexpectedEof` / `InvalidData`,
//!   and the CRC32 + ISIZE trailer is checked by the decoder itself.
//! * Writing with `GzBuilder::new().filename(bytes).mtime(u32).write(w, level)`
//!   stores the original name in the gzip header (FNAME).
//!
//! ISIZE only covers the last member modulo 2^32. Count decoded bytes for
//! listing and let the decoder verify each member during extraction.

use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use flate2::read::MultiGzDecoder;
use flate2::{Compression, GzBuilder};

use crate::encoding::FilenameDecoder;
use crate::error::{map_io, ArchiveError};
use crate::plan::{invalid, plan_entries, temp_path};
use crate::progress::{CountingReader, ThrottledProgress};
use crate::safe_path::{has_reparse_ancestor, safe_join, to_verbatim};
use crate::{
    ArchiveReader, CreateReport, CreateRequest, Entry, ExtractReport, ExtractRequest, Level,
    OpenOptions, Overwrite, Progress, TaskCtx,
};

/// Smallest possible gzip file: 10-byte header + 8-byte trailer.
const MIN_GZIP_LEN: u64 = 18;

/// Bare gzip stream reader.
pub struct GzReader {
    path: PathBuf,
    decoder: FilenameDecoder,
}

struct GzInfo {
    name: String,
    mtime: Option<i64>,
    packed: u64,
}

impl GzReader {
    /// Open a bare `.gz` file for reading.
    pub fn open(path: &Path, opts: &OpenOptions) -> Result<Self, ArchiveError> {
        let decoder = FilenameDecoder::from_override(opts.filename_encoding.as_deref())?;
        Ok(Self {
            path: path.to_path_buf(),
            decoder,
        })
    }

    /// Read the gzip header (name / mtime) without decoding the body.
    fn info(&self) -> Result<GzInfo, ArchiveError> {
        let file = File::open(&self.path).map_err(map_io)?;
        let packed = file.metadata().map_err(map_io)?.len();
        if packed < MIN_GZIP_LEN {
            return Err(ArchiveError::Corrupt(format!(
                "gzip stream is only {packed} bytes, the minimum is {MIN_GZIP_LEN}"
            )));
        }

        let mut probe = [0u8; 1];
        let mut decoder = MultiGzDecoder::new(BufReader::new(file));
        // Parsing the header happens on the first read; a 1-byte probe is
        // enough and EOF is fine for empty payloads.
        if let Err(err) = decoder.read(&mut probe) {
            return Err(map_gz_error(err));
        }
        let (raw_name, mtime) = match decoder.header() {
            Some(header) => (
                header.filename().map(|bytes| bytes.to_vec()),
                match header.mtime() {
                    0 => None,
                    seconds => Some(i64::from(seconds)),
                },
            ),
            None => (None, None),
        };

        let name = match raw_name {
            Some(raw) if !raw.is_empty() => normalise_path(&self.decoder.decode_name(&raw, false)),
            _ => default_name(&self.path),
        };
        Ok(GzInfo {
            name,
            mtime,
            packed,
        })
    }
}

impl ArchiveReader for GzReader {
    fn list(&mut self) -> Result<Vec<Entry>, ArchiveError> {
        let info = self.info()?;
        let limits = crate::limits::Limits::default();
        let mut decoder =
            MultiGzDecoder::new(BufReader::new(File::open(&self.path).map_err(map_io)?));
        let mut buffer = vec![0; 256 * 1024];
        let mut size = 0u64;
        loop {
            let read = decoder.read(&mut buffer).map_err(map_gz_error)?;
            if read == 0 {
                break;
            }
            size = size.saturating_add(read as u64);
            limits.check_ratio(info.packed, size)?;
        }
        Ok(vec![Entry {
            path: info.name,
            is_dir: false,
            size,
            packed_size: Some(info.packed),
            mtime: info.mtime,
            encrypted: false,
        }])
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
                "gzip streams cannot be encrypted",
            )));
        }
        let info = self.info()?;
        std::fs::create_dir_all(&req.dest_dir).map_err(map_io)?;

        let mut report = ExtractReport::default();
        if !selected(req.entries.as_deref(), &info.name) {
            return Ok(report);
        }

        let joined = match safe_join(&req.dest_dir, &info.name) {
            Ok(joined) => joined,
            Err(reason) => {
                report.skipped += 1;
                report
                    .warnings
                    .push(format!("skipped entry {:?}: {reason}", info.name));
                return Ok(report);
            }
        };
        if has_reparse_ancestor(&req.dest_dir, &joined) {
            report.skipped += 1;
            report.warnings.push(format!(
                "skipped entry {:?}: parent is a reparse point (symlink/junction)",
                info.name
            ));
            return Ok(report);
        }

        let mut target = joined.clone();
        if target.exists() {
            match req.overwrite {
                Overwrite::Skip => {
                    report.skipped += 1;
                    return Ok(report);
                }
                Overwrite::Overwrite => {}
                Overwrite::Rename => target = unique_path(&joined),
            }
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(to_verbatim(parent)).map_err(map_io)?;
        }

        let mut progress = ThrottledProgress::new(|sample: Progress| (ctx.on_progress)(sample));
        let file = File::open(&self.path).map_err(map_io)?;
        let counting = CountingReader::new(BufReader::with_capacity(256 * 1024, file));
        let counter = counting.counter();
        let mut decoder = MultiGzDecoder::new(counting);

        let mut buffer = vec![0u8; 256 * 1024];
        let mut written: u64 = 0;
        req.limits.check_entry_count(1)?;
        let mut space_budget = 0u64;
        crate::layout::write_entry(&to_verbatim(&target), req.overwrite, |output| {
            loop {
                if ctx.cancel.load(Ordering::Relaxed) {
                    return Err(ArchiveError::Cancelled);
                }
                let read = match decoder.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(read) => read,
                    Err(err) => return Err(map_gz_error(err)),
                };
                written = written.saturating_add(read as u64);
                req.limits.check_ratio(info.packed, written)?;
                if space_budget < read as u64 {
                    space_budget = crate::limits::available_space(&req.dest_dir)?
                        .saturating_sub(req.limits.disk_reserve)
                        .min(16 * 1024 * 1024);
                    if space_budget < read as u64 {
                        return Err(ArchiveError::DiskFull(
                            "insufficient space for gzip output".into(),
                        ));
                    }
                }
                space_budget -= read as u64;
                output.write_all(&buffer[..read]).map_err(map_io)?;
                progress.emit(Progress {
                    bytes_done: counter.load(Ordering::Relaxed),
                    bytes_total: info.packed,
                    current: Some(info.name.clone()),
                });
            }
            Ok(())
        })?;
        report.extracted = 1;
        report.bytes_written = written;
        progress.finish(Progress {
            bytes_done: counter.load(Ordering::Relaxed),
            bytes_total: info.packed,
            current: None,
        });
        Ok(report)
    }
}

/// Create a bare `.gz` from exactly one file input.
pub fn create_gz(req: &CreateRequest, ctx: &TaskCtx<'_>) -> Result<CreateReport, ArchiveError> {
    if req.encrypt_names {
        return Err(ArchiveError::UnsupportedMethod(String::from(
            "gzip streams cannot encrypt file names",
        )));
    }
    if req
        .password
        .as_deref()
        .is_some_and(|value| !value.is_empty())
    {
        return Err(ArchiveError::UnsupportedMethod(String::from(
            "gzip streams cannot be encrypted",
        )));
    }

    let (entries, warnings) = plan_entries(&req.inputs)?;
    if entries.len() != 1 || entries[0].is_dir {
        return Err(unsupported_gz_input());
    }
    let entry = &entries[0];
    let bytes_in = entry.size;

    if let Some(parent) = req.dest_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(map_io)?;
        }
    }

    let temp = temp_path(&req.dest_path);
    let _ = std::fs::remove_file(&temp);
    if let Err(err) = write_gz(&temp, req.level, entry, ctx) {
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
        entries: 1,
        files: 1,
        dirs: 0,
        bytes_in,
        bytes_out,
        warnings,
    })
}

/// Error for `gz` creation with zero / several / directory inputs.
fn unsupported_gz_input() -> ArchiveError {
    ArchiveError::UnsupportedMethod(String::from(
        "a .gz stream holds exactly one file; pass a single file input",
    ))
}

/// Stream one file into a gzip container (FNAME + MTIME preserved).
fn write_gz(
    path: &Path,
    level: Level,
    entry: &crate::plan::PlannedEntry,
    ctx: &TaskCtx<'_>,
) -> Result<(), ArchiveError> {
    if entry.archive_name.contains('\0') {
        return Err(invalid("file name contains a NUL byte"));
    }
    let file = File::create(path).map_err(map_io)?;
    let buffered = std::io::BufWriter::with_capacity(256 * 1024, file);
    let mut encoder = GzBuilder::new()
        .filename(entry.archive_name.as_bytes().to_vec())
        .mtime(u32::try_from(entry.mtime.unwrap_or(0)).unwrap_or(0))
        .write(buffered, Compression::new(level.gzip_level()));

    let mut input = File::open(&entry.disk_path).map_err(map_io)?;
    let mut progress = ThrottledProgress::new(|sample: Progress| (ctx.on_progress)(sample));
    let mut buffer = vec![0u8; 256 * 1024];
    let mut done: u64 = 0;
    loop {
        if ctx.cancel.load(Ordering::Relaxed) {
            return Err(ArchiveError::Cancelled);
        }
        let read = input.read(&mut buffer).map_err(map_io)?;
        if read == 0 {
            break;
        }
        encoder.write_all(&buffer[..read]).map_err(map_io)?;
        done += read as u64;
        progress.emit(Progress {
            bytes_done: done,
            bytes_total: entry.size,
            current: Some(entry.archive_name.clone()),
        });
    }
    if done != entry.size {
        return Err(ArchiveError::Corrupt(format!(
            "input {} changed size while archiving ({} -> {done})",
            entry.disk_path.display(),
            entry.size
        )));
    }
    let mut buffered = encoder.finish().map_err(map_io)?;
    buffered.flush().map_err(map_io)?;
    progress.finish(Progress {
        bytes_done: done,
        bytes_total: entry.size,
        current: None,
    });
    Ok(())
}

/// Decompressed file name when the gzip header carries no FNAME.
fn default_name(path: &Path) -> String {
    let file = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let lower = file.to_ascii_lowercase();
    if lower.ends_with(".tgz") && file.len() > 4 {
        return format!("{}.tar", &file[..file.len() - 4]);
    }
    if lower.ends_with(".gz") && file.len() > 3 {
        return file[..file.len() - 3].to_owned();
    }
    if file.is_empty() {
        String::from("data")
    } else {
        file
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

/// Map gzip stream errors: truncated / bad CRC / bad payload all mean corrupt.
fn map_gz_error(err: std::io::Error) -> ArchiveError {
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

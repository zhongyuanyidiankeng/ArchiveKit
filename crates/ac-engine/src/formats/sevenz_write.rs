//! 7Z create backend (M3: LZMA2 presets, solid switch, AES-256, header encryption).
//!
//! Verified against `sevenz-rust2 = 0.28.0` (see `examples/sevenz_probe.rs` and
//! `docs/HANDOFF.md`):
//! * `ArchiveWriter::create(path)`, `set_content_methods(Vec<EncoderConfiguration>)`,
//!   `set_encrypt_header(bool)` (default **true**), `push_archive_entry(entry, Option<R>)`
//!   (one block per entry) and `push_archive_entries(entries, Vec<SourceReader<R>>)`
//!   (one solid block; the two vectors must have the same length), `finish()`.
//! * `encoder_options::Lzma2Options::from_level(u32)` and
//!   `encoder_options::AesEncoderOptions::new(Password)`; the AES coder goes
//!   **first** in the method chain, i.e. `[aes, lzma2]`.
//! * `set_encrypt_header(true)` reuses the AES coder of the content methods to
//!   encrypt the header (file names).

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use sevenz_rust2::encoder_options::{AesEncoderOptions, Lzma2Options};
use sevenz_rust2::{ArchiveEntry, ArchiveWriter, EncoderConfiguration, Password, SourceReader};

use crate::error::{map_io, ArchiveError};
use crate::limits::Limits;
use crate::plan::{invalid, plan_entries, temp_path, PlannedEntry};
use crate::progress::ThrottledProgress;
use crate::{CreateReport, CreateRequest, Progress, TaskCtx};

/// Files per solid block: keeps the number of simultaneously open handles sane
/// while still giving LZMA2 a solid window to work with.
const SOLID_BATCH_FILES: usize = 64;
/// Also close a solid block once this many uncompressed bytes are queued.
const SOLID_BATCH_BYTES: u64 = 8 * 1024 * 1024;

/// Create a 7Z archive from `req.inputs` (§5.4: LZMA2, solid by default).
pub fn create_sevenz(req: &CreateRequest, ctx: &TaskCtx<'_>) -> Result<CreateReport, ArchiveError> {
    let password = req.password.as_deref().filter(|value| !value.is_empty());
    if req.encrypt_names && password.is_none() {
        return Err(invalid("7z cannot encrypt file names without a password"));
    }

    let (entries, warnings) = plan_entries(&req.inputs)?;
    if entries.is_empty() {
        return Err(invalid("no input files to archive"));
    }
    Limits::default().check_entry_count(entries.len() as u64)?;
    let mut names = HashSet::with_capacity(entries.len());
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
    if let Err(err) = write_archive(&temp, req, &entries, bytes_in, ctx) {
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

/// Write every planned entry into `path` (a temp file renamed by the caller).
fn write_archive(
    path: &Path,
    req: &CreateRequest,
    entries: &[PlannedEntry],
    bytes_in: u64,
    ctx: &TaskCtx<'_>,
) -> Result<(), ArchiveError> {
    let mut writer = ArchiveWriter::create(path).map_err(map_write_error)?;
    writer.set_content_methods(content_methods(req));
    writer.set_encrypt_header(req.encrypt_names);

    let state = Rc::new(ProgressState::new(bytes_in, ctx));
    if req.solid {
        write_solid(&mut writer, entries, &state, ctx)?;
    } else {
        write_per_entry(&mut writer, entries, &state, ctx)?;
    }

    writer.finish().map_err(map_write_io)?;
    state.finish();
    Ok(())
}

/// Every planned entry lands in one solid block per batch — that is what a 7z
/// solid archive is (§5.4); directories travel with the batch without streams.
fn write_solid(
    writer: &mut ArchiveWriter<File>,
    entries: &[PlannedEntry],
    state: &Rc<ProgressState<'_>>,
    ctx: &TaskCtx<'_>,
) -> Result<(), ArchiveError> {
    let mut batch: Vec<(ArchiveEntry, PathBuf)> = Vec::new();
    let mut batch_bytes = 0u64;
    for entry in entries {
        if ctx.cancel.load(Ordering::Relaxed) {
            return Err(ArchiveError::Cancelled);
        }
        batch_bytes += entry.size;
        batch.push((archive_entry(entry), entry.disk_path.clone()));
        if batch.len() >= SOLID_BATCH_FILES || batch_bytes >= SOLID_BATCH_BYTES {
            flush_solid(writer, &mut batch, state)?;
            batch_bytes = 0;
        }
    }
    flush_solid(writer, &mut batch, state)
}

/// Push the queued entries as one block and clear the batch.
fn flush_solid(
    writer: &mut ArchiveWriter<File>,
    batch: &mut Vec<(ArchiveEntry, PathBuf)>,
    state: &Rc<ProgressState<'_>>,
) -> Result<(), ArchiveError> {
    if batch.is_empty() {
        return Ok(());
    }
    let queued = std::mem::take(batch);
    let mut entries = Vec::with_capacity(queued.len());
    let mut readers = Vec::with_capacity(queued.len());
    for (entry, disk_path) in queued {
        let name = entry.name().to_string();
        let is_dir = entry.is_directory();
        let inner: Box<dyn Read> = if is_dir {
            Box::new(io::empty())
        } else {
            Box::new(File::open(&disk_path).map_err(map_io)?)
        };
        entries.push(entry);
        readers.push(SourceReader::new(ProgressReader {
            inner,
            state: Rc::clone(state),
            name,
        }));
    }
    writer
        .push_archive_entries(entries, readers)
        .map_err(map_write_error)?;
    Ok(())
}

/// One block per entry (the `--no-solid` switch).
fn write_per_entry(
    writer: &mut ArchiveWriter<File>,
    entries: &[PlannedEntry],
    state: &Rc<ProgressState<'_>>,
    ctx: &TaskCtx<'_>,
) -> Result<(), ArchiveError> {
    for entry in entries {
        if ctx.cancel.load(Ordering::Relaxed) {
            return Err(ArchiveError::Cancelled);
        }
        let archive_entry = archive_entry(entry);
        if entry.is_dir {
            writer
                .push_archive_entry(archive_entry, None::<io::Empty>)
                .map_err(map_write_error)?;
            continue;
        }
        let name = archive_entry.name().to_string();
        let file = File::open(&entry.disk_path).map_err(map_io)?;
        let reader = ProgressReader {
            inner: Box::new(file),
            state: Rc::clone(state),
            name,
        };
        writer
            .push_archive_entry(archive_entry, Some(reader))
            .map_err(map_write_error)?;
    }
    Ok(())
}

/// §5.5 presets plus the optional AES-256 coder (which must come first so the
/// data is compressed before it is encrypted).
fn content_methods(req: &CreateRequest) -> Vec<EncoderConfiguration> {
    let mut methods = Vec::with_capacity(2);
    if let Some(password) = req.password.as_deref().filter(|value| !value.is_empty()) {
        methods.push(AesEncoderOptions::new(Password::from(password)).into());
    }
    methods.push(Lzma2Options::from_level(req.level.lzma2_level()).into());
    methods
}

/// Build the archive metadata from the on-disk file (keeps mtime / attributes).
fn archive_entry(entry: &PlannedEntry) -> ArchiveEntry {
    ArchiveEntry::from_path(&entry.disk_path, entry.archive_name.clone())
}

/// Progress counter shared by every reader of one archive, so the callback sees
/// real byte counts while LZMA2 pulls data through the readers.
type ProgressSink<'a> = Box<dyn FnMut(Progress) + 'a>;

struct ProgressState<'a> {
    total: u64,
    done: Cell<u64>,
    progress: RefCell<ThrottledProgress<ProgressSink<'a>>>,
    cancel: &'a AtomicBool,
}

impl<'a> ProgressState<'a> {
    fn new(total: u64, ctx: &'a TaskCtx<'a>) -> Self {
        let sink: ProgressSink<'a> = Box::new(move |sample| (ctx.on_progress)(sample));
        Self {
            total,
            done: Cell::new(0),
            progress: RefCell::new(ThrottledProgress::new(sink)),
            cancel: ctx.cancel,
        }
    }

    fn finish(&self) {
        let mut progress = self.progress.borrow_mut();
        progress.finish(Progress {
            bytes_done: self.done.get(),
            bytes_total: self.total,
            current: None,
        });
    }
}

/// Reader wrapper that feeds the shared progress counter and honours cancel.
struct ProgressReader<'a> {
    inner: Box<dyn Read>,
    state: Rc<ProgressState<'a>>,
    name: String,
}

impl Read for ProgressReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.state.cancel.load(Ordering::Relaxed) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }
        let read = self.inner.read(buf)?;
        if read > 0 {
            let done = self.state.done.get() + read as u64;
            self.state.done.set(done);
            let mut progress = self.state.progress.borrow_mut();
            progress.emit(Progress {
                bytes_done: done,
                bytes_total: self.state.total,
                current: Some(self.name.clone()),
            });
        }
        Ok(read)
    }
}

/// Map `sevenz-rust2` write-side errors onto [`ArchiveError`].
fn map_write_error(err: sevenz_rust2::Error) -> ArchiveError {
    match err {
        sevenz_rust2::Error::Io(err, _) => map_write_io(err),
        sevenz_rust2::Error::Unsupported(message) => {
            ArchiveError::UnsupportedMethod(message.into_owned())
        }
        sevenz_rust2::Error::UnsupportedCompressionMethod(method) => {
            ArchiveError::UnsupportedMethod(method)
        }
        other => ArchiveError::Internal(other.to_string()),
    }
}

/// A cancelled reader reports `Interrupted`; that is a user cancellation, not IO.
fn map_write_io(err: std::io::Error) -> ArchiveError {
    if err.kind() == std::io::ErrorKind::Interrupted {
        return ArchiveError::Cancelled;
    }
    map_io(err)
}

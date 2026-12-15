//! Input planning shared by every archive writer (M2b ZIP, M2c TAR/GZ).
//!
//! Turns `CreateRequest::inputs` into a deterministic, ordered list of archive
//! entries: a directory input brings its own name as the archive root, children
//! follow their parent, symlinks are skipped with a warning and every archive
//! name uses `/` separators.

use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use walkdir::WalkDir;

use crate::error::{map_io, ArchiveError};

/// One input item, resolved to its on-disk path and its archive name.
#[derive(Debug, Clone)]
pub struct PlannedEntry {
    pub disk_path: PathBuf,
    pub archive_name: String,
    pub size: u64,
    pub is_dir: bool,
    /// Unix seconds (UTC interpretation, matching the readers).
    pub mtime: Option<i64>,
}

/// Expand every input into ordered archive entries (parents before children).
pub fn plan_entries(inputs: &[PathBuf]) -> Result<(Vec<PlannedEntry>, Vec<String>), ArchiveError> {
    if inputs.is_empty() {
        return Err(invalid("no input paths"));
    }
    let mut entries = Vec::new();
    let mut warnings = Vec::new();
    for input in inputs {
        let metadata = std::fs::symlink_metadata(input).map_err(map_io)?;
        if metadata.file_type().is_symlink() {
            warnings.push(format!("skipped symlink input {}", input.display()));
            continue;
        }
        let root_name = input
            .file_name()
            .and_then(OsStr::to_str)
            .ok_or_else(|| invalid(format!("input {} has no usable file name", input.display())))?;
        let base = input.parent().unwrap_or_else(|| Path::new(""));

        if !metadata.is_dir() {
            entries.push(PlannedEntry {
                disk_path: input.clone(),
                archive_name: root_name.to_owned(),
                size: metadata.len(),
                is_dir: false,
                mtime: unix_mtime(&metadata),
            });
            continue;
        }

        for item in WalkDir::new(input).follow_links(false).sort_by_file_name() {
            let item = item.map_err(walk_error)?;
            let file_type = item.file_type();
            if file_type.is_symlink() {
                warnings.push(format!("skipped symlink {}", item.path().display()));
                continue;
            }
            let size = if file_type.is_file() {
                item.metadata().map_err(walk_error)?.len()
            } else {
                0
            };
            entries.push(PlannedEntry {
                disk_path: item.path().to_path_buf(),
                archive_name: relative_name(item.path(), base)?,
                size,
                is_dir: file_type.is_dir(),
                mtime: item.metadata().ok().and_then(|meta| unix_mtime(&meta)),
            });
        }
    }
    Ok((entries, warnings))
}

/// Archive name for `path` relative to `base`, using `/` separators.
pub fn relative_name(path: &Path, base: &Path) -> Result<String, ArchiveError> {
    let relative = path
        .strip_prefix(base)
        .map_err(|_| invalid(format!("{} is outside {}", path.display(), base.display())))?;
    let mut parts = Vec::new();
    for component in relative.components() {
        match component {
            Component::Normal(part) => parts.push(
                part.to_str()
                    .ok_or_else(|| invalid(format!("non-UTF-8 path {}", path.display())))?,
            ),
            Component::CurDir => {}
            _ => return Err(invalid(format!("unusable path {}", path.display()))),
        }
    }
    Ok(parts.join("/"))
}

/// Current modification time in Unix seconds (pre-1970 gives `None`).
pub fn unix_mtime(metadata: &std::fs::Metadata) -> Option<i64> {
    let modified = metadata.modified().ok()?;
    let elapsed = modified.duration_since(UNIX_EPOCH).ok()?;
    i64::try_from(elapsed.as_secs()).ok()
}

/// `<dest>.<pid>.part` — written first, renamed into place on success.
pub fn temp_path(dest: &Path) -> PathBuf {
    let mut name = dest.as_os_str().to_os_string();
    name.push(format!(".{}.part", std::process::id()));
    PathBuf::from(name)
}

/// Invalid create request (kept on the `Io` code, matching the ZIP writer).
pub fn invalid(message: impl Into<String>) -> ArchiveError {
    ArchiveError::Io(format!("invalid create request: {}", message.into()))
}

fn walk_error(err: walkdir::Error) -> ArchiveError {
    match err.io_error() {
        Some(io) => map_io(std::io::Error::new(io.kind(), io.to_string())),
        None => ArchiveError::Internal(err.to_string()),
    }
}

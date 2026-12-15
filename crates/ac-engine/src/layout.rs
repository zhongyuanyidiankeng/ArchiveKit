//! `intoFolder` layout handling (§5.4 "avoid double extraction").
//!
//! `IntoFolder::Auto` must not first scan an archive and then extract it: the
//! extraction happens once, into a hidden temp directory *inside* the target
//! directory, and afterwards the layout is fixed up with same-volume
//! `rename`s (zero copy):
//!
//! * `Auto`, exactly one top-level directory → that directory is renamed into
//!   the destination and the temp directory is removed.
//! * `Auto`, anything else → the temp directory itself is renamed to
//!   `<dest>/<archive stem>`.
//! * `Always` → same as the second case, no inspection.
//! * `Never` → extract straight into `req.dest_dir` (no temp directory).
//!
//! The temp directory is dot-prefixed (`.ac-tmp-<pid>-<n>`); the Windows
//! hidden *attribute* is not set because the safe std API cannot do that.

use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{map_io, ArchiveError};
use crate::{ExtractReport, ExtractRequest, IntoFolder, Overwrite, TaskCtx};

/// Prefix of the temp directory created inside the destination.
const TEMP_PREFIX: &str = ".ac-tmp-";

/// Run `extract_fn` honouring `req.into_folder` (see module docs).
///
/// `archive_name` is the archive file name (used to derive the folder name);
/// pass the plain file name, e.g. `photos.tar.gz`.
pub fn extract_with_layout<F>(
    req: &ExtractRequest,
    archive_name: &str,
    ctx: &TaskCtx<'_>,
    extract_fn: F,
) -> Result<ExtractReport, ArchiveError>
where
    F: FnOnce(&ExtractRequest, &TaskCtx<'_>) -> Result<ExtractReport, ArchiveError>,
{
    if req.into_folder == IntoFolder::Never {
        return extract_fn(req, ctx);
    }

    fs::create_dir_all(&req.dest_dir).map_err(map_io)?;
    let temp = create_temp_dir(&req.dest_dir)?;
    let mut inner = req.clone();
    inner.dest_dir = temp.clone();
    inner.into_folder = IntoFolder::Never;

    let mut report = match extract_fn(&inner, ctx) {
        Ok(report) => report,
        Err(err) => {
            let _ = fs::remove_dir_all(&temp);
            return Err(err);
        }
    };

    let outcome = finalize(
        &temp,
        &req.dest_dir,
        archive_name,
        req.into_folder,
        req.overwrite,
        &mut report,
    );
    // Whatever happened, the temp directory must not survive.
    let _ = fs::remove_dir_all(&temp);
    outcome?;
    Ok(report)
}

/// Move extracted content out of `temp` into its final place.
fn finalize(
    temp: &Path,
    dest: &Path,
    archive_name: &str,
    mode: IntoFolder,
    overwrite: Overwrite,
    report: &mut ExtractReport,
) -> Result<(), ArchiveError> {
    let mut children = read_dir_sorted(temp)?;
    if children.is_empty() {
        report
            .warnings
            .push(String::from("nothing was extracted, no folder created"));
        return Ok(());
    }

    let single_top_dir = children.len() == 1 && children[0].is_dir();
    let (source, target_name) = if mode == IntoFolder::Auto && single_top_dir {
        let child = children.remove(0);
        let name = child
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .ok_or_else(|| ArchiveError::Internal(String::from("temp child without a name")))?;
        (child, name)
    } else {
        (temp.to_path_buf(), folder_name(archive_name))
    };

    let mut target = dest.join(&target_name);
    if target.exists() {
        match overwrite {
            Overwrite::Skip => {
                report.warnings.push(format!(
                    "destination {:?} already exists, skipped moving extracted files into it",
                    target.display().to_string()
                ));
                return Ok(());
            }
            Overwrite::Rename => target = unique_dir_path(&target),
            Overwrite::Overwrite => {
                if target.is_dir() {
                    fs::remove_dir_all(&target).map_err(map_io)?;
                } else {
                    fs::remove_file(&target).map_err(map_io)?;
                }
            }
        }
    }

    fs::rename(&source, &target).map_err(map_io)?;
    Ok(())
}

/// Create a fresh dot-prefixed temp directory inside `dest`.
fn create_temp_dir(dest: &Path) -> Result<PathBuf, ArchiveError> {
    for index in 0..1_000u32 {
        let candidate = dest.join(format!("{TEMP_PREFIX}{}-{index}", std::process::id()));
        match fs::create_dir(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(map_io(err)),
        }
    }
    Err(ArchiveError::Io(String::from(
        "could not create a temp directory inside the destination",
    )))
}

/// Directory children sorted by file name (stable ordering for tests).
fn read_dir_sorted(dir: &Path) -> Result<Vec<PathBuf>, ArchiveError> {
    let mut children = Vec::new();
    for item in fs::read_dir(dir).map_err(map_io)? {
        let item = item.map_err(map_io)?;
        children.push(item.path());
    }
    children.sort();
    Ok(children)
}

/// Folder name derived from the archive file name (`photos.tar.gz` → `photos`).
pub fn folder_name(archive_name: &str) -> String {
    let lower = archive_name.to_ascii_lowercase();
    const SUFFIXES: [&str; 10] = [
        ".tar.gz", ".tar.bz2", ".tar.xz", ".tar.zst", ".tgz", ".tbz", ".txz", ".tar", ".gz", ".zip",
    ];
    for suffix in SUFFIXES {
        if lower.ends_with(suffix) && archive_name.len() > suffix.len() {
            return archive_name[..archive_name.len() - suffix.len()].to_owned();
        }
    }
    match archive_name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem.to_owned(),
        _ => archive_name.to_owned(),
    }
}

/// `name (n)` until the path does not exist.
fn unique_dir_path(path: &Path) -> PathBuf {
    let parent = path.parent().unwrap_or_else(|| Path::new(""));
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    for index in 1..10_000u32 {
        let candidate = parent.join(format!("{name} ({index})"));
        if !candidate.exists() {
            return candidate;
        }
    }
    path.to_path_buf()
}

//! Path-traversal defence — the **only** gateway for extraction writes.
//!
//! [`safe_join`] takes the destination root and a raw archive entry path and
//! returns a canonical path that is guaranteed to stay inside `dest_root`, or a
//! [`SkipReason`] telling the caller to drop that entry (and record a warning)
//! without aborting the whole extraction.
//!
//! The traversal is rejected *before* and *after* sanitisation; every illegal
//! filename character is replaced, trailing dots/spaces are stripped and
//! reserved device names (`CON`, `NUL`, `COM1`…) are prefixed with `_`.

use std::fmt;
use std::path::{Path, PathBuf};

/// Windows individual path-component byte limit.
const MAX_SEGMENT_BYTES: usize = 255;
/// Windows overall path character limit (matches the `\\?\` extended ceiling).
const MAX_PATH_CHARS: usize = 32767;
/// `FILE_ATTRIBUTE_REPARSE_POINT` — junctions/symlinks are reparse points.
#[cfg(windows)]
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

/// Why an archive entry path could not be turned into a safe destination path.
///
/// A `SkipReason` is *not* a fatal error: the caller records a warning and keeps
/// processing the remaining entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkipReason {
    /// Input string is empty, or reduced to nothing by sanitisation.
    EmptyPath,
    /// Root-absolute path (`/etc/passwd`, `\Windows`).
    AbsolutePath,
    /// Drive-qualified path (`C:\x`, `C:relative`, `a:/b`).
    DriveRelativePath,
    /// UNC path (`\\server\share`, `//server/share`).
    UncPath,
    /// Extended-length prefix (`\\?\`, `\\.\`).
    ExtendedPrefix,
    /// Contains a `..` component (checked before and after sanitisation).
    ParentTraversal,
    /// A component becomes empty after trimming trailing dots/spaces (`...`).
    EmptyName,
    /// A single component exceeds [`MAX_SEGMENT_BYTES`].
    NameTooLong(usize),
    /// The assembled path exceeds [`MAX_PATH_CHARS`].
    PathTooLong(usize),
    /// A parent in the chain is a reparse point (symlink / junction).
    ReparsePoint,
    /// Defensive: assembled path did not start with `dest_root`.
    EscapesRoot,
}

impl SkipReason {
    /// Short, stable, human-readable reason code.
    pub fn reason(&self) -> &'static str {
        match self {
            SkipReason::EmptyPath => "empty path",
            SkipReason::AbsolutePath => "absolute path",
            SkipReason::DriveRelativePath => "drive-qualified path",
            SkipReason::UncPath => "UNC path",
            SkipReason::ExtendedPrefix => "extended-length path prefix",
            SkipReason::ParentTraversal => "parent directory traversal",
            SkipReason::EmptyName => "empty file name",
            SkipReason::NameTooLong(_) => "file name too long",
            SkipReason::PathTooLong(_) => "path too long",
            SkipReason::ReparsePoint => "reparse point (symlink/junction)",
            SkipReason::EscapesRoot => "path escapes destination root",
        }
    }
}

impl fmt::Display for SkipReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SkipReason::NameTooLong(n) => write!(f, "{} ({n} bytes)", self.reason()),
            SkipReason::PathTooLong(n) => write!(f, "{} ({n} chars)", self.reason()),
            _ => f.write_str(self.reason()),
        }
    }
}

impl std::error::Error for SkipReason {}

/// Sink that receives one warning per skipped entry.
pub trait WarningSink {
    fn warn(&self, reason: SkipReason);
}

/// [`safe_join`] that reports a skip to `sink` instead of bubbling an `Err`.
///
/// Returns `Some(path)` on success, `None` for a skipped entry; the extraction
/// loop keeps going.
pub fn safe_join_notifying(
    dest_root: &Path,
    entry_path: &str,
    sink: &dyn WarningSink,
) -> Option<PathBuf> {
    match safe_join(dest_root, entry_path) {
        Ok(path) => Some(path),
        Err(reason) => {
            sink.warn(reason);
            None
        }
    }
}

/// Sanitise `entry_path` and join it onto `dest_root`, refusing anything that
/// could escape the destination or hit a reserved name.
pub fn safe_join(dest_root: &Path, entry_path: &str) -> Result<PathBuf, SkipReason> {
    if entry_path.is_empty() {
        return Err(SkipReason::EmptyPath);
    }

    // Extended-length / device prefixes first — they carry their own `\`s.
    if entry_path.starts_with(r"\\?\") || entry_path.starts_with(r"\\.\") {
        return Err(SkipReason::ExtendedPrefix);
    }
    // UNC (`\\server\share`, `//server/share`).
    if entry_path.starts_with(r"\\") || entry_path.starts_with("//") {
        return Err(SkipReason::UncPath);
    }
    // Rooted absolute (`/x`, `\x`).
    if entry_path.starts_with('/') || entry_path.starts_with('\\') {
        return Err(SkipReason::AbsolutePath);
    }
    // Drive-qualified (`C:\x`, `C:relative`, `a:/b`, `a:b`).
    if is_drive_qualified(entry_path) {
        return Err(SkipReason::DriveRelativePath);
    }

    let mut segments: Vec<String> = Vec::new();
    for raw in entry_path.split(['/', '\\']) {
        if raw.is_empty() || raw == "." {
            // Collapse `//` runs and current-directory markers.
            continue;
        }
        if raw == ".." {
            return Err(SkipReason::ParentTraversal);
        }
        let cleaned = sanitize_segment(raw);
        if cleaned.is_empty() {
            return Err(SkipReason::EmptyName);
        }
        segments.push(cleaned);
    }

    // Second `..` check, after sanitisation (defence in depth).
    if segments.iter().any(|s| s == "..") {
        return Err(SkipReason::ParentTraversal);
    }
    if segments.is_empty() {
        return Err(SkipReason::EmptyPath);
    }

    for seg in &segments {
        if seg.len() > MAX_SEGMENT_BYTES {
            return Err(SkipReason::NameTooLong(seg.len()));
        }
    }

    let mut out = dest_root.to_path_buf();
    for seg in &segments {
        out.push(seg);
    }

    let total = out.to_string_lossy().chars().count();
    if total > MAX_PATH_CHARS {
        return Err(SkipReason::PathTooLong(total));
    }

    // Final prefix assertion: the joined path must stay under `dest_root`.
    if !out.starts_with(dest_root) {
        return Err(SkipReason::EscapesRoot);
    }

    Ok(out)
}

/// `true` when the first byte is an ASCII letter followed by `:`.
fn is_drive_qualified(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic()
}

/// Replace illegal characters, strip trailing dots/spaces and prefix reserved
/// device names (`CON`, `NUL`, `COM1`…) with `_`.
fn sanitize_segment(seg: &str) -> String {
    let mut cleaned = String::with_capacity(seg.len());
    for ch in seg.chars() {
        let mapped = match ch {
            '<' | '>' | ':' | '"' | '|' | '?' | '*' => '_',
            c if (c as u32) < 0x20 => '_', // control chars incl. NUL
            c => c,
        };
        cleaned.push(mapped);
    }

    let trimmed = cleaned.trim_end_matches(['.', ' ']);
    let mut result = trimmed.to_string();
    if result.is_empty() {
        return result;
    }

    let base = result.split('.').next().unwrap_or("");
    if is_reserved_name(base) {
        result.insert(0, '_');
    }
    result
}

/// Windows reserved device names, matched case-insensitively *before* the first
/// dot, exactly as the OS resolves them.
fn is_reserved_name(base: &str) -> bool {
    let upper = base.to_ascii_uppercase();
    if matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
        return true;
    }
    let bytes = upper.as_bytes();
    if bytes.len() == 4 {
        let last = bytes[3];
        let device_prefix = upper.starts_with("COM") || upper.starts_with("LPT");
        return device_prefix && last.is_ascii_digit() && last != b'0';
    }
    false
}

/// Prefix `path` with the `\\?\` extended-length marker (max path ~32767).
///
/// Intended for the M2 write path; idempotent and a no-op on non-Windows.
#[cfg(windows)]
pub fn to_verbatim(path: &Path) -> PathBuf {
    use std::ffi::OsString;
    use std::path::{Component, Prefix};

    // Extended paths must be absolute and use backslashes. Resolve without
    // following symlinks or requiring the output file to exist.
    let Ok(absolute) = std::path::absolute(path) else {
        return path.to_path_buf();
    };
    let mut components = absolute.components();
    let Some(Component::Prefix(prefix)) = components.next() else {
        return absolute;
    };
    match prefix.kind() {
        Prefix::Disk(_) => {
            let mut verbatim = OsString::from(r"\\?\");
            verbatim.push(absolute);
            PathBuf::from(verbatim)
        }
        Prefix::UNC(_, _) => {
            use std::os::windows::ffi::{OsStrExt, OsStringExt};
            let mut verbatim = OsString::from(r"\\?\UNC\");
            let tail = absolute
                .as_os_str()
                .encode_wide()
                .skip(2)
                .collect::<Vec<_>>();
            verbatim.push(OsString::from_wide(&tail));
            PathBuf::from(verbatim)
        }
        _ => absolute,
    }
}

/// Non-Windows fallback: return the path unchanged.
#[cfg(not(windows))]
pub fn to_verbatim(path: &Path) -> PathBuf {
    path.to_path_buf()
}

/// Strip a `\\?\` prefix for display (`dunce`-backed); no-op otherwise.
pub fn to_simplified(path: &Path) -> PathBuf {
    dunce::simplified(path).to_path_buf()
}

/// Walk from `root` down to `joined` and report whether any existing component
/// is a reparse point (symlink or junction). Safe std APIs only — no `unsafe`.
///
/// Used before writing: refuse to follow a symlinked/junction parent that could
/// redirect the write outside `dest_root`.
#[cfg(windows)]
pub fn has_reparse_ancestor(root: &Path, joined: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;

    fn is_reparse(path: &Path) -> bool {
        match std::fs::symlink_metadata(path) {
            Ok(meta) => {
                meta.file_type().is_symlink()
                    || (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
            }
            Err(_) => false,
        }
    }

    if is_reparse(root) {
        return true;
    }
    let rel = match joined.strip_prefix(root) {
        Ok(rel) => rel,
        Err(_) => return true,
    };
    let mut current = root.to_path_buf();
    for comp in rel.components() {
        current.push(comp);
        if is_reparse(&current) {
            return true;
        }
    }
    false
}

/// Non-Windows fallback: reparse points are a Windows concept.
#[cfg(not(windows))]
pub fn has_reparse_ancestor(_root: &Path, _joined: &Path) -> bool {
    false
}

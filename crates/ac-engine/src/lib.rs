//! ArchiveKit core engine.
//!
//! M1 shipped the foundation modules ([`error`], [`safe_path`], [`detect`],
//! [`limits`], [`progress`]). M2a adds the ZIP read backend, M2b the ZIP writer,
//! M2c the TAR / TAR.GZ / GZ backends plus `intoFolder` layout handling, M3 the 7Z backend,
//! M4 the read-only RAR backend (default-on `rar-unrar` feature).

pub mod detect;
pub mod encoding;
pub mod error;
pub mod formats;
pub mod layout;
pub mod limits;
pub mod plan;
pub mod progress;
pub mod safe_path;

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

pub use error::ArchiveError;

/// Container formats the engine recognises by magic number.
///
/// Mirrors `FormatKind` in `apps/desktop/src/api/contract.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatKind {
    Zip,
    SevenZ,
    Rar,
    Tar,
    Gz,
    TarGz,
}

impl Default for FormatKind {
    /// `zip` is the historical default of the compress command.
    fn default() -> Self {
        FormatKind::Zip
    }
}

impl FormatKind {
    /// Lower-case identifier shared with the frontend contract (`zip`, `7z`, ...).
    pub fn as_str(&self) -> &'static str {
        match self {
            FormatKind::Zip => "zip",
            FormatKind::SevenZ => "7z",
            FormatKind::Rar => "rar",
            FormatKind::Tar => "tar",
            FormatKind::Gz => "gz",
            FormatKind::TarGz => "tar.gz",
        }
    }
}

/// One archive entry as reported by [`ArchiveReader::list`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Entry path with `/` separators (not yet written to disk).
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub packed_size: Option<u64>,
    /// Modification time as Unix seconds (UTC interpretation of DOS time).
    pub mtime: Option<i64>,
    pub encrypted: bool,
}

/// Progress sample pushed to the UI (throttled to <= 20/s).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Progress {
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub current: Option<String>,
}

/// Per-task context shared by every backend.
pub struct TaskCtx<'a> {
    pub cancel: &'a AtomicBool,
    pub on_progress: &'a (dyn Fn(Progress) + Sync),
}

/// Where extracted files should land (§5.4 `intoFolder`).
///
/// Mirrors `IntoFolder` in `apps/desktop/src/api/contract.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IntoFolder {
    /// Smart: keep a single top-level directory as-is, otherwise wrap the
    /// extraction in `<dest>/<archive stem>`.
    Auto,
    /// Always wrap in `<dest>/<archive stem>`.
    Always,
    /// Extract straight into `dest_dir` (no extra folder).
    #[default]
    Never,
}

impl IntoFolder {
    /// Contract spelling (`auto` / `always` / `never`).
    pub fn as_str(self) -> &'static str {
        match self {
            IntoFolder::Auto => "auto",
            IntoFolder::Always => "always",
            IntoFolder::Never => "never",
        }
    }
}

/// What to do when the destination file already exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Overwrite {
    /// Write `name (1).ext` next to the existing file (default).
    #[default]
    Rename,
    Skip,
    Overwrite,
}

/// Everything one extraction needs.
#[derive(Debug, Clone, Default)]
pub struct ExtractRequest {
    pub dest_dir: PathBuf,
    /// Only extract these entry paths; directories act as prefixes. `None` = all.
    pub entries: Option<Vec<String>>,
    pub password: Option<String>,
    pub overwrite: Overwrite,
    /// Smart folder layout (§5.4); the Tauri command passes the user setting.
    pub into_folder: IntoFolder,
    /// Anti-bomb thresholds (tests lower the disk reserve for temp dirs).
    pub limits: limits::Limits,
}

/// Summary of an extraction.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExtractReport {
    /// Final directory selected by the layout layer, including conflict renames.
    pub output_dir: Option<PathBuf>,
    pub extracted: u64,
    pub skipped: u64,
    pub bytes_written: u64,
    pub warnings: Vec<String>,
}

/// Compression effort, shared by every writer (§5.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Level {
    /// Fastest (ZIP Deflate 1).
    Fast,
    /// Default balance (ZIP Deflate 6).
    #[default]
    Normal,
    /// Smallest output (ZIP Deflate 9).
    Max,
}

impl Level {
    /// ZIP Deflate level per §5.5: `fast = 1`, `normal = 6`, `max = 9`.
    pub fn zip_deflate_level(self) -> i64 {
        match self {
            Level::Fast => 1,
            Level::Normal => 6,
            Level::Max => 9,
        }
    }

    /// gzip level per §5.5: `fast = 1`, `normal = 6`, `max = 9`.
    pub fn gzip_level(self) -> u32 {
        match self {
            Level::Fast => 1,
            Level::Normal => 6,
            Level::Max => 9,
        }
    }

    /// LZMA2 preset per §5.5: `fast = 1`, `normal = 5`, `max = 9`.
    pub fn lzma2_level(self) -> u32 {
        match self {
            Level::Fast => 1,
            Level::Normal => 5,
            Level::Max => 9,
        }
    }
}

/// Everything one archive creation needs (mirrors `CompressArgs` in
/// `apps/desktop/src/api/contract.ts`).
#[derive(Debug, Clone)]
pub struct CreateRequest {
    /// Files or directories to add; a directory brings its own name as root.
    pub inputs: Vec<PathBuf>,
    /// Archive file to create (overwrites an existing file on success).
    pub dest_path: PathBuf,
    pub format: FormatKind,
    pub level: Level,
    /// AES-256 password; `None` or empty means unencrypted.
    pub password: Option<String>,
    /// 7z-only option: encrypt file names. ZIP cannot do this.
    pub encrypt_names: bool,
    /// 7z-only option: pack entries into solid blocks (§5.4, on by default).
    /// ZIP / TAR / GZ ignore it.
    pub solid: bool,
}

impl Default for CreateRequest {
    /// §5.4: 7Z is solid by default; the other formats ignore the flag.
    fn default() -> Self {
        Self {
            inputs: Vec::new(),
            dest_path: PathBuf::new(),
            format: FormatKind::Zip,
            level: Level::Normal,
            password: None,
            encrypt_names: false,
            solid: true,
        }
    }
}

/// Summary of a successful creation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CreateReport {
    /// Final archive path (the temp file has already been renamed).
    pub output_path: PathBuf,
    /// Directory + file entries written.
    pub entries: u64,
    pub files: u64,
    pub dirs: u64,
    /// Total bytes read from the inputs.
    pub bytes_in: u64,
    /// Size of the finished archive on disk.
    pub bytes_out: u64,
    /// Non-fatal issues (e.g. skipped symlinks).
    pub warnings: Vec<String>,
}

/// Options passed to [`open`].
#[derive(Debug, Clone, Default)]
pub struct OpenOptions {
    /// Force one filename encoding (`utf-8`, `gbk`, `cp437`, any WHATWG label).
    pub filename_encoding: Option<String>,
    /// Password for archives whose **header** is encrypted (7Z encrypt_names).
    ///
    /// Content-only encryption does not need it here: such archives open and list
    /// without a password; the password is then taken from ExtractRequest.
    pub password: Option<String>,
}

/// Backend implemented by each container format.
pub trait ArchiveReader: Send {
    fn list(&mut self) -> Result<Vec<Entry>, ArchiveError>;
    fn extract(
        &mut self,
        req: &ExtractRequest,
        ctx: &TaskCtx<'_>,
    ) -> Result<ExtractReport, ArchiveError>;
}

/// Detect a container by content and open it for reading.
pub fn open(path: &Path, opts: &OpenOptions) -> Result<Box<dyn ArchiveReader>, ArchiveError> {
    match detect::detect_path(path)? {
        Some(FormatKind::Zip) => Ok(Box::new(formats::zip::ZipReader::open(path, opts)?)),
        Some(FormatKind::Tar) => Ok(Box::new(formats::tar::TarReader::open(
            path,
            opts,
            FormatKind::Tar,
        )?)),
        Some(FormatKind::TarGz) => Ok(Box::new(formats::tar::TarReader::open(
            path,
            opts,
            FormatKind::TarGz,
        )?)),
        Some(FormatKind::Gz) => Ok(Box::new(formats::gz::GzReader::open(path, opts)?)),
        Some(FormatKind::SevenZ) => Ok(Box::new(formats::sevenz::SevenzReader::open(path, opts)?)),
        Some(FormatKind::Rar) => Ok(Box::new(formats::rar::RarReader::open(path, opts)?)),
        None => Err(ArchiveError::UnsupportedFormat(String::from(
            "unrecognised container magic",
        ))),
    }
}

/// Create an archive from files or directories.
///
/// ZIP (M2b), TAR / TAR.GZ / GZ (M2c) and 7Z (M3) are implemented. RAR is read-only
/// by design (sect. 5.2) and always returns [`ArchiveError::UnsupportedFormat`].
pub fn create(req: &CreateRequest, ctx: &TaskCtx<'_>) -> Result<CreateReport, ArchiveError> {
    match req.format {
        FormatKind::Zip => formats::zip_write::create_zip(req, ctx),
        FormatKind::SevenZ => formats::sevenz_write::create_sevenz(req, ctx),
        FormatKind::Tar => formats::tar::create_tar(req, ctx, false),
        FormatKind::TarGz => formats::tar::create_tar(req, ctx, true),
        FormatKind::Gz => formats::gz::create_gz(req, ctx),
        other => Err(ArchiveError::UnsupportedFormat(format!(
            "{} writer is not implemented yet",
            other.as_str()
        ))),
    }
}

/// Open `path` and extract it, honouring `req.into_folder` (§5.4).
pub fn extract_archive(
    path: &Path,
    opts: &OpenOptions,
    req: &ExtractRequest,
    ctx: &TaskCtx<'_>,
) -> Result<ExtractReport, ArchiveError> {
    // A 7Z archive with encrypted file names cannot even be parsed without the
    // password, so the extract request password is handed to `open` as well.
    let effective = OpenOptions {
        filename_encoding: opts.filename_encoding.clone(),
        password: opts.password.clone().or_else(|| req.password.clone()),
    };
    let mut reader = open(path, &effective)?;
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    layout::extract_with_layout(req, &name, ctx, |request, context| {
        reader.extract(request, context)
    })
}

/// Engine crate version, injected from Cargo.toml at compile time.
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

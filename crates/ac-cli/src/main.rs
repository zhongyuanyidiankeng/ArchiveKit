//! ArchiveKit command line interface.
//!
//! M2c wires all four subcommands onto the engine: `list` / `extract` /
//! `create` / `bench`. Every engine error is printed as
//! `error[<Code>]: <message>` and exits with code 2.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use ac_engine::{
    create, extract_archive, open, ArchiveError, CreateRequest, ExtractRequest, FormatKind,
    IntoFolder, Level, OpenOptions, Overwrite, Progress, TaskCtx,
};
use clap::{Parser, Subcommand, ValueEnum};

/// ArchiveKit command line interface.
#[derive(Debug, Parser)]
#[command(name = "ac-cli", version, about = "ArchiveKit CLI")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

/// `--overwrite` values (contract spelling).
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum OverwriteArg {
    Rename,
    Skip,
    Overwrite,
}

impl From<OverwriteArg> for Overwrite {
    fn from(value: OverwriteArg) -> Self {
        match value {
            OverwriteArg::Rename => Overwrite::Rename,
            OverwriteArg::Skip => Overwrite::Skip,
            OverwriteArg::Overwrite => Overwrite::Overwrite,
        }
    }
}

/// `--into-folder` values (contract spelling).
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum IntoFolderArg {
    Auto,
    Always,
    Never,
}

impl From<IntoFolderArg> for IntoFolder {
    fn from(value: IntoFolderArg) -> Self {
        match value {
            IntoFolderArg::Auto => IntoFolder::Auto,
            IntoFolderArg::Always => IntoFolder::Always,
            IntoFolderArg::Never => IntoFolder::Never,
        }
    }
}

/// `--format` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum FormatArg {
    Zip,
    #[value(name = "7z")]
    SevenZ,
    #[value(name = "tar")]
    Tar,
    #[value(name = "tar.gz", alias = "targz", alias = "tgz")]
    TarGz,
    #[value(name = "gz")]
    Gz,
}

impl From<FormatArg> for FormatKind {
    fn from(value: FormatArg) -> Self {
        match value {
            FormatArg::Zip => FormatKind::Zip,
            FormatArg::SevenZ => FormatKind::SevenZ,
            FormatArg::Tar => FormatKind::Tar,
            FormatArg::TarGz => FormatKind::TarGz,
            FormatArg::Gz => FormatKind::Gz,
        }
    }
}

/// `--level` values (§5.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum LevelArg {
    Fast,
    Normal,
    Max,
}

impl From<LevelArg> for Level {
    fn from(value: LevelArg) -> Self {
        match value {
            LevelArg::Fast => Level::Fast,
            LevelArg::Normal => Level::Normal,
            LevelArg::Max => Level::Max,
        }
    }
}

/// Subcommands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// List entries of an archive.
    List {
        /// Path to the archive file.
        archive: String,
        /// Force a filename encoding (`utf-8`, `gbk`, `cp437`, ...).
        #[arg(long)]
        encoding: Option<String>,
        /// Password for archives whose header is encrypted (7z `encrypt_names`).
        #[arg(long)]
        password: Option<String>,
    },
    /// Extract an archive into a destination directory.
    Extract {
        /// Path to the archive file.
        archive: String,
        /// Destination directory.
        dest: String,
        /// What to do when a destination file exists.
        #[arg(long, value_enum, default_value_t = OverwriteArg::Rename)]
        overwrite: OverwriteArg,
        /// Smart folder layout (`auto` keeps a single top-level folder).
        #[arg(long, value_enum, default_value_t = IntoFolderArg::Auto)]
        into_folder: IntoFolderArg,
        /// Password for encrypted archives (ZIP / 7Z / RAR).
        #[arg(long)]
        password: Option<String>,
        /// Force a filename encoding.
        #[arg(long)]
        encoding: Option<String>,
    },
    /// Create an archive from files or directories.
    Create {
        /// Destination archive path (format is inferred from the extension).
        dest: String,
        /// Input files or directories.
        inputs: Vec<String>,
        /// Override the format inferred from the destination extension.
        #[arg(long, value_enum)]
        format: Option<FormatArg>,
        /// Compression level.
        #[arg(long, value_enum, default_value_t = LevelArg::Normal)]
        level: LevelArg,
        /// Password for ZIP (AES-256) / 7z archives.
        #[arg(long)]
        password: Option<String>,
        /// 7z only: encrypt file names.
        #[arg(long)]
        encrypt_names: bool,
        /// 7z only: store every entry in its own block instead of solid blocks.
        #[arg(long)]
        no_solid: bool,
    },
    /// Run a throughput benchmark (compression by default).
    Bench {
        /// Optional archive to benchmark reading/extraction against.
        archive: Option<String>,
        /// Fixture size for the synthetic benchmark, in MiB.
        #[arg(long, default_value_t = 64)]
        size_mib: u64,
    },
}

fn run(cli: Cli) -> Result<(), ArchiveError> {
    match cli.command {
        Command::List {
            archive,
            encoding,
            password,
        } => list_archive(&archive, encoding.as_deref(), password),
        Command::Extract {
            archive,
            dest,
            overwrite,
            into_folder,
            password,
            encoding,
        } => extract_archive_cmd(
            &archive,
            &dest,
            overwrite.into(),
            into_folder.into(),
            password,
            encoding.as_deref(),
        ),
        Command::Create {
            dest,
            inputs,
            format,
            level,
            password,
            encrypt_names,
            no_solid,
        } => create_archive(
            &dest,
            &inputs,
            format,
            level.into(),
            password,
            encrypt_names,
            !no_solid,
        ),
        Command::Bench { archive, size_mib } => bench(archive.as_deref(), size_mib),
    }
}

/// `ac-cli list <archive>`: print one line per entry.
fn list_archive(
    archive: &str,
    encoding: Option<&str>,
    password: Option<String>,
) -> Result<(), ArchiveError> {
    let options = OpenOptions {
        filename_encoding: encoding.map(str::to_owned),
        password,
    };
    let mut reader = open(Path::new(archive), &options)?;
    let entries = reader.list()?;
    println!("{} entries", entries.len());
    for entry in entries {
        let kind = if entry.is_dir { "d" } else { "f" };
        let packed = match entry.packed_size {
            Some(packed) => packed.to_string(),
            None => String::from("-"),
        };
        let encrypted = if entry.encrypted { " encrypted" } else { "" };
        let mtime = match entry.mtime {
            Some(seconds) => seconds.to_string(),
            None => String::from("-"),
        };
        println!(
            "{kind}\t{}\t{packed}\t{mtime}\t{}{encrypted}",
            entry.size, entry.path
        );
    }
    Ok(())
}

/// `ac-cli extract <archive> <dest>`.
fn extract_archive_cmd(
    archive: &str,
    dest: &str,
    overwrite: Overwrite,
    into_folder: IntoFolder,
    password: Option<String>,
    encoding: Option<&str>,
) -> Result<(), ArchiveError> {
    let options = OpenOptions {
        filename_encoding: encoding.map(str::to_owned),
        password: password.clone(),
    };
    let request = ExtractRequest {
        dest_dir: PathBuf::from(dest),
        entries: None,
        password,
        overwrite,
        into_folder,
        limits: Default::default(),
    };
    let cancel = AtomicBool::new(false);
    let sink = |_: Progress| {};
    let ctx = TaskCtx {
        cancel: &cancel,
        on_progress: &sink,
    };
    let report = extract_archive(Path::new(archive), &options, &request, &ctx)?;
    println!(
        "extracted {} files, {} bytes, skipped {}",
        report.extracted, report.bytes_written, report.skipped
    );
    for warning in &report.warnings {
        eprintln!("warning: {warning}");
    }
    Ok(())
}

/// `ac-cli create <dest> <inputs...>`.
fn create_archive(
    dest: &str,
    inputs: &[String],
    format: Option<FormatArg>,
    level: Level,
    password: Option<String>,
    encrypt_names: bool,
    solid: bool,
) -> Result<(), ArchiveError> {
    let dest_path = PathBuf::from(dest);
    let format = match format {
        Some(format) => FormatKind::from(format),
        None => infer_format(&dest_path)?,
    };
    let request = CreateRequest {
        inputs: inputs.iter().map(PathBuf::from).collect(),
        dest_path: dest_path.clone(),
        format,
        level,
        password,
        encrypt_names,
        solid,
    };
    let cancel = AtomicBool::new(false);
    let sink = |_: Progress| {};
    let ctx = TaskCtx {
        cancel: &cancel,
        on_progress: &sink,
    };
    let report = create(&request, &ctx)?;
    println!(
        "created {} ({:?}): {} entries ({} files, {} dirs), in={} out={} bytes",
        report.output_path.display(),
        format.as_str(),
        report.entries,
        report.files,
        report.dirs,
        report.bytes_in,
        report.bytes_out
    );
    for warning in &report.warnings {
        eprintln!("warning: {warning}");
    }
    Ok(())
}

/// Infer the container format from the destination extension.
fn infer_format(dest: &Path) -> Result<FormatKind, ArchiveError> {
    let name = dest
        .file_name()
        .map(|name| name.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        return Ok(FormatKind::TarGz);
    }
    if name.ends_with(".tar") {
        return Ok(FormatKind::Tar);
    }
    if name.ends_with(".gz") {
        return Ok(FormatKind::Gz);
    }
    if name.ends_with(".zip") {
        return Ok(FormatKind::Zip);
    }
    if name.ends_with(".7z") {
        return Ok(FormatKind::SevenZ);
    }
    Err(ArchiveError::UnsupportedFormat(format!(
        "cannot infer a format from {:?}; pass --format",
        dest.display().to_string()
    )))
}

/// `ac-cli bench [archive]` — real round-trip throughput.
fn bench(archive: Option<&str>, size_mib: u64) -> Result<(), ArchiveError> {
    match archive {
        Some(archive) => bench_extract(Path::new(archive)),
        None => bench_create(size_mib),
    }
}

fn bench_create(size_mib: u64) -> Result<(), ArchiveError> {
    let size_mib = size_mib.max(1);
    let dir = std::env::temp_dir().join(format!("ac-bench-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(ArchiveError::from)?;
    let input = dir.join("payload.bin");
    let payload = bench_payload(size_mib as usize * 1024 * 1024);
    std::fs::write(&input, &payload).map_err(ArchiveError::from)?;
    println!(
        "bench: synthetic payload {:.1} MiB",
        payload.len() as f64 / (1024.0 * 1024.0)
    );

    for level in [Level::Fast, Level::Normal, Level::Max] {
        let dest = dir.join(format!("payload-{}.tar.gz", level.gzip_level()));
        let request = CreateRequest {
            inputs: vec![input.clone()],
            dest_path: dest.clone(),
            format: FormatKind::TarGz,
            level,
            password: None,
            encrypt_names: false,
            solid: false,
        };
        let cancel = AtomicBool::new(false);
        let sink = |_: Progress| {};
        let ctx = TaskCtx {
            cancel: &cancel,
            on_progress: &sink,
        };
        let started = Instant::now();
        let report = create(&request, &ctx)?;
        let seconds = started.elapsed().as_secs_f64().max(1e-6);
        let mib_per_second = report.bytes_in as f64 / (1024.0 * 1024.0) / seconds;
        println!(
            "  create tar.gz level={:<6} {:>8.1} MiB/s  {} -> {} bytes ({:.1}%)",
            level_name(level),
            mib_per_second,
            report.bytes_in,
            report.bytes_out,
            report.bytes_out as f64 * 100.0 / report.bytes_in.max(1) as f64
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

fn bench_extract(archive: &Path) -> Result<(), ArchiveError> {
    let out = std::env::temp_dir().join(format!("ac-bench-out-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    let request = ExtractRequest {
        dest_dir: out.clone(),
        entries: None,
        password: None,
        overwrite: Overwrite::Overwrite,
        into_folder: IntoFolder::Never,
        limits: Default::default(),
    };
    let cancel = AtomicBool::new(false);
    let sink = |_: Progress| {};
    let ctx = TaskCtx {
        cancel: &cancel,
        on_progress: &sink,
    };
    let started = Instant::now();
    let report = extract_archive(archive, &OpenOptions::default(), &request, &ctx)?;
    let seconds = started.elapsed().as_secs_f64().max(1e-6);
    let mib_per_second = report.bytes_written as f64 / (1024.0 * 1024.0) / seconds;
    println!(
        "bench: extract {} -> {} files, {} bytes in {:.3}s = {:.1} MiB/s",
        archive.display(),
        report.extracted,
        report.bytes_written,
        seconds,
        mib_per_second
    );
    let _ = std::fs::remove_dir_all(&out);
    Ok(())
}

/// Deterministic, moderately compressible benchmark payload.
fn bench_payload(len: usize) -> Vec<u8> {
    const WORDS: [&str; 10] = [
        "archivekit",
        "tar",
        "gzip",
        "stream",
        "chunk",
        "benchmark",
        "header",
        "payload",
        "windows",
        "throughput",
    ];
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut out = String::with_capacity(len + 64);
    while out.len() < len {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        out.push_str(WORDS[(state % WORDS.len() as u64) as usize]);
        out.push(' ');
        if state.is_multiple_of(16) {
            out.push('\n');
        }
    }
    let mut bytes = out.into_bytes();
    bytes.truncate(len);
    bytes
}

fn level_name(level: Level) -> &'static str {
    match level {
        Level::Fast => "fast",
        Level::Normal => "normal",
        Level::Max => "max",
    }
}

fn main() {
    let cli = Cli::parse();
    if let Err(err) = run(cli) {
        eprintln!("error[{}]: {}", err.code(), err);
        std::process::exit(2);
    }
}

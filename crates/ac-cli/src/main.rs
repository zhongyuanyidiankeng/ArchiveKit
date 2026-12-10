//! ArchiveKit CLI skeleton.
//!
//! M0 wires the clap surface only: every subcommand returns
//! `ArchiveError::Internal("not implemented")` and the process exits with
//! code 2. No archive logic lives here yet.

use ac_engine::ArchiveError;
use clap::{Parser, Subcommand};

/// ArchiveKit command line interface.
#[derive(Debug, Parser)]
#[command(name = "ac-cli", version, about = "ArchiveKit CLI (M0 skeleton)")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

/// Subcommands planned for the engine milestones.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// List entries of an archive.
    List {
        /// Path to the archive file.
        archive: String,
    },
    /// Extract an archive into a destination directory.
    Extract {
        /// Path to the archive file.
        archive: String,
        /// Destination directory.
        dest: String,
    },
    /// Create an archive from files or directories.
    Create {
        /// Destination archive path.
        dest: String,
        /// Input files or directories.
        inputs: Vec<String>,
    },
    /// Run a throughput benchmark.
    Bench {
        /// Optional archive to benchmark against.
        archive: Option<String>,
    },
}

/// M0 的统一占位错误：所有子命令都还没实现。
fn not_implemented() -> ArchiveError {
    ArchiveError::Internal(String::from("not implemented"))
}

fn run(cli: Cli) -> Result<(), ArchiveError> {
    match cli.command {
        Command::List { .. }
        | Command::Extract { .. }
        | Command::Create { .. }
        | Command::Bench { .. } => Err(not_implemented()),
    }
}

fn main() {
    let cli = Cli::parse();
    if let Err(err) = run(cli) {
        eprintln!("error[{}]: {}", err.code(), err);
        std::process::exit(2);
    }
}

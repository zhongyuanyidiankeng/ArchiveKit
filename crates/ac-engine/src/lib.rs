//! ArchiveKit core engine.
//!
//! M0 only ships the error model and the version constant; format backends
//! (`detect`, `safe_path`, `limits`, `progress`, `formats/*`) land in M1+.

pub mod error;

pub use error::ArchiveError;

/// Engine crate version, injected from Cargo.toml at compile time.
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

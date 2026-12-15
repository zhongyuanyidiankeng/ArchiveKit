//! Manual ZIP-write harness for M2b acceptance (also used by
//! `scripts/verify-zip-write.ps1` to drive external readers such as WinRAR).
//!
//! Usage:
//!   cargo run -p ac-engine --example zip_write_sample -- <input> <out.zip> [fast|normal|max] [password]
//!
//! It exercises the public `ac_engine::create` API and prints the resulting
//! `CreateReport` so a human (or script) can compare it with the source tree.

use std::env;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use ac_engine::{create, CreateRequest, FormatKind, Level, Progress, TaskCtx};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let usage = "usage: zip_write_sample <input> <out.zip> [fast|normal|max] [password]";
    let input = PathBuf::from(args.next().ok_or(usage)?);
    let dest = PathBuf::from(args.next().ok_or(usage)?);
    let level = match args.next().as_deref() {
        None | Some("normal") => Level::Normal,
        Some("fast") => Level::Fast,
        Some("max") => Level::Max,
        Some(other) => return Err(format!("unknown level {other}; {usage}").into()),
    };
    let password = args.next().filter(|value| !value.is_empty());

    let cancel = AtomicBool::new(false);
    let on_progress = |sample: Progress| {
        if let Some(current) = sample.current {
            println!(
                "progress {}/{} {}",
                sample.bytes_done, sample.bytes_total, current
            );
        }
    };
    let ctx = TaskCtx {
        cancel: &cancel,
        on_progress: &on_progress,
    };
    let report = create(
        &CreateRequest {
            inputs: vec![input],
            dest_path: dest,
            format: FormatKind::Zip,
            level,
            password,
            encrypt_names: false,
            solid: false,
        },
        &ctx,
    )?;
    println!(
        "created {} entries={} files={} dirs={} bytes_in={} bytes_out={} warnings={}",
        report.output_path.display(),
        report.entries,
        report.files,
        report.dirs,
        report.bytes_in,
        report.bytes_out,
        report.warnings.len()
    );
    for warning in &report.warnings {
        println!("warning: {warning}");
    }
    Ok(())
}

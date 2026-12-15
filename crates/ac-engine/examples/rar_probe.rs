//! API probe for the locked `unrar` version (M4, AC-API rule).
//!
//! Run with: `cargo run -p ac-engine --example rar_probe`
//!
//! Prints what `unrar = 0.5.8` actually returns for the M4 fixtures, so the
//! implementation is not written from memory. Findings are mirrored into
//! `docs/HANDOFF.md`.

// `unrar_sys` 0.5.8 misses advapi32 on Windows MSVC. Cargo forwards ac-engine's
// build-script link flags to the lib, bins and integration tests, but NOT to
// examples of the same package, so the probe declares it again.
#[cfg(windows)]
#[link(name = "advapi32")]
extern "C" {}

#[cfg(feature = "rar-unrar")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::path::{Path, PathBuf};

    use unrar::error::{Code, UnrarError, When};
    use unrar::Archive;

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/rar")
            .join(name)
    }

    fn open_listing(path: &Path, password: Option<&str>) {
        let result = match password {
            Some(pw) => Archive::with_password(path, pw).open_for_listing(),
            None => Archive::new(path).open_for_listing(),
        };
        match result {
            Ok(mut archive) => {
                println!(
                    "  opened: encrypted_headers={} solid={} locked={}",
                    archive.has_encrypted_headers(),
                    archive.is_solid(),
                    archive.is_locked()
                );
                for item in archive.by_ref() {
                    match item {
                        Ok(header) => println!(
                            "  entry {:?} dir={} enc={} size={} time=0x{:08x} method=0x{:x} crc=0x{:08x} attr=0x{:x}",
                            header.filename,
                            header.is_directory(),
                            header.is_encrypted(),
                            header.unpacked_size,
                            header.file_time,
                            header.method,
                            header.file_crc,
                            header.file_attr
                        ),
                        Err(err) => println!("  list error: {err:?} ({})", err),
                    }
                }
            }
            Err(err) => println!("  open error: {err:?} ({})", err),
        }
    }

    fn describe(err: &UnrarError) -> String {
        format!("{:?}@{:?} ({})", err.code, err.when, err)
    }

    let tmp = std::env::temp_dir().join(format!("ak-rar-probe-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp)?;

    for name in [
        "rar4.rar",
        "rar5.rar",
        "solid.rar",
        "encrypted.rar",
        "encrypted-content.rar",
    ] {
        println!("--- list {name} (no password)");
        open_listing(&fixture(name), None);
    }
    println!("--- list encrypted.rar (wrong password)");
    open_listing(&fixture("encrypted.rar"), Some("wrong"));
    println!("--- list encrypted.rar (right password)");
    open_listing(&fixture("encrypted.rar"), Some("archivekit-rar-pass"));

    // extract_to writes straight to the path we supply (never read()).
    println!("--- extract_to rar5.rar -> temp dir");
    let mut archive = Archive::new(&fixture("rar5.rar")).open_for_processing()?;
    let mut extracted = 0u64;
    while let Some(header) = archive.read_header()? {
        if header.entry().is_directory() {
            archive = header.skip()?;
            continue;
        }
        let name = header.entry().filename.clone();
        let target = tmp.join(&name);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        archive = header.extract_to(&target)?;
        extracted += std::fs::metadata(&target)?.len();
        println!(
            "  wrote {name:?} -> {} bytes",
            std::fs::metadata(&target)?.len()
        );
    }
    println!("  extracted total = {extracted} bytes");

    // Password / corruption error codes seen through the crate.
    println!("--- encrypted.rar list / extract error codes");
    {
        let mut archive = Archive::new(&fixture("encrypted.rar")).open_for_listing()?;
        if let Some(Err(err)) = archive.next() {
            println!("  list(no pw): {}", describe(&err));
            println!(
                "  matches MissingPassword@Read = {}",
                err.code == Code::MissingPassword && err.when == When::Read
            );
        }
        let mut archive =
            Archive::with_password(&fixture("encrypted.rar"), "wrong").open_for_listing()?;
        if let Some(Err(err)) = archive.next() {
            println!("  list(wrong pw): {}", describe(&err));
            println!(
                "  matches BadPassword@Read = {}",
                err.code == Code::BadPassword && err.when == When::Read
            );
        }
    }
    {
        let archive = Archive::new(&fixture("encrypted-content.rar")).open_for_processing()?;
        if let Some(header) = archive.read_header()? {
            match header.extract_to(tmp.join("ec-none.bin")) {
                Ok(_) => println!("  content-encrypted extract(no pw): unexpectedly ok"),
                Err(err) => println!("  content-encrypted extract(no pw): {}", describe(&err)),
            }
        }
        let archive = Archive::with_password(&fixture("encrypted-content.rar"), "wrong")
            .open_for_processing()?;
        if let Some(header) = archive.read_header()? {
            match header.extract_to(tmp.join("ec-wrong.bin")) {
                Ok(_) => println!("  content-encrypted extract(wrong pw): unexpectedly ok"),
                Err(err) => println!("  content-encrypted extract(wrong pw): {}", describe(&err)),
            }
        }
    }
    {
        let bytes = std::fs::read(fixture("rar5.rar"))?;
        let half = tmp.join("half.rar");
        std::fs::write(&half, &bytes[..bytes.len() / 2])?;
        let archive = Archive::new(&half).open_for_processing()?;
        if let Some(header) = archive.read_header()? {
            match header.extract_to(tmp.join("half.bin")) {
                Ok(_) => println!("  truncated extract: unexpectedly ok"),
                Err(err) => println!("  truncated extract: {}", describe(&err)),
            }
        }
    }

    let _ = std::fs::remove_dir_all(&tmp);
    println!("PROBE DONE");
    Ok(())
}

#[cfg(not(feature = "rar-unrar"))]
fn main() {
    eprintln!("rar_probe needs the default-on `rar-unrar` feature");
}

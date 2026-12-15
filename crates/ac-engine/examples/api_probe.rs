//! Throw-away API probe for the locked `zip` crate version (M2a, AC-API rule).
//!
//! Run with: `cargo run -p ac-engine --example api_probe`
//!
//! It compiles against the exact signatures the engine will call and prints what
//! the crate actually does, so the implementation is not written from memory.
//! Findings are mirrored into `docs/HANDOFF.md`.

use std::io::{Cursor, Read, Write};

use zip::result::ZipError;
use zip::unstable::write::FileOptionsExt;
use zip::write::SimpleFileOptions;
use zip::{AesMode, CompressionMethod, ZipArchive, ZipWriter};

fn build() -> zip::result::ZipResult<Vec<u8>> {
    let mut cursor = Cursor::new(Vec::<u8>::new());
    {
        let mut writer = ZipWriter::new(&mut cursor);
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        writer.start_file_with_options(stored.name(b"stored.txt"))?;
        writer.write_all(b"stored payload")?;

        let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        writer.start_file_with_options(deflated.name(b"deflated.txt"))?;
        writer.write_all(b"deflated payload deflated payload")?;

        // Raw GBK bytes for "zw.txt" (Chinese sample) with the UTF-8 flag cleared.
        let gbk: &[u8] = &[0xD6, 0xD0, 0xCE, 0xC4, b'.', b't', b'x', b't'];
        let raw_name = SimpleFileOptions::default().name(gbk);
        writer.start_file_with_options(raw_name)?;
        writer.write_all(b"gbk-named")?;

        let zipcrypto = SimpleFileOptions::default().with_deprecated_encryption(b"secret")?;
        writer.start_file_with_options(zipcrypto.name(b"zipcrypto.txt"))?;
        writer.write_all(b"zipcrypto payload")?;

        let aes = SimpleFileOptions::default().with_aes_encryption(AesMode::Aes256, "secret");
        writer.start_file_with_options(aes.name(b"aes.txt"))?;
        writer.write_all(b"aes payload")?;
    }
    let bytes = cursor.into_inner();
    Ok(bytes)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let bytes = build()?;
    println!("built archive: {} bytes", bytes.len());

    let mut archive = ZipArchive::new(Cursor::new(bytes))?;
    println!("len = {}", archive.len());

    for i in 0..archive.len() {
        let entry = archive.by_index_data(i)?;
        println!(
            "entry {i}: raw={:?} name={:?} enclosed={:?} dir={} size={} packed={} encrypted={}",
            entry.name_raw(),
            entry.name()?,
            entry.enclosed_name(),
            entry.is_dir(),
            entry.size(),
            entry.compressed_size(),
            entry.encrypted(),
        );
        // NOTE: `entry.flags()` exists but returns `zip::format::flags::ZipFileFlags`,
        // a type from the private `format` module that is not re-exported, so the
        // UTF-8 flag is read from the raw local header instead (see zip_read.rs).
        let (datepart, timepart): (u16, u16) = match entry.last_modified() {
            Some(dt) => dt.into(),
            None => (0, 0),
        };
        println!("  dos date={datepart:#06x} time={timepart:#06x}");
    }

    // Encrypted entry (ZipCrypto, index 3), no password -> UnsupportedArchive(PASSWORD_REQUIRED).
    match archive.by_index(3) {
        Err(ZipError::UnsupportedArchive(msg)) => {
            println!(
                "no password -> UnsupportedArchive({msg}) is_password_required={}",
                msg == ZipError::PASSWORD_REQUIRED
            );
        }
        other => println!("unexpected no-password result: {other:?}"),
    }

    // Wrong password: ZipCrypto check byte / AES verifier -> InvalidPassword.
    match archive.by_index_decrypt(3, b"wrong") {
        Err(err) => println!("zipcrypto wrong password -> {err:?}"),
        Ok(_) => println!("zipcrypto wrong password -> accepted (check byte collision)"),
    }

    // Find a wrong password that passes the 1-byte ZipCrypto check but fails CRC.
    let mut collision = None;
    for i in 0..4096u32 {
        let candidate = format!("bad{i}");
        if let Ok(mut file) = archive.by_index_decrypt(3, candidate.as_bytes()) {
            let mut sink = Vec::new();
            let read = file.read_to_end(&mut sink);
            println!("zipcrypto check-byte collision at {candidate}: read={read:?}");
            collision = Some(candidate);
            break;
        }
    }
    println!(
        "zipcrypto check-byte collision found = {}",
        collision.is_some()
    );

    // Correct password, ZipCrypto.
    {
        let mut file = archive.by_index_decrypt(3, b"secret")?;
        let mut zout = Vec::new();
        file.read_to_end(&mut zout)?;
        println!(
            "decrypted zipcrypto payload = {:?}",
            String::from_utf8_lossy(&zout)
        );
    }

    // Correct password, AES (index 4).
    {
        let mut file = archive.by_index_decrypt(4, b"secret")?;
        let mut out = Vec::new();
        file.read_to_end(&mut out)?;
        println!(
            "decrypted aes payload = {:?}",
            String::from_utf8_lossy(&out)
        );
    }

    Ok(())
}

//! Throw-away API probe for the locked `sevenz-rust2` version (M3, AC-API rule).
//!
//! Run with: `cargo run -p ac-engine --example sevenz_probe`
//!
//! Compiles against the exact signatures the engine will call and prints what the
//! crate actually does, so the M3 implementation is not written from memory.
//! Findings are mirrored into `docs/HANDOFF.md`.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use sevenz_rust2::encoder_options::{AesEncoderOptions, Lzma2Options};
use sevenz_rust2::{ArchiveEntry, ArchiveReader, ArchiveWriter, Password, SourceReader};

type AnyError = Box<dyn std::error::Error>;

fn temp_root() -> Result<PathBuf, AnyError> {
    let dir = std::env::temp_dir().join(format!("ak-7z-probe-{}", std::process::id()));
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn make_sources(dir: &Path) -> Result<(PathBuf, PathBuf, PathBuf), AnyError> {
    let a = dir.join("a.txt");
    let b = dir.join("b.bin");
    let big = dir.join("big.txt");

    let mut text = String::with_capacity(600_000);
    for i in 0..6_000u32 {
        text.push_str(&format!(
            "line {i:06}: the quick brown fox jumps over the lazy dog 0123456789\n"
        ));
    }
    fs::write(&a, &text)?;

    let mut bin = Vec::with_capacity(64 * 1024);
    let mut x = 0x1234_5678u32;
    for _ in 0..64 * 1024 {
        x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        bin.push((x >> 24) as u8);
    }
    fs::write(&b, &bin)?;

    // ~1.4 MiB of structured text for the LZMA2 level ladder.
    let mut ladder = String::with_capacity(1_500_000);
    let mut x = 0x9e37_79b9u32;
    for i in 0..24_000u32 {
        x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ladder.push_str(&format!(
            "record {i:06} status={} value={} payload={}\n",
            i % 13,
            (x >> 20) % 1000,
            if i % 5 == 0 {
                "the quick brown fox jumps over the lazy dog"
            } else {
                "alpha beta gamma delta"
            }
        ));
    }
    fs::write(&big, &ladder)?;

    Ok((a, b, big))
}

fn open_err(path: &Path, password: &str) -> String {
    match ArchiveReader::open(path, Password::from(password)) {
        Ok(_) => "Ok (opened)".to_string(),
        Err(err) => format!("{err:?}"),
    }
}

fn read_err(path: &Path, password: &str) -> String {
    let mut reader = match ArchiveReader::open(path, Password::from(password)) {
        Ok(reader) => reader,
        Err(err) => return format!("open failed: {err:?}"),
    };
    let result = reader.for_each_entries(|_entry, rd| {
        let mut sink = Vec::new();
        rd.read_to_end(&mut sink)?;
        Ok(true)
    });
    match result {
        Ok(()) => "Ok (decoded)".to_string(),
        Err(err) => format!("{err:?}"),
    }
}

fn main() -> Result<(), AnyError> {
    let root = temp_root()?;
    let (src_a, src_b, src_big) = make_sources(&root)?;

    // --- 1. non-solid create: push_archive_entry(entry, Option<R>) -----------
    let nonsolid = root.join("nonsolid.7z");
    {
        let mut writer = ArchiveWriter::create(&nonsolid)?;
        writer.set_content_methods(vec![Lzma2Options::from_level(5).into()]);
        writer.push_archive_entry(ArchiveEntry::new_directory("dir"), None::<File>)?;
        writer.push_archive_entry(
            ArchiveEntry::from_path(&src_a, "dir/a.txt".to_string()),
            Some(File::open(&src_a)?),
        )?;
        writer.push_archive_entry(
            ArchiveEntry::from_path(&src_b, "dir/b.bin".to_string()),
            Some(File::open(&src_b)?),
        )?;
        writer.finish()?;
    }
    println!("[1] nonsolid.7z = {} bytes", fs::metadata(&nonsolid)?.len());

    // --- 2. read back: archive() metadata + for_each_entries -----------------
    {
        let mut reader = ArchiveReader::open(&nonsolid, Password::empty())?;
        println!(
            "[2] list: is_solid={} files={} blocks={}",
            reader.archive().is_solid,
            reader.archive().files.len(),
            reader.archive().blocks.len()
        );
        for (i, f) in reader.archive().files.iter().enumerate() {
            println!(
                "    [{i}] name={:?} dir={} stream={} size={} packed={} encrypted={} crc={:#x} has_mtime={} nt={}",
                f.name,
                f.is_directory,
                f.has_stream,
                f.size,
                f.compressed_size,
                reader.archive().is_file_encrypted(i),
                f.crc,
                f.has_last_modified_date,
                u64::from(f.last_modified_date()),
            );
        }
        let mut seen: Vec<(String, usize, bool)> = Vec::new();
        reader.for_each_entries(|entry, rd| {
            let mut buf = Vec::new();
            rd.read_to_end(&mut buf)?;
            seen.push((entry.name.clone(), buf.len(), entry.is_directory));
            Ok(true)
        })?;
        println!("[2] for_each_entries saw {seen:?}");
    }

    // --- 3. solid create: push_archive_entries(entries, readers) -------------
    let solid = root.join("solid.7z");
    {
        let mut writer = ArchiveWriter::create(&solid)?;
        writer.set_content_methods(vec![Lzma2Options::from_level(5).into()]);
        let entries = vec![
            ArchiveEntry::new_directory("dir"),
            ArchiveEntry::from_path(&src_a, "dir/a.txt".to_string()),
            ArchiveEntry::from_path(&src_b, "dir/b.bin".to_string()),
        ];
        let mut readers: Vec<SourceReader<Box<dyn Read>>> = Vec::new();
        let empty: Box<dyn Read> = Box::new(std::io::empty());
        readers.push(SourceReader::new(empty));
        let fa: Box<dyn Read> = Box::new(File::open(&src_a)?);
        readers.push(SourceReader::new(fa));
        let fb: Box<dyn Read> = Box::new(File::open(&src_b)?);
        readers.push(SourceReader::new(fb));
        writer.push_archive_entries(entries, readers)?;
        writer.finish()?;
    }
    {
        let mut reader = ArchiveReader::open(&solid, Password::empty())?;
        println!(
            "[3] solid.7z = {} bytes; is_solid={} files={} blocks={}",
            fs::metadata(&solid)?.len(),
            reader.archive().is_solid,
            reader.archive().files.len(),
            reader.archive().blocks.len()
        );
        let mut total = 0usize;
        reader.for_each_entries(|entry, rd| {
            let mut buf = Vec::new();
            rd.read_to_end(&mut buf)?;
            total += buf.len();
            println!(
                "    solid entry {:?} dir={} bytes={}",
                entry.name,
                entry.is_directory,
                buf.len()
            );
            Ok(true)
        })?;
        println!("[3] solid decoded bytes = {total}");
    }

    // --- 4. LZMA2 preset ladder 1 / 5 / 9 ------------------------------------
    let mut ladder = Vec::new();
    for level in [1u32, 5, 9] {
        let path = root.join(format!("level{level}.7z"));
        {
            let mut writer = ArchiveWriter::create(&path)?;
            writer.set_content_methods(vec![Lzma2Options::from_level(level).into()]);
            writer.push_archive_entry(
                ArchiveEntry::from_path(&src_big, "big.txt".to_string()),
                Some(File::open(&src_big)?),
            )?;
            writer.finish()?;
        }
        let size = fs::metadata(&path)?.len();
        println!("[4] level {level}: {size} bytes");
        ladder.push(size);
    }
    println!(
        "[4] ladder strictly decreasing = {}",
        ladder[0] > ladder[1] && ladder[1] > ladder[2]
    );

    // --- 5. content-only encryption (plaintext header) -----------------------
    let enc_content = root.join("enc_content.7z");
    {
        let mut writer = ArchiveWriter::create(&enc_content)?;
        writer.set_encrypt_header(false);
        writer.set_content_methods(vec![
            AesEncoderOptions::new(Password::from("s3cret")).into(),
            Lzma2Options::from_level(5).into(),
        ]);
        writer.push_archive_entry(
            ArchiveEntry::from_path(&src_a, "a.txt".to_string()),
            Some(File::open(&src_a)?),
        )?;
        writer.finish()?;
    }
    {
        let probe = ArchiveReader::open(&enc_content, Password::empty())?;
        println!(
            "[5] content-only encrypted: list works without password; files={} encrypted_flag={} is_solid={}",
            probe.archive().files.len(),
            probe.archive().is_file_encrypted(0),
            probe.archive().is_solid
        );
    }
    println!("[5]   open(empty) = {}", open_err(&enc_content, ""));
    println!("[5]   open(wrong) = {}", open_err(&enc_content, "wrong"));
    println!("[5]   read(empty) = {}", read_err(&enc_content, ""));
    println!("[5]   read(wrong) = {}", read_err(&enc_content, "wrong"));
    println!("[5]   read(right) = {}", read_err(&enc_content, "s3cret"));

    // --- 6. header encryption (encrypt file names) ---------------------------
    let enc_header = root.join("enc_header.7z");
    {
        let mut writer = ArchiveWriter::create(&enc_header)?;
        writer.set_encrypt_header(true);
        writer.set_content_methods(vec![
            AesEncoderOptions::new(Password::from("s3cret")).into(),
            Lzma2Options::from_level(5).into(),
        ]);
        writer.push_archive_entry(
            ArchiveEntry::from_path(&src_a, "a.txt".to_string()),
            Some(File::open(&src_a)?),
        )?;
        writer.finish()?;
    }
    println!(
        "[6] header-encrypted: open(empty) = {}",
        open_err(&enc_header, "")
    );
    println!("[6]   open(wrong) = {}", open_err(&enc_header, "wrong"));
    println!("[6]   read(empty) = {}", read_err(&enc_header, ""));
    println!("[6]   read(wrong) = {}", read_err(&enc_header, "wrong"));
    println!("[6]   read(right) = {}", read_err(&enc_header, "s3cret"));

    // --- 7. corrupt / non-7z inputs ------------------------------------------
    let not7z = root.join("not7z.7z");
    fs::write(&not7z, b"this is definitely not a 7z archive")?;
    println!("[7] not-7z: open = {}", open_err(&not7z, ""));

    let bytes = fs::read(&nonsolid)?;
    let truncated = root.join("truncated.7z");
    fs::write(&truncated, &bytes[..20])?;
    println!("[7] truncated(20B): open = {}", open_err(&truncated, ""));

    let bad_header = root.join("bad_header.7z");
    let mut hb = bytes.clone();
    let last = hb.len() - 1;
    hb[last] ^= 0xff;
    fs::write(&bad_header, &hb)?;
    println!("[7] bad-header-tail: open = {}", open_err(&bad_header, ""));

    let bad_data = root.join("bad_data.7z");
    let mut db = bytes.clone();
    let mid = 40;
    db[mid] ^= 0xff;
    fs::write(&bad_data, &db)?;
    println!(
        "[7] bad-data(mid): open = {} / read = {}",
        open_err(&bad_data, ""),
        read_err(&bad_data, "")
    );

    // --- 8. empty archive edge: archive with zero entries --------------------
    let empty_archive = root.join("empty.7z");
    {
        let writer = ArchiveWriter::create(&empty_archive)?;
        writer.finish()?;
    }
    println!(
        "[8] empty archive = {} bytes; open = {}",
        fs::metadata(&empty_archive)?.len(),
        open_err(&empty_archive, "")
    );

    fs::remove_dir_all(&root)?;
    println!("PROBE DONE");
    Ok(())
}

//! M2a acceptance tests: ZIP list + extract.
//!
//! Fixtures are generated at test time (no binaries in git) with `zip` 9.9.0
//! itself, including ZipCrypto through the `unstable` write API and AES-256
//! through `with_aes_encryption`. The names/bytes mirror `scripts/make-fixtures.py`.

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use ac_engine::encoding::decode_cp437;
use ac_engine::limits::Limits;
use ac_engine::{
    open, ArchiveError, ExtractRequest, IntoFolder, OpenOptions, Overwrite, Progress, TaskCtx,
};
use zip::unstable::write::FileOptionsExt;
use zip::write::SimpleFileOptions;
use zip::{AesMode, CompressionMethod, ZipArchive, ZipWriter};

const GBK_ZHONG_WEN: &[u8] = &[0xD6, 0xD0, 0xCE, 0xC4, b'.', b't', b'x', b't'];

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let base = std::env::temp_dir();
        for index in 0..1_000u32 {
            let path = base.join(format!(
                "ac-engine-m2a-{tag}-{}-{index}",
                std::process::id()
            ));
            if !path.exists() {
                std::fs::create_dir_all(&path).expect("create temp dir");
                return Self { path };
            }
        }
        panic!("could not create a unique temp dir for {tag}");
    }

    fn join(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn ctx<'a>(cancel: &'a AtomicBool, sink: &'a (dyn Fn(Progress) + Sync)) -> TaskCtx<'a> {
    TaskCtx {
        cancel,
        on_progress: sink,
    }
}

fn noop(_: Progress) {}

#[test]
fn regression_duplicates_preserve_central_directory_order() {
    let tmp = TempDir::new("duplicate");
    let path = tmp.join("duplicates.zip");
    let mut writer = ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in [(b"one.txt", "first"), (b"two.txt", "second")] {
        writer.start_file_with_options(stored(name)).unwrap();
        writer.write_all(bytes.as_bytes()).unwrap();
    }
    let mut bytes = writer.finish().unwrap().into_inner();
    for i in 0..bytes.len() - 6 {
        if &bytes[i..i + 7] == b"two.txt" {
            bytes[i..i + 7].copy_from_slice(b"one.txt");
        }
    }
    std::fs::write(&path, &bytes).unwrap();
    let mut iter =
        zip::unstable::read::ZipIterable::try_new(std::io::Cursor::new(&bytes), Default::default())
            .unwrap();
    assert_eq!(iter.len(), 2);
    let mut body = std::io::Cursor::new(&bytes);
    for entry in iter.files().unwrap() {
        let mut data = String::new();
        entry
            .unwrap()
            .with_reader(&mut body, zip::ZipReadOptions::new().password(None))
            .unwrap()
            .read_to_string(&mut data)
            .unwrap();
        assert!(!data.is_empty());
    }
    let mut reader = open(&path, &OpenOptions::default()).unwrap();
    let entries = reader.list().unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].path, entries[1].path);
    for policy in [Overwrite::Rename, Overwrite::Skip, Overwrite::Overwrite] {
        let dest = tmp.join(&format!("{policy:?}"));
        let mut req = request(&dest);
        req.overwrite = policy;
        let report = reader
            .extract(&req, &ctx(&AtomicBool::new(false), &noop))
            .unwrap();
        let first = if policy == Overwrite::Overwrite {
            "second"
        } else {
            "first"
        };
        assert_eq!(
            std::fs::read_to_string(dest.join("one.txt")).unwrap(),
            first
        );
        assert_eq!(
            report.skipped,
            if policy == Overwrite::Skip { 1 } else { 0 }
        );
        if policy == Overwrite::Rename {
            assert_eq!(std::fs::read(dest.join("one (1).txt")).unwrap(), b"second");
        }
    }
}

#[test]
fn regression_cancelled_overwrite_preserves_previous_file() {
    let tmp = TempDir::new("cancel-overwrite");
    let path = tmp.join("cancel.zip");
    let mut writer = ZipWriter::new(File::create(&path).unwrap());
    writer.start_file_with_options(stored(b"data.bin")).unwrap();
    writer.write_all(&vec![0; 600_000]).unwrap();
    drop(writer.finish().unwrap());
    let dest = tmp.join("out");
    std::fs::create_dir_all(&dest).unwrap();
    std::fs::write(dest.join("data.bin"), b"keep").unwrap();
    let mut req = request(&dest);
    req.overwrite = Overwrite::Overwrite;
    let mut reader = open(&path, &OpenOptions::default()).unwrap();
    let flag = AtomicBool::new(false);
    let result = reader.extract(
        &req,
        &ctx(&flag, &|_| {
            flag.store(true, std::sync::atomic::Ordering::Relaxed)
        }),
    );
    assert!(matches!(result, Err(ArchiveError::Cancelled)));
    assert_eq!(std::fs::read(dest.join("data.bin")).unwrap(), b"keep");
    assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 1);
}

fn request(dest: &Path) -> ExtractRequest {
    ExtractRequest {
        dest_dir: dest.to_path_buf(),
        entries: None,
        password: None,
        overwrite: Overwrite::Rename,
        into_folder: IntoFolder::Never,
        limits: Limits {
            disk_reserve: 0,
            ..Limits::default()
        },
    }
}

fn stored<'n>(name: &'n [u8]) -> zip::write::FileOptions<'static, 'n, ()> {
    SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .name(name)
}

fn plain_bytes() -> Vec<u8> {
    let mut buffer = std::io::Cursor::new(Vec::new());
    {
        let mut writer = ZipWriter::new(&mut buffer);
        writer
            .start_file_with_options(stored(b"hello.txt"))
            .expect("stored entry");
        writer.write_all(b"hello world").expect("write body");
        writer
            .start_file_with_options(
                SimpleFileOptions::default()
                    .compression_method(CompressionMethod::Deflated)
                    .name(b"dir/nested.bin"),
            )
            .expect("deflated entry");
        writer.write_all(&vec![b'a'; 10_000]).expect("write body");
        writer
            .start_file_with_options(stored(b"empty/"))
            .expect("dir entry");
        writer.finish().expect("finish zip");
    }
    buffer.into_inner()
}

fn build_plain(dir: &Path) -> PathBuf {
    let path = dir.join("plain.zip");
    std::fs::write(&path, plain_bytes()).expect("write plain.zip");
    path
}

fn build_gbk(dir: &Path) -> PathBuf {
    let path = dir.join("gbk-name.zip");
    let file = File::create(&path).expect("create gbk-name.zip");
    let mut writer = ZipWriter::new(file);
    writer
        .start_file_with_options(stored(GBK_ZHONG_WEN))
        .expect("gbk entry");
    writer.write_all(b"gbk payload").expect("write body");
    writer.finish().expect("finish");
    path
}

fn build_utf8(dir: &Path) -> PathBuf {
    let path = dir.join("utf8-name.zip");
    let file = File::create(&path).expect("create utf8-name.zip");
    let mut writer = ZipWriter::new(file);
    let name = "\u{4e2d}\u{6587}.txt".as_bytes().to_vec();
    writer
        .start_file_with_options(stored(&name))
        .expect("utf8 entry");
    writer.write_all(b"utf8 payload").expect("write body");
    writer.finish().expect("finish");
    path
}

fn build_cp437(dir: &Path) -> PathBuf {
    let path = dir.join("cp437-name.zip");
    let file = File::create(&path).expect("create cp437-name.zip");
    let mut writer = ZipWriter::new(file);
    writer
        .start_file_with_options(stored(b"caf\x82.txt"))
        .expect("cp437 entry");
    writer.write_all(b"cp437 payload").expect("write body");
    writer.finish().expect("finish");
    path
}

fn build_zipcrypto(dir: &Path) -> PathBuf {
    let path = dir.join("zipcrypto.zip");
    let file = File::create(&path).expect("create zipcrypto.zip");
    let mut writer = ZipWriter::new(file);
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .with_deprecated_encryption(b"secret")
        .expect("zipcrypto options");
    writer
        .start_file_with_options(options.name(b"secret.txt"))
        .expect("zipcrypto entry");
    writer.write_all(b"zipcrypto payload").expect("write body");
    writer.finish().expect("finish");
    path
}

fn build_aes256(dir: &Path) -> PathBuf {
    let path = dir.join("aes256.zip");
    let file = File::create(&path).expect("create aes256.zip");
    let mut writer = ZipWriter::new(file);
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .with_aes_encryption(AesMode::Aes256, "secret");
    writer
        .start_file_with_options(options.name(b"aes.txt"))
        .expect("aes entry");
    writer.write_all(b"aes payload").expect("write body");
    writer.finish().expect("finish");
    path
}

fn build_traversal(dir: &Path) -> PathBuf {
    let path = dir.join("entry-traversal.zip");
    let file = File::create(&path).expect("create entry-traversal.zip");
    let mut writer = ZipWriter::new(file);
    writer
        .start_file_with_options(stored(b"../../evil.txt"))
        .expect("traversal entry");
    writer.write_all(b"evil payload").expect("write body");
    writer.finish().expect("finish");
    path
}

fn build_corrupt_header(dir: &Path) -> PathBuf {
    let path = dir.join("corrupt-header.zip");
    let mut bytes = plain_bytes();
    let eocd = b"PK\x05\x06";
    let position = bytes
        .windows(eocd.len())
        .rposition(|window| window == eocd)
        .expect("EOCD present");
    bytes[position..position + 4].copy_from_slice(b"XXXX");
    std::fs::write(&path, bytes).expect("write corrupt-header.zip");
    path
}

fn build_truncated(dir: &Path) -> PathBuf {
    let path = dir.join("truncated.zip");
    let mut bytes = plain_bytes();
    bytes.truncate(bytes.len() / 3);
    std::fs::write(&path, bytes).expect("write truncated.zip");
    path
}

/// All fixtures, in the same order as `scripts/make-fixtures.py`.
fn build_all(dir: &Path) -> Vec<PathBuf> {
    vec![
        build_plain(dir),
        build_gbk(dir),
        build_utf8(dir),
        build_cp437(dir),
        build_zipcrypto(dir),
        build_aes256(dir),
        build_traversal(dir),
        build_corrupt_header(dir),
        build_truncated(dir),
    ]
}

fn list_names(path: &Path) -> Vec<String> {
    let mut reader = open(path, &OpenOptions::default()).expect("open archive");
    reader
        .list()
        .expect("list archive")
        .into_iter()
        .map(|entry| entry.path)
        .collect()
}

#[test]
fn every_fixture_lists_without_panicking() {
    let dir = TempDir::new("list-all");
    let mut checked = 0u32;
    for path in build_all(&dir.path) {
        let opened = open(&path, &OpenOptions::default());
        match opened {
            Ok(mut reader) => match reader.list() {
                Ok(entries) => {
                    checked += 1;
                    let _ = entries.len();
                }
                Err(err) => {
                    assert!(
                        matches!(err, ArchiveError::Corrupt(_)),
                        "{}: unexpected list error {err:?}",
                        path.display()
                    );
                }
            },
            Err(err) => {
                assert!(
                    matches!(err, ArchiveError::Corrupt(_)),
                    "{}: unexpected open error {err:?}",
                    path.display()
                );
            }
        }
    }
    // plain, gbk, utf8, cp437, zipcrypto, aes256, traversal = 7 listable fixtures.
    assert_eq!(checked, 7);
}

#[test]
fn corrupt_and_truncated_archives_report_corrupt() {
    let dir = TempDir::new("corrupt");
    for path in [build_corrupt_header(&dir.path), build_truncated(&dir.path)] {
        match open(&path, &OpenOptions::default()) {
            Err(ArchiveError::Corrupt(message)) => assert!(!message.is_empty()),
            Err(other) => panic!("{}: expected Corrupt, got {other:?}", path.display()),
            Ok(mut reader) => match reader.list() {
                Err(ArchiveError::Corrupt(_)) => {}
                other => panic!(
                    "{}: expected Corrupt from list, got {other:?}",
                    path.display()
                ),
            },
        }
    }
}

#[test]
fn plain_entries_have_name_size_dir_and_mtime() {
    let dir = TempDir::new("plain-list");
    let path = build_plain(&dir.path);
    let mut reader = open(&path, &OpenOptions::default()).expect("open");
    let entries = reader.list().expect("list");
    assert_eq!(entries.len(), 3);
    let hello = &entries[0];
    assert_eq!(hello.path, "hello.txt");
    assert_eq!(hello.size, 11);
    assert_eq!(hello.packed_size, Some(11));
    assert!(!hello.is_dir);
    assert!(!hello.encrypted);
    assert!(hello.mtime.is_some(), "DOS mtime must map to Unix seconds");
    assert!(entries[1].path == "dir/nested.bin");
    assert!(!entries[1].path.contains('\\'));
    assert!(entries[2].is_dir);
    assert_eq!(entries[2].path, "empty/");
}

#[test]
fn gbk_name_without_utf8_flag_falls_back_to_gbk() {
    let dir = TempDir::new("gbk");
    let path = build_gbk(&dir.path);
    assert_eq!(list_names(&path), vec!["\u{4e2d}\u{6587}.txt"]);
}

#[test]
fn utf8_flag_names_are_decoded_as_utf8() {
    let dir = TempDir::new("utf8");
    let path = build_utf8(&dir.path);
    assert_eq!(list_names(&path), vec!["\u{4e2d}\u{6587}.txt"]);
}

#[test]
fn non_utf8_non_gbk_names_fall_back_to_cp437() {
    let dir = TempDir::new("cp437");
    let path = build_cp437(&dir.path);
    assert_eq!(list_names(&path), vec!["caf\u{e9}.txt"]);
}

#[test]
fn filename_encoding_override_forces_a_single_codec() {
    let dir = TempDir::new("override");
    let gbk = build_gbk(&dir.path);
    let opts = OpenOptions {
        filename_encoding: Some(String::from("cp437")),
        password: None,
    };
    let mut reader = open(&gbk, &opts).expect("open gbk with cp437 override");
    let entries = reader.list().expect("list");
    let expected = format!("{}.txt", decode_cp437(&GBK_ZHONG_WEN[..4]));
    assert_eq!(entries[0].path, expected);
    assert_ne!(entries[0].path, "\u{4e2d}\u{6587}.txt");

    let cp437_fixture = build_cp437(&dir.path);
    let opts = OpenOptions {
        filename_encoding: Some(String::from("gbk")),
        password: None,
    };
    let mut reader = open(&cp437_fixture, &opts).expect("open cp437 with gbk override");
    let entries = reader.list().expect("list");
    assert!(
        entries[0].path.contains('\u{FFFD}'),
        "invalid GBK must be replaced, got {:?}",
        entries[0].path
    );
}

#[test]
fn unknown_encoding_label_is_rejected() {
    let dir = TempDir::new("bad-label");
    let path = build_plain(&dir.path);
    let opts = OpenOptions {
        filename_encoding: Some(String::from("no-such-encoding")),
        password: None,
    };
    match open(&path, &opts) {
        Err(ArchiveError::UnsupportedMethod(message)) => {
            assert!(message.contains("no-such-encoding"))
        }
        Err(other) => panic!("expected UnsupportedMethod, got {other:?}"),
        Ok(_) => panic!("expected UnsupportedMethod, got a reader"),
    }
}

#[test]
fn non_zip_input_is_unsupported_format() {
    let dir = TempDir::new("not-zip");
    let path = dir.join("notes.txt");
    std::fs::write(&path, b"just text").expect("write text");
    match open(&path, &OpenOptions::default()) {
        Err(ArchiveError::UnsupportedFormat(_)) => {}
        Err(other) => panic!("expected UnsupportedFormat, got {other:?}"),
        Ok(_) => panic!("expected UnsupportedFormat, got a reader"),
    }
}

#[test]
fn extract_writes_files_dirs_and_reports_bytes() {
    let dir = TempDir::new("extract-plain");
    let path = build_plain(&dir.path);
    let dest = dir.join("out");
    let mut reader = open(&path, &OpenOptions::default()).expect("open");
    let cancel = AtomicBool::new(false);
    let report = reader
        .extract(&request(&dest), &ctx(&cancel, &noop))
        .expect("extract");

    assert_eq!(report.extracted, 2);
    assert_eq!(report.skipped, 0);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    assert_eq!(
        report.bytes_written,
        11 + 10_000,
        "bytes_written must count real output"
    );
    assert_eq!(
        std::fs::read_to_string(dest.join("hello.txt")).expect("read hello"),
        "hello world"
    );
    let nested = std::fs::read(dest.join("dir/nested.bin")).expect("read nested");
    assert_eq!(nested.len(), 10_000);
    assert!(dest.join("empty").is_dir());
}

#[test]
fn extraction_can_filter_entries() {
    let dir = TempDir::new("filter");
    let path = build_plain(&dir.path);
    let dest = dir.join("out");
    let mut reader = open(&path, &OpenOptions::default()).expect("open");
    let mut req = request(&dest);
    req.entries = Some(vec![String::from("dir")]);
    let cancel = AtomicBool::new(false);
    let report = reader.extract(&req, &ctx(&cancel, &noop)).expect("extract");
    assert_eq!(report.extracted, 1);
    assert!(dest.join("dir/nested.bin").exists());
    assert!(!dest.join("hello.txt").exists());
}

#[test]
fn traversal_entry_is_skipped_with_warning() {
    let dir = TempDir::new("traversal");
    let path = build_traversal(&dir.path);
    let dest = dir.join("out");
    let mut reader = open(&path, &OpenOptions::default()).expect("open");
    let cancel = AtomicBool::new(false);
    let report = reader
        .extract(&request(&dest), &ctx(&cancel, &noop))
        .expect("extract must not fail on a skipped entry");
    assert_eq!(report.extracted, 0);
    assert_eq!(report.skipped, 1);
    assert_eq!(report.warnings.len(), 1);
    assert!(
        report.warnings[0].contains(".."),
        "warning must name the offending path: {:?}",
        report.warnings
    );
    assert!(!dir.join("evil.txt").exists());
    assert!(!dir
        .path
        .parent()
        .expect("temp parent")
        .join("evil.txt")
        .exists());
    assert!(!dest.join("evil.txt").exists());
}

#[test]
fn encrypted_zip_without_password_requires_one() {
    let dir = TempDir::new("no-password");
    let path = build_zipcrypto(&dir.path);
    let dest = dir.join("out");
    let mut reader = open(&path, &OpenOptions::default()).expect("open");
    let cancel = AtomicBool::new(false);
    match reader.extract(&request(&dest), &ctx(&cancel, &noop)) {
        Err(ArchiveError::PasswordRequired) => {}
        other => panic!("expected PasswordRequired, got {other:?}"),
    }
    assert!(
        !dest.join("secret.txt").exists(),
        "partial file must be removed"
    );
}

#[test]
fn zipcrypto_wrong_password_is_wrong_password() {
    let dir = TempDir::new("zipcrypto-wrong");
    let path = build_zipcrypto(&dir.path);
    let dest = dir.join("out");
    let mut reader = open(&path, &OpenOptions::default()).expect("open");
    let mut req = request(&dest);
    req.password = Some(String::from("wrong"));
    let cancel = AtomicBool::new(false);
    match reader.extract(&req, &ctx(&cancel, &noop)) {
        Err(ArchiveError::WrongPassword) => {}
        other => panic!("expected WrongPassword, got {other:?}"),
    }
    assert!(
        !dest.join("secret.txt").exists(),
        "a wrong password must not leave a partial file behind"
    );
}

#[test]
fn zipcrypto_checksum_failure_is_wrong_password_not_corrupt() {
    // The 1-byte ZipCrypto header accepts 1 in 256 wrong passwords. Find such a
    // password with the zip crate itself, then require the engine to report
    // WrongPassword from the CRC/decoder failure, not Corrupt (§5.4).
    let dir = TempDir::new("zipcrypto-crc");
    let path = build_zipcrypto(&dir.path);
    let mut collision: Option<String> = None;
    {
        let file = File::open(&path).expect("open fixture");
        let mut archive = ZipArchive::new(file).expect("zip fixture");
        for index in 0..4096u32 {
            let candidate = format!("bad{index}");
            if let Ok(mut entry) = archive.by_index_decrypt(0, candidate.as_bytes()) {
                let mut sink = Vec::new();
                let read = entry.read_to_end(&mut sink);
                assert!(read.is_err(), "a wrong password must not decode cleanly");
                collision = Some(candidate);
                break;
            }
        }
    }
    let collision = collision.expect("expected at least one 1-byte header collision");

    let dest = dir.join("out");
    let mut reader = open(&path, &OpenOptions::default()).expect("open engine reader");
    let mut req = request(&dest);
    req.password = Some(collision.clone());
    let cancel = AtomicBool::new(false);
    match reader.extract(&req, &ctx(&cancel, &noop)) {
        Err(ArchiveError::WrongPassword) => {}
        other => panic!(
            "password {collision:?} passed the header but must fail CRC as WrongPassword, got {other:?}"
        ),
    }
}

#[test]
fn zipcrypto_correct_password_extracts() {
    let dir = TempDir::new("zipcrypto-good");
    let path = build_zipcrypto(&dir.path);
    let dest = dir.join("out");
    let mut reader = open(&path, &OpenOptions::default()).expect("open");
    let mut req = request(&dest);
    req.password = Some(String::from("secret"));
    let cancel = AtomicBool::new(false);
    let report = reader.extract(&req, &ctx(&cancel, &noop)).expect("extract");
    assert_eq!(report.extracted, 1);
    assert_eq!(
        std::fs::read_to_string(dest.join("secret.txt")).expect("read"),
        "zipcrypto payload"
    );
}

#[test]
fn aes256_password_paths() {
    let dir = TempDir::new("aes");
    let path = build_aes256(&dir.path);
    let dest = dir.join("out");
    let mut reader = open(&path, &OpenOptions::default()).expect("open");
    let cancel = AtomicBool::new(false);
    match reader.extract(&request(&dest), &ctx(&cancel, &noop)) {
        Err(ArchiveError::PasswordRequired) => {}
        other => panic!("expected PasswordRequired, got {other:?}"),
    }

    let mut req = request(&dest);
    req.password = Some(String::from("wrong"));
    match reader.extract(&req, &ctx(&cancel, &noop)) {
        Err(ArchiveError::WrongPassword) => {}
        other => panic!("expected WrongPassword, got {other:?}"),
    }
    assert!(
        !dest.join("aes.txt").exists(),
        "a wrong password must not leave a partial file behind"
    );

    let mut req = request(&dest);
    req.password = Some(String::from("secret"));
    let report = reader.extract(&req, &ctx(&cancel, &noop)).expect("extract");
    assert_eq!(report.extracted, 1);
    assert_eq!(
        std::fs::read_to_string(dest.join("aes.txt")).expect("read"),
        "aes payload"
    );
}

#[test]
fn overwrite_skip_and_rename() {
    let dir = TempDir::new("overwrite");
    let path = build_plain(&dir.path);
    let dest = dir.join("out");
    std::fs::create_dir_all(&dest).expect("dest");
    std::fs::write(dest.join("hello.txt"), b"existing").expect("seed file");

    let mut reader = open(&path, &OpenOptions::default()).expect("open");
    let cancel = AtomicBool::new(false);

    let mut req = request(&dest);
    req.overwrite = Overwrite::Skip;
    let report = reader.extract(&req, &ctx(&cancel, &noop)).expect("extract");
    assert_eq!(report.skipped, 1);
    assert_eq!(
        std::fs::read_to_string(dest.join("hello.txt")).expect("read"),
        "existing"
    );

    let mut req = request(&dest);
    req.overwrite = Overwrite::Rename;
    let report = reader.extract(&req, &ctx(&cancel, &noop)).expect("extract");
    assert_eq!(report.extracted, 2);
    assert_eq!(
        std::fs::read_to_string(dest.join("hello (1).txt")).expect("renamed"),
        "hello world"
    );

    let mut req = request(&dest);
    req.overwrite = Overwrite::Overwrite;
    let report = reader.extract(&req, &ctx(&cancel, &noop)).expect("extract");
    assert_eq!(report.extracted, 2);
    assert_eq!(
        std::fs::read_to_string(dest.join("hello.txt")).expect("overwritten"),
        "hello world"
    );
}

#[test]
fn cancel_before_extract_returns_cancelled() {
    let dir = TempDir::new("cancel");
    let path = build_plain(&dir.path);
    let dest = dir.join("out");
    let mut reader = open(&path, &OpenOptions::default()).expect("open");
    let cancel = AtomicBool::new(true);
    match reader.extract(&request(&dest), &ctx(&cancel, &noop)) {
        Err(ArchiveError::Cancelled) => {}
        other => panic!("expected Cancelled, got {other:?}"),
    }
}

#[test]
fn progress_callback_sees_final_sample() {
    let dir = TempDir::new("progress");
    let path = build_plain(&dir.path);
    let dest = dir.join("out");
    let mut reader = open(&path, &OpenOptions::default()).expect("open");
    let cancel = AtomicBool::new(false);
    let seen = std::sync::Mutex::new(Vec::new());
    let sink = |sample: Progress| {
        seen.lock().expect("lock").push(sample);
    };
    reader
        .extract(&request(&dest), &ctx(&cancel, &sink))
        .expect("extract");
    let samples = seen.into_inner().expect("into inner");
    let last = samples.last().expect("at least the final sample");
    assert_eq!(last.bytes_done, 10_011);
    assert_eq!(last.bytes_total, 10_011);
}

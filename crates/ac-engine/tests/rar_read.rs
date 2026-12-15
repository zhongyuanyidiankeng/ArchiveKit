//! M4 acceptance tests: RAR reading (metadata, extraction, encryption, safety,
//! corruption, limits, progress, cancellation).
//!
//! The four main fixtures under `tests/fixtures/rar/` were produced with WinRAR
//! 7.11 (`tests/fixtures/rar/README.md` documents the commands and expected
//! SHA-256 values). The path-traversal archives are written here byte-by-byte
//! as RAR4 `stored` files, because WinRAR refuses to create such names.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use ac_engine::limits::Limits;
use ac_engine::{
    create, extract_archive, open, ArchiveError, CreateRequest, ExtractReport, ExtractRequest,
    FormatKind, IntoFolder, Level, OpenOptions, Overwrite, Progress, TaskCtx,
};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/rar");
const PASSWORD: &str = "archivekit-rar-pass";

/// `(normalised path, size, sha256)` of every file in the main fixtures.
const EXPECTED: [(&str, u64, &str); 4] = [
    (
        "binary.bin",
        4096,
        "c8f5d0341d54d951a71b136e6e2afcb14d11ed8489a7ae126a8fee0df6ecf193",
    ),
    (
        "dir/note.txt",
        32,
        "9ec9a462e22b4a21ef95939243dd56cb186542f92639d045d7c9e94658f9dfe4",
    ),
    (
        "empty.txt",
        0,
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
    ),
    (
        "hello.txt",
        34,
        "e632c38ff8faa698f3fdb1941254abd075fdfc8467cc7e85290e2fe199c386a8",
    ),
];

fn fixture(name: &str) -> PathBuf {
    Path::new(FIXTURES).join(name)
}

fn unique_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ac-rarr-{}-{tag}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn run<T>(body: impl FnOnce(&TaskCtx<'_>) -> T) -> T {
    let cancel = AtomicBool::new(false);
    let sink = |_: Progress| {};
    let ctx = TaskCtx {
        cancel: &cancel,
        on_progress: &sink,
    };
    body(&ctx)
}

fn base_request(dest: &Path) -> ExtractRequest {
    ExtractRequest {
        dest_dir: dest.to_path_buf(),
        entries: None,
        password: None,
        overwrite: Overwrite::Overwrite,
        into_folder: IntoFolder::Never,
        limits: Limits {
            disk_reserve: 0,
            ..Limits::default()
        },
    }
}

fn extract_to(archive: &Path, req: &ExtractRequest) -> Result<ExtractReport, ArchiveError> {
    run(|ctx| extract_archive(archive, &OpenOptions::default(), req, ctx))
}

fn list(archive: &Path, opts: &OpenOptions) -> Result<Vec<ac_engine::Entry>, ArchiveError> {
    let mut reader = open(archive, opts)?;
    reader.list()
}

fn assert_file_matches(out: &Path, name: &str) {
    let (_, size, expected) = EXPECTED
        .iter()
        .find(|(candidate, _, _)| *candidate == name)
        .unwrap_or_else(|| panic!("{name} is not an expected fixture file"));
    let data = fs::read(out.join(name)).unwrap_or_else(|err| panic!("read {name}: {err}"));
    assert_eq!(data.len() as u64, *size, "{name} size");
    assert_eq!(hex(&sha256(&data)), *expected, "{name} sha256");
}

fn assert_expected_hashes(out: &Path) {
    for (name, _, _) in EXPECTED {
        assert_file_matches(out, name);
    }
    // No unexpected files may appear under the destination.
    let mut found = Vec::new();
    collect_files(out, out, &mut found);
    found.sort();
    let mut expected_names: Vec<String> = EXPECTED
        .iter()
        .map(|(name, _, _)| (*name).to_owned())
        .collect();
    expected_names.sort();
    assert_eq!(
        found,
        expected_names,
        "unexpected files under {}",
        out.display()
    );
}

fn collect_files(root: &Path, dir: &Path, found: &mut Vec<String>) {
    for item in fs::read_dir(dir).expect("read_dir") {
        let item = item.expect("dir entry");
        let path = item.path();
        if path.is_dir() {
            collect_files(root, &path, found);
        } else {
            let rel = path.strip_prefix(root).expect("strip prefix");
            found.push(
                rel.components()
                    .map(|part| part.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/"),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Listing
// ---------------------------------------------------------------------------

#[test]
fn rar5_lists_entries_with_sizes_dirs_and_mtime() {
    let entries = list(&fixture("rar5.rar"), &OpenOptions::default()).expect("list rar5");
    assert_eq!(entries.len(), 5, "entries = {entries:?}");

    for (name, size, _) in EXPECTED {
        let entry = entries
            .iter()
            .find(|entry| entry.path == name)
            .unwrap_or_else(|| panic!("missing {name}"));
        assert_eq!(entry.size, size);
        assert!(!entry.is_dir);
        assert!(!entry.encrypted);
        // unrar's FileHeader does not expose a per-entry packed size.
        assert_eq!(entry.packed_size, None);
        let mtime = entry.mtime.expect("mtime present");
        assert!(mtime > 946_684_800, "implausible mtime {mtime}");
        assert!(
            mtime < 4_102_444_800,
            "mtime must stay below 2100-01-01, got {mtime}"
        );
    }

    let dir = entries
        .iter()
        .find(|entry| entry.path == "dir")
        .expect("dir entry");
    assert!(dir.is_dir);
    assert_eq!(dir.size, 0);
}

#[test]
fn rar4_lists_backslash_names_without_directory_entry() {
    let entries = list(&fixture("rar4.rar"), &OpenOptions::default()).expect("list rar4");
    let mut paths: Vec<&str> = entries.iter().map(|entry| entry.path.as_str()).collect();
    paths.sort_unstable();
    assert_eq!(
        paths,
        ["binary.bin", "dir/note.txt", "empty.txt", "hello.txt"]
    );
    assert!(entries.iter().all(|entry| !entry.is_dir));

    let nested = entries
        .iter()
        .find(|entry| entry.path == "dir/note.txt")
        .expect("dir/note.txt");
    assert_eq!(nested.size, 32);
    assert!(nested.mtime.is_some());
}

#[test]
fn solid_archive_lists_and_extracts() {
    let entries = list(&fixture("solid.rar"), &OpenOptions::default()).expect("list solid");
    assert_eq!(entries.len(), 5);
    assert!(entries
        .iter()
        .any(|entry| entry.path == "dir" && entry.is_dir));

    let out = unique_dir("solid-extract");
    let report = extract_to(&fixture("solid.rar"), &base_request(&out)).expect("extract solid");
    assert_eq!(report.extracted, 4);
    assert_eq!(report.skipped, 0);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    assert_expected_hashes(&out);
}

// ---------------------------------------------------------------------------
// Extraction
// ---------------------------------------------------------------------------

#[test]
fn extracts_fixtures_with_expected_hashes() {
    for (name, tag) in [
        ("rar4.rar", "rar4"),
        ("rar5.rar", "rar5"),
        ("solid.rar", "solid"),
    ] {
        let out = unique_dir(tag);
        let report = extract_to(&fixture(name), &base_request(&out)).expect("extract fixture");
        assert_eq!(report.extracted, 4, "{name}");
        assert_eq!(report.bytes_written, 4162, "{name}");
        assert_eq!(report.skipped, 0, "{name}");
        assert!(report.warnings.is_empty(), "{name}: {:?}", report.warnings);
        assert!(
            out.join("dir").is_dir(),
            "{name}: directory entries must materialise"
        );
        assert_expected_hashes(&out);
    }
}

#[test]
fn entry_filter_extracts_only_selected_entries() {
    // Non-solid archive: the directory entry acts as a subtree prefix.
    let out = unique_dir("filter-rar5");
    let mut req = base_request(&out);
    req.entries = Some(vec![String::from("dir")]);
    let report = extract_to(&fixture("rar5.rar"), &req).expect("filtered extract");
    assert_eq!(report.extracted, 1);
    assert_file_matches(&out, "dir/note.txt");
    assert!(!out.join("binary.bin").exists());
    assert!(!out.join("hello.txt").exists());

    // Solid archive: skipping the entries before the selected one must still
    // let unrar decode the chosen entry correctly.
    let out = unique_dir("filter-solid");
    let mut req = base_request(&out);
    req.entries = Some(vec![String::from("binary.bin")]);
    let report = extract_to(&fixture("solid.rar"), &req).expect("solid filtered extract");
    assert_eq!(report.extracted, 1);
    assert_file_matches(&out, "binary.bin");
    assert!(!out.join("hello.txt").exists());
}

#[test]
fn existing_files_are_renamed_skipped_or_overwritten() {
    let out = unique_dir("overwrite");
    let archive = fixture("rar5.rar");
    extract_to(&archive, &base_request(&out)).expect("first extract");

    // `Rename` keeps the first copy and writes `hello (1).txt`.
    let mut req = base_request(&out);
    req.overwrite = Overwrite::Rename;
    extract_to(&archive, &req).expect("rename extract");
    assert!(
        out.join("hello (1).txt").is_file(),
        "{:?}",
        fs::read_dir(&out)
            .expect("read out")
            .filter_map(|item| item.ok())
            .map(|item| item.file_name().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
    );
    assert_file_matches(&out, "hello.txt");

    // `Skip` leaves the tree untouched and reports every existing file.
    let mut req = base_request(&out);
    req.overwrite = Overwrite::Skip;
    let report = extract_to(&archive, &req).expect("skip extract");
    assert_eq!(report.extracted, 0);
    assert_eq!(report.skipped, 4, "warnings: {:?}", report.warnings);

    // `Overwrite` replaces the clobbered file in place.
    fs::write(out.join("hello.txt"), b"clobbered").expect("clobber");
    let mut req = base_request(&out);
    req.overwrite = Overwrite::Overwrite;
    extract_to(&archive, &req).expect("overwrite extract");
    assert_file_matches(&out, "hello.txt");
}

#[test]
fn create_with_rar_format_is_unsupported() {
    let root = unique_dir("create-rar");
    let input = root.join("input.txt");
    fs::write(&input, b"data").expect("write input");
    let req = CreateRequest {
        inputs: vec![input],
        dest_path: root.join("out.rar"),
        format: FormatKind::Rar,
        level: Level::Normal,
        password: None,
        encrypt_names: false,
        solid: false,
    };
    let err = run(|ctx| create(&req, ctx)).expect_err("RAR creation is unsupported");
    assert_eq!(err.code(), "UnsupportedFormat");
    assert!(!root.join("out.rar").exists());
}

// ---------------------------------------------------------------------------
// Encryption
// ---------------------------------------------------------------------------

#[test]
fn encrypted_headers_require_the_right_password() {
    let archive = fixture("encrypted.rar");

    // Header-encrypted: even listing needs the password.
    let err = list(&archive, &OpenOptions::default()).expect_err("listing needs a password");
    assert_eq!(err.code(), "PasswordRequired");

    let wrong = OpenOptions {
        password: Some(String::from("not-the-password")),
        ..OpenOptions::default()
    };
    let err = list(&archive, &wrong).expect_err("wrong password must fail");
    assert_eq!(err.code(), "WrongPassword");

    let right = OpenOptions {
        password: Some(PASSWORD.to_owned()),
        ..OpenOptions::default()
    };
    let entries = list(&archive, &right).expect("list with password");
    assert_eq!(entries.len(), 5);
    let files: Vec<_> = entries.iter().filter(|entry| !entry.is_dir).collect();
    assert_eq!(files.len(), 4);
    assert!(
        files.iter().all(|entry| entry.encrypted),
        "files must be flagged encrypted: {files:?}"
    );

    // Extraction: missing / wrong / right password.
    let out = unique_dir("encrypted-none");
    let mut req = base_request(&out);
    let err = extract_to(&archive, &req).expect_err("no password");
    assert_eq!(err.code(), "PasswordRequired");

    let out = unique_dir("encrypted-wrong");
    req.dest_dir = out;
    req.password = Some(String::from("not-the-password"));
    let err = extract_to(&archive, &req).expect_err("wrong password");
    assert_eq!(err.code(), "WrongPassword");

    let out = unique_dir("encrypted-right");
    req.dest_dir = out.clone();
    req.password = Some(PASSWORD.to_owned());
    let report = extract_to(&archive, &req).expect("right password");
    assert_eq!(report.extracted, 4);
    assert_expected_hashes(&out);
}

#[test]
fn content_encrypted_archive_maps_password_errors() {
    let archive = fixture("encrypted-content.rar");

    // Content-only encryption: listing works without a password.
    let entries = list(&archive, &OpenOptions::default()).expect("list content-encrypted");
    assert_eq!(entries.len(), 5);
    assert!(entries
        .iter()
        .filter(|entry| !entry.is_dir)
        .all(|entry| entry.encrypted));

    let out = unique_dir("content-enc-none");
    let mut req = base_request(&out);
    let err = extract_to(&archive, &req).expect_err("no password");
    assert_eq!(err.code(), "PasswordRequired");

    let out = unique_dir("content-enc-wrong");
    req.dest_dir = out;
    req.password = Some(String::from("not-the-password"));
    let err = extract_to(&archive, &req).expect_err("wrong password");
    assert_eq!(err.code(), "WrongPassword");

    let out = unique_dir("content-enc-right");
    req.dest_dir = out.clone();
    req.password = Some(PASSWORD.to_owned());
    let report = extract_to(&archive, &req).expect("right password");
    assert_eq!(report.extracted, 4);
    assert_expected_hashes(&out);
}

// ---------------------------------------------------------------------------
// Adversarial RAR4 `stored` writer (test-only)
// ---------------------------------------------------------------------------

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// Build one RAR4 block: `HEAD_CRC(2) HEAD_TYPE(1) HEAD_FLAGS(2) HEAD_SIZE(2) body`.
fn rar4_block(header_type: u8, flags: u16, body: &[u8]) -> Vec<u8> {
    let head_size = u16::try_from(7 + body.len()).expect("header fits u16");
    let mut block = Vec::with_capacity(usize::from(head_size));
    block.extend_from_slice(&[0, 0]);
    block.push(header_type);
    block.extend_from_slice(&flags.to_le_bytes());
    block.extend_from_slice(&head_size.to_le_bytes());
    block.extend_from_slice(body);
    let crc = crc32(&block[2..]) as u16;
    block[..2].copy_from_slice(&crc.to_le_bytes());
    block
}

fn rar4_archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"Rar!\x1A\x07\x00");
    // MAIN_HEAD: flags 0 + six reserved bytes.
    out.extend_from_slice(&rar4_block(0x73, 0, &[0u8; 6]));
    for (name, data) in entries {
        let name_bytes = name.as_bytes();
        let size = u32::try_from(data.len()).expect("entry fits u32");
        let mut body = Vec::new();
        body.extend_from_slice(&size.to_le_bytes()); // PACK_SIZE
        body.extend_from_slice(&size.to_le_bytes()); // UNP_SIZE
        body.push(2); // HOST_OS = Win32
        body.extend_from_slice(&crc32(data).to_le_bytes()); // FILE_CRC
        body.extend_from_slice(&0x5c21_4000u32.to_le_bytes()); // FTIME (2026-01-01 08:00)
        body.push(29); // UNP_VER
        body.push(0x30); // METHOD = stored
        body.extend_from_slice(&u16::try_from(name_bytes.len()).expect("name").to_le_bytes());
        body.extend_from_slice(&0x20u32.to_le_bytes()); // ATTR = archive
        body.extend_from_slice(name_bytes);
        out.extend_from_slice(&rar4_block(0x74, 0x8000, &body));
        out.extend_from_slice(data);
    }
    out.extend_from_slice(&rar4_block(0x7B, 0x4000, &[]));
    out
}

#[test]
fn traversal_entries_are_skipped_with_warnings() {
    let root = unique_dir("traversal");
    let archive = root.join("evil.rar");
    let bytes = rar4_archive(&[
        ("..\\evil.txt", b"escaped"),
        ("\\rooted.txt", b"rooted"),
        ("dir\\..\\..\\up.txt", b"up"),
        ("good.txt", b"fine"),
    ]);
    fs::write(&archive, bytes).expect("write crafted rar");

    let listed = list(&archive, &OpenOptions::default()).expect("list crafted");
    let mut paths: Vec<&str> = listed.iter().map(|entry| entry.path.as_str()).collect();
    paths.sort_unstable();
    assert_eq!(
        paths,
        ["../evil.txt", "/rooted.txt", "dir/../../up.txt", "good.txt"]
    );

    let out = root.join("out");
    let report = extract_to(&archive, &base_request(&out)).expect("extract crafted");
    assert_eq!(report.skipped, 3, "warnings = {:?}", report.warnings);
    assert_eq!(report.warnings.len(), 3);
    assert_eq!(report.extracted, 1);
    assert_eq!(fs::read(out.join("good.txt")).expect("good"), b"fine");
    assert!(!out.join("evil.txt").exists());
    assert!(!out.join("rooted.txt").exists());
    assert!(
        !root.join("evil.txt").exists(),
        "escape must not touch the parent"
    );
    assert!(!root.join("up.txt").exists());
}

// ---------------------------------------------------------------------------
// Corruption, limits, progress, cancellation
// ---------------------------------------------------------------------------

#[test]
fn truncated_archive_maps_to_corrupt_without_panicking() {
    let root = unique_dir("truncated");
    let rar5 = fs::read(fixture("rar5.rar")).expect("read rar5");
    let rar4 = fs::read(fixture("rar4.rar")).expect("read rar4");

    // RAR4 marker present, header cut short: listing fails as corrupt.
    let tiny = root.join("tiny-rar4.rar");
    fs::write(&tiny, &rar4[..8]).expect("write tiny");
    let err = list(&tiny, &OpenOptions::default()).expect_err("truncated header");
    assert_eq!(err.code(), "Corrupt");

    // Cut inside the first payload: the header lists, extraction hits a CRC
    // error -> Corrupt, and the partial temp file is removed.
    let half = root.join("half-rar5.rar");
    fs::write(&half, &rar5[..rar5.len() / 2]).expect("write half");
    let out = root.join("out-half");
    let err = extract_to(&half, &base_request(&out)).expect_err("truncated payload");
    assert_eq!(err.code(), "Corrupt");
    assert!(!out.join("binary.bin").exists());

    // Bit flip inside the packed payload: header parses, CRC check fails.
    let corrupt = root.join("flipped.rar");
    let mut flipped = rar5;
    flipped[80] ^= 0xff;
    fs::write(&corrupt, &flipped).expect("write flipped");
    let out = root.join("out-flipped");
    let err = extract_to(&corrupt, &base_request(&out)).expect_err("corrupted payload");
    assert_eq!(err.code(), "Corrupt");
}

#[test]
fn entry_count_limit_is_enforced() {
    let out = unique_dir("limits");
    let mut req = base_request(&out);
    req.limits = Limits {
        max_entries: 2,
        disk_reserve: 0,
        ..Limits::default()
    };
    let err = extract_to(&fixture("rar5.rar"), &req).expect_err("entry limit");
    assert_eq!(err.code(), "LimitExceeded");
}

#[test]
fn progress_reaches_the_declared_total() {
    let out = unique_dir("progress");
    let cancel = AtomicBool::new(false);
    let samples = Mutex::new(Vec::new());
    {
        let sink = |sample: Progress| samples.lock().expect("lock").push(sample);
        let ctx = TaskCtx {
            cancel: &cancel,
            on_progress: &sink,
        };
        let report = extract_archive(
            &fixture("rar5.rar"),
            &OpenOptions::default(),
            &base_request(&out),
            &ctx,
        )
        .expect("extract with progress");
        assert_eq!(report.bytes_written, 4162);
    }
    let samples = samples.into_inner().expect("into inner");
    assert!(!samples.is_empty(), "progress must be reported");
    assert!(
        samples.iter().all(|sample| sample.bytes_total == 4162),
        "bytes_total must be the sum of declared sizes: {samples:?}"
    );
    assert!(
        samples.iter().any(|sample| sample.current.is_some()),
        "entries should be named in progress samples: {samples:?}"
    );
    let last = samples.last().expect("last sample");
    assert_eq!(last.bytes_done, 4162);
    assert_eq!(last.bytes_total, 4162);
}

#[test]
fn cancel_before_start_returns_cancelled_without_writing() {
    let out = unique_dir("cancel");
    let cancel = AtomicBool::new(true);
    let sink = |_: Progress| {};
    let ctx = TaskCtx {
        cancel: &cancel,
        on_progress: &sink,
    };
    let err = extract_archive(
        &fixture("rar5.rar"),
        &OpenOptions::default(),
        &base_request(&out),
        &ctx,
    )
    .expect_err("cancelled");
    assert_eq!(err.code(), "Cancelled");
    let leftovers: Vec<_> = fs::read_dir(&out).expect("read_dir").collect();
    assert!(
        leftovers.is_empty(),
        "no files may be written after cancellation"
    );
}

#[test]
fn cancel_mid_extraction_stops_between_entries() {
    let out = unique_dir("cancel-mid");
    let cancel = AtomicBool::new(false);
    let sink = |_: Progress| cancel.store(true, Ordering::Relaxed);
    let ctx = TaskCtx {
        cancel: &cancel,
        on_progress: &sink,
    };
    let err = extract_archive(
        &fixture("rar5.rar"),
        &OpenOptions::default(),
        &base_request(&out),
        &ctx,
    )
    .expect_err("cancelled after the first entry");
    assert_eq!(err.code(), "Cancelled");
    assert!(
        out.join("binary.bin").is_file(),
        "first entry already landed"
    );
    assert!(
        !out.join("hello.txt").exists(),
        "later entries must not run"
    );
}

// ---------------------------------------------------------------------------
// SHA-256 (test-only) - FIPS 180-4
// ---------------------------------------------------------------------------

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = data.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    let (chunks, _) = padded.as_chunks::<64>();
    for chunk in chunks {
        let mut w = [0u32; 64];
        let (words, _) = chunk.as_chunks::<4>();
        for (index, word) in words.iter().enumerate() {
            w[index] = u32::from_be_bytes(*word);
        }
        for index in 16..64 {
            let s0 = w[index - 15].rotate_right(7)
                ^ w[index - 15].rotate_right(18)
                ^ (w[index - 15] >> 3);
            let s1 = w[index - 2].rotate_right(17)
                ^ w[index - 2].rotate_right(19)
                ^ (w[index - 2] >> 10);
            w[index] = w[index - 16]
                .wrapping_add(s0)
                .wrapping_add(w[index - 7])
                .wrapping_add(s1);
        }
        let mut a = state;
        for index in 0..64 {
            let s1 = a[4].rotate_right(6) ^ a[4].rotate_right(11) ^ a[4].rotate_right(25);
            let ch = (a[4] & a[5]) ^ (!a[4] & a[6]);
            let temp1 = a[7]
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[index])
                .wrapping_add(w[index]);
            let s0 = a[0].rotate_right(2) ^ a[0].rotate_right(13) ^ a[0].rotate_right(22);
            let maj = (a[0] & a[1]) ^ (a[0] & a[2]) ^ (a[1] & a[2]);
            let temp2 = s0.wrapping_add(maj);
            a[7] = a[6];
            a[6] = a[5];
            a[5] = a[4];
            a[4] = a[3].wrapping_add(temp1);
            a[3] = a[2];
            a[2] = a[1];
            a[1] = a[0];
            a[0] = temp1.wrapping_add(temp2);
        }
        for (slot, value) in state.iter_mut().zip(a) {
            *slot = slot.wrapping_add(value);
        }
    }

    let mut out = [0u8; 32];
    for (index, word) in state.iter().enumerate() {
        out[index * 4..index * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

#[test]
fn sha256_matches_known_vectors() {
    assert_eq!(
        hex(&sha256(b"")),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        hex(&sha256(b"abc")),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

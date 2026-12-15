//! M2b acceptance tests: ZIP creation (round-trip, smart Stored, levels,
//! AES-256, UTF-8 name flag, progress, cancel).
//!
//! Every fixture is built at run time in the OS temp directory; no binary
//! archive is committed.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use ac_engine::limits::Limits;
use ac_engine::{
    create, open, ArchiveError, CreateReport, CreateRequest, ExtractRequest, FormatKind,
    IntoFolder, Level, OpenOptions, Overwrite, Progress, TaskCtx,
};

// ---------------------------------------------------------------------------
// fixtures / helpers
// ---------------------------------------------------------------------------

fn unique_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ac-zipw-{}-{tag}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn write_file(path: &Path, data: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent dir");
    }
    fs::write(path, data).expect("write fixture file");
}

/// Deterministic pseudo-random bytes (xorshift64*), incompressible enough for
/// a realistic Deflate ratio.
fn pseudo_random(seed: u64, len: usize) -> Vec<u8> {
    let mut state = seed | 1;
    let mut out = Vec::with_capacity(len + 8);
    while out.len() < len {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        out.extend_from_slice(&state.to_le_bytes());
    }
    out.truncate(len);
    out
}

/// Semi-structured text: compresses well, but levels 1/6/9 differ measurably.
fn sample_text(seed: u64, target_len: usize) -> Vec<u8> {
    const WORDS: [&str; 14] = [
        "archive",
        "kit",
        "zip",
        "deflate",
        "header",
        "entry",
        "central",
        "directory",
        "stream",
        "buffer",
        "windows",
        "unicode",
        "压缩",
        "归档",
    ];
    let mut state = seed | 1;
    let mut out = String::with_capacity(target_len + 32);
    while out.len() < target_len {
        let count = 3 + (next(&mut state) % 10) as usize;
        for index in 0..count {
            if index > 0 {
                out.push(' ');
            }
            out.push_str(WORDS[(next(&mut state) % WORDS.len() as u64) as usize]);
        }
        if next(&mut state).is_multiple_of(10) {
            out.push_str(&format!("  {}", next(&mut state) % 100_000));
        }
        out.push('\n');
    }
    out.into_bytes()
}

fn next(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

/// Recursive snapshot: file -> SHA-256, plus the set of directories (so empty
/// directories are compared too).
fn snapshot(root: &Path) -> (BTreeMap<String, [u8; 32]>, BTreeSet<String>) {
    fn walk(
        root: &Path,
        dir: &Path,
        files: &mut BTreeMap<String, [u8; 32]>,
        dirs: &mut BTreeSet<String>,
    ) {
        for item in fs::read_dir(dir).expect("read dir") {
            let item = item.expect("dir entry");
            let path = item.path();
            let rel = path
                .strip_prefix(root)
                .expect("strip prefix")
                .to_string_lossy()
                .replace('\\', "/");
            let file_type = item.file_type().expect("file type");
            if file_type.is_dir() {
                dirs.insert(rel);
                walk(root, &path, files, dirs);
            } else {
                let data = fs::read(&path).expect("read file");
                files.insert(rel, sha256(&data));
            }
        }
    }
    let mut files = BTreeMap::new();
    let mut dirs = BTreeSet::new();
    walk(root, root, &mut files, &mut dirs);
    (files, dirs)
}

struct CtxParts {
    cancel: AtomicBool,
    events: Mutex<Vec<Progress>>,
}

impl CtxParts {
    fn new() -> Self {
        Self {
            cancel: AtomicBool::new(false),
            events: Mutex::new(Vec::new()),
        }
    }

    /// Run `body` with a [`TaskCtx`] that records every progress sample.
    fn run<R>(&self, body: impl FnOnce(&TaskCtx<'_>) -> R) -> R {
        let sink = |progress: Progress| {
            self.events.lock().expect("progress lock").push(progress);
        };
        let ctx = TaskCtx {
            cancel: &self.cancel,
            on_progress: &sink,
        };
        body(&ctx)
    }
}

fn request(inputs: Vec<PathBuf>, dest: &Path) -> CreateRequest {
    CreateRequest {
        inputs,
        dest_path: dest.to_path_buf(),
        format: FormatKind::Zip,
        level: Level::Normal,
        password: None,
        encrypt_names: false,
        solid: true,
    }
}

/// Number of regular files anywhere below `dir` (0 when it does not exist).
fn count_files(dir: &Path) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .filter_map(|item| item.ok())
        .map(|item| {
            let path = item.path();
            if path.is_dir() {
                count_files(&path)
            } else {
                1
            }
        })
        .sum()
}

fn extract_all(archive: &Path, dest: &Path, password: Option<&str>) -> Result<(), ArchiveError> {
    let cancel = AtomicBool::new(false);
    let sink = |_: Progress| {};
    let ctx = TaskCtx {
        cancel: &cancel,
        on_progress: &sink,
    };
    let mut reader = open(archive, &OpenOptions::default())?;
    let report = reader.extract(
        &ExtractRequest {
            dest_dir: dest.to_path_buf(),
            entries: None,
            password: password.map(str::to_owned),
            overwrite: Overwrite::Overwrite,
            into_folder: IntoFolder::Never,
            limits: Limits {
                disk_reserve: 0,
                ..Limits::default()
            },
        },
        &ctx,
    )?;
    assert_eq!(
        report.warnings,
        Vec::<String>::new(),
        "no warnings expected"
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// round-trip: tree -> zip -> tree, SHA-256 per file
// ---------------------------------------------------------------------------

#[test]
fn roundtrip_directory_tree_matches_sha256() {
    let base = unique_dir("roundtrip");
    let src = base.join("tree");
    let big = pseudo_random(0xA11CE, 11 * 1024 * 1024 + 17); // > 10 MiB
    write_file(
        &src.join("中文目录/说明.txt"),
        "ArchiveKit 中文往返测试\n".as_bytes(),
    );
    write_file(
        &src.join("中文目录/深层/子层/子子层/深层文件.bin"),
        &pseudo_random(7, 64 * 1024),
    );
    write_file(&src.join("中文目录/深层/空目录/placeholder.txt"), b"");
    write_file(&src.join("readme.md"), b"# ArchiveKit\n");
    write_file(&src.join("big.bin"), &big);
    write_file(&src.join("photo.jpg"), &pseudo_random(9, 96 * 1024));
    fs::create_dir_all(src.join("中文目录/空目录")).expect("empty dir");
    // Remove the placeholder so `空目录` is a genuinely empty directory.
    fs::remove_file(src.join("中文目录/深层/空目录/placeholder.txt")).expect("remove placeholder");

    let archive = base.join("out/tree.zip");
    let parts = CtxParts::new();
    let report: CreateReport = parts
        .run(|ctx| create(&request(vec![src.clone()], &archive), ctx))
        .expect("create zip");
    assert!(archive.is_file(), "archive must exist");
    assert_eq!(report.output_path, archive);
    assert_eq!(report.files, 5, "files written: {report:?}");
    assert_eq!(report.dirs, 7, "dirs written: {report:?}");
    assert_eq!(report.entries, 12, "entries written: {report:?}");
    let expected_in = (big.len()
        + 64 * 1024
        + "ArchiveKit 中文往返测试\n".len()
        + "# ArchiveKit\n".len()
        + 96 * 1024) as u64;
    assert_eq!(report.bytes_in, expected_in);
    assert_eq!(
        report.bytes_out,
        fs::metadata(&archive).expect("meta").len()
    );
    assert!(report.bytes_out > 0);

    // Progress: final sample must account for every input byte.
    let events = parts.events.lock().expect("events");
    let last = events.last().expect("at least one progress sample");
    assert_eq!(last.bytes_done, expected_in, "final progress done");
    assert_eq!(last.bytes_total, expected_in, "final progress total");

    // Empty directory must be listed as a directory entry.
    let mut reader = open(&archive, &OpenOptions::default()).expect("open own zip");
    let entries = reader.list().expect("list own zip");
    assert!(entries
        .iter()
        .any(|entry| entry.is_dir && entry.path.trim_end_matches('/').ends_with("空目录")));
    let chinese = entries
        .iter()
        .find(|entry| entry.path.ends_with("说明.txt"))
        .expect("chinese entry listed");
    assert!(
        chinese.path.starts_with("tree/中文目录/"),
        "path: {}",
        chinese.path
    );

    // Round-trip and compare the whole tree.
    let dest = base.join("extracted");
    extract_all(&archive, &dest, None).expect("extract own zip");
    let (src_files, src_dirs) = snapshot(&src);
    let (dst_files, dst_dirs) = snapshot(&dest.join("tree"));
    assert_eq!(dst_files, src_files, "file hashes must match");
    assert_eq!(dst_dirs, src_dirs, "directory tree must match");
    assert_eq!(src_files.len(), 5);
    assert!(dst_dirs.contains("中文目录/空目录"), "empty dir preserved");
}

// ---------------------------------------------------------------------------
// smart Stored for already-compressed formats
// ---------------------------------------------------------------------------

#[test]
fn precompressed_extensions_are_stored() {
    let base = unique_dir("stored");
    let inputs_dir = base.join("in");
    let payload = pseudo_random(0xBEEF, 64 * 1024);
    let stored = [
        "photo.jpg",
        "logo.png",
        "clip.mp4",
        "app.apk",
        "doc.docx",
        "bundle.zip",
        "image.7z",
        "track.mp3",
        "sheet.xlsx",
        "deck.pptx",
        "lib.jar",
        "movie.mkv",
    ];
    let mut inputs = Vec::new();
    for name in stored {
        write_file(&inputs_dir.join(name), &payload);
        inputs.push(inputs_dir.join(name));
    }
    write_file(&inputs_dir.join("notes.txt"), &sample_text(11, 256 * 1024));
    inputs.push(inputs_dir.join("notes.txt"));

    let archive = base.join("stored.zip");
    CtxParts::new()
        .run(|ctx| create(&request(inputs, &archive), ctx))
        .expect("create zip");

    let file = fs::File::open(&archive).expect("open zip");
    let mut zip = zip::ZipArchive::new(std::io::BufReader::new(file)).expect("parse zip");
    for name in stored {
        let entry = zip.by_name(name).expect("entry exists");
        assert_eq!(
            entry.compression(),
            zip::CompressionMethod::Stored,
            "{name} must be Stored"
        );
        assert_eq!(
            entry.compressed_size(),
            entry.size(),
            "{name} packed == size"
        );
        assert_eq!(
            entry.compressed_size(),
            64 * 1024,
            "{name} not recompressed"
        );
    }
    let text = zip.by_name("notes.txt").expect("text entry");
    assert_eq!(text.compression(), zip::CompressionMethod::Deflated);
    assert!(
        text.compressed_size() * 2 < text.size(),
        "text entry should shrink a lot: {} vs {}",
        text.compressed_size(),
        text.size()
    );
}

// ---------------------------------------------------------------------------
// level -> Deflate 1 / 6 / 9, output strictly shrinking
// ---------------------------------------------------------------------------

#[test]
fn levels_1_6_9_shrink_output_monotonically() {
    let base = unique_dir("levels");
    let src = base.join("text");
    let data = sample_text(42, 3 * 1024 * 1024);
    write_file(&src.join("corpus.txt"), &data);

    let mut sizes = Vec::new();
    for (level, name) in [
        (Level::Fast, "fast"),
        (Level::Normal, "normal"),
        (Level::Max, "max"),
    ] {
        let archive = base.join(format!("{name}.zip"));
        let mut req = request(vec![src.clone()], &archive);
        req.level = level;
        CtxParts::new()
            .run(|ctx| create(&req, ctx))
            .expect("create zip");
        sizes.push(fs::metadata(&archive).expect("meta").len());
    }
    assert!(
        sizes[0] > sizes[1] && sizes[1] > sizes[2],
        "expected fast > normal > max, got {sizes:?}"
    );

    // Every entry must be Deflate and carry the requested level's effect.
    let file = fs::File::open(base.join("normal.zip")).expect("open");
    let mut zip = zip::ZipArchive::new(std::io::BufReader::new(file)).expect("parse");
    let entry = zip.by_name("text/corpus.txt").expect("entry");
    assert_eq!(entry.compression(), zip::CompressionMethod::Deflated);
}

// ---------------------------------------------------------------------------
// AES-256 write + WrongPassword
// ---------------------------------------------------------------------------

#[test]
fn aes256_roundtrip_and_wrong_password() {
    let base = unique_dir("aes");
    let src = base.join("secret");
    write_file(&src.join("机密.txt"), "top secret payload\n".as_bytes());
    write_file(&src.join("data.bin"), &pseudo_random(3, 32 * 1024));

    let archive = base.join("secret.zip");
    let mut req = request(vec![src.clone()], &archive);
    req.password = Some(String::from("s3cret"));
    CtxParts::new()
        .run(|ctx| create(&req, ctx))
        .expect("create encrypted zip");

    let mut reader = open(&archive, &OpenOptions::default()).expect("open aes zip");
    let entries = reader.list().expect("list aes zip");
    let files: Vec<_> = entries.iter().filter(|entry| !entry.is_dir).collect();
    assert_eq!(files.len(), 2);
    assert!(files.iter().all(|entry| entry.encrypted), "files encrypted");
    assert!(entries.iter().filter(|e| e.is_dir).all(|e| !e.encrypted));
    drop(reader);

    let dest = base.join("extracted");
    extract_all(&archive, &dest, Some("s3cret")).expect("extract with password");
    let (src_files, _) = snapshot(&src);
    let (dst_files, _) = snapshot(&dest.join("secret"));
    assert_eq!(dst_files, src_files);

    let wrong = base.join("wrong");
    let err = extract_all(&archive, &wrong, Some("nope")).expect_err("wrong password must fail");
    assert!(matches!(err, ArchiveError::WrongPassword), "err: {err:?}");
    let leftover_files = count_files(&wrong);
    assert_eq!(
        leftover_files, 0,
        "wrong password must not leave files behind"
    );

    let missing = base.join("missing");
    let err = extract_all(&archive, &missing, None).expect_err("no password must fail");
    assert!(
        matches!(err, ArchiveError::PasswordRequired),
        "err: {err:?}"
    );
}

// ---------------------------------------------------------------------------
// UTF-8 name flag (APPNOTE bit 11)
// ---------------------------------------------------------------------------

#[test]
fn non_ascii_names_carry_the_utf8_flag() {
    let base = unique_dir("utf8flag");
    let src = base.join("names");
    write_file(&src.join("中文.txt"), b"zh");
    write_file(&src.join("plain.txt"), b"ascii");
    let archive = base.join("names.zip");
    CtxParts::new()
        .run(|ctx| create(&request(vec![src.clone()], &archive), ctx))
        .expect("create");

    let file = fs::File::open(&archive).expect("open");
    let zip = zip::ZipArchive::new(std::io::BufReader::new(file)).expect("parse");
    let mut flags = BTreeMap::new();
    for index in 0..zip.len() {
        let (name, header_start) = {
            let data = zip.by_index_data(index).expect("metadata");
            (data.name_raw().to_vec(), data.header_start())
        };
        let mut raw = fs::File::open(&archive).expect("reopen");
        raw.seek(SeekFrom::Start(header_start + 6)).expect("seek");
        let mut buf = [0u8; 2];
        raw.read_exact(&mut buf).expect("read flags");
        flags.insert(name, u16::from_le_bytes(buf));
    }
    let chinese = flags
        .iter()
        .find(|(name, _)| name.ends_with("中文.txt".as_bytes()))
        .expect("chinese entry");
    assert_ne!(chinese.1 & 0x0800, 0, "non-ASCII name must set bit 11");
    let plain = flags
        .iter()
        .find(|(name, _)| name.ends_with(b"plain.txt"))
        .expect("ascii entry");
    assert_eq!(plain.1 & 0x0800, 0, "ASCII name needs no UTF-8 flag");
}

// ---------------------------------------------------------------------------
// cancellation and request validation
// ---------------------------------------------------------------------------

#[test]
fn cancellation_leaves_no_output_file() {
    let base = unique_dir("cancel");
    let src = base.join("data");
    write_file(&src.join("a.bin"), &pseudo_random(5, 256 * 1024));
    let archive = base.join("cancelled.zip");

    let parts = CtxParts::new();
    parts.cancel.store(true, Ordering::Relaxed);
    let err = parts
        .run(|ctx| create(&request(vec![src], &archive), ctx))
        .expect_err("must cancel");
    assert!(matches!(err, ArchiveError::Cancelled), "err: {err:?}");
    assert!(!archive.exists(), "no partial archive left");
    let leftovers: Vec<_> = fs::read_dir(&base)
        .expect("dir")
        .filter_map(|item| item.ok())
        .map(|item| item.file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains("cancelled.zip"))
        .collect();
    assert!(leftovers.is_empty(), "temp files left: {leftovers:?}");
}

#[test]
fn unsupported_format_and_empty_inputs_are_rejected() {
    let base = unique_dir("reject");
    let src = base.join("x");
    write_file(&src.join("a.txt"), b"a");
    // 7z became writable in M3; RAR writing is still M4.
    let archive = base.join("x.rar");
    let mut req = request(vec![src.clone()], &archive);
    req.format = FormatKind::Rar;
    match CtxParts::new().run(|ctx| create(&req, ctx)) {
        Err(ArchiveError::UnsupportedFormat(message)) => {
            assert!(message.contains("rar"), "message: {message}")
        }
        other => panic!("expected UnsupportedFormat, got {other:?}"),
    }
    let empty = request(Vec::new(), &base.join("empty.zip"));
    match CtxParts::new().run(|ctx| create(&empty, ctx)) {
        Err(ArchiveError::Io(message)) => assert!(message.contains("input"), "message: {message}"),
        other => panic!("expected Io, got {other:?}"),
    }
    // Two inputs that would land on the same entry name are rejected up front.
    let left = base.join("left");
    let right = base.join("right");
    write_file(&left.join("same.txt"), b"left");
    write_file(&right.join("same.txt"), b"right");
    let overlap = request(
        vec![left.join("same.txt"), right.join("same.txt")],
        &base.join("overlap.zip"),
    );
    match CtxParts::new().run(|ctx| create(&overlap, ctx)) {
        Err(ArchiveError::Io(message)) => {
            assert!(message.contains("duplicate"), "message: {message}")
        }
        other => panic!("expected Io duplicate error, got {other:?}"),
    }

    let mut names = request(vec![src], &base.join("names.zip"));
    names.encrypt_names = true;
    match CtxParts::new().run(|ctx| create(&names, ctx)) {
        Err(ArchiveError::UnsupportedMethod(message)) => {
            assert!(message.contains("file names"), "message: {message}")
        }
        other => panic!("expected UnsupportedMethod, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// SHA-256 (test-only) — FIPS 180-4
// ---------------------------------------------------------------------------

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
    let empty = sha256(b"");
    assert_eq!(
        empty,
        [
            0xe3, 0xb0, 0xc4, 0x42, 0x98, 0xfc, 0x1c, 0x14, 0x9a, 0xfb, 0xf4, 0xc8, 0x99, 0x6f,
            0xb9, 0x24, 0x27, 0xae, 0x41, 0xe4, 0x64, 0x9b, 0x93, 0x4c, 0xa4, 0x95, 0x99, 0x1b,
            0x78, 0x52, 0xb8, 0x55
        ]
    );
    let abc = sha256(b"abc");
    assert_eq!(
        abc,
        [
            0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae,
            0x22, 0x23, 0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61,
            0xf2, 0x00, 0x15, 0xad
        ]
    );
}

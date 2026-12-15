//! M3 acceptance tests: 7Z creation (solid / per-entry, levels, encryption).
//!
//! Fixtures are built at run time. The archives come from the engine's own 7Z
//! writer, so these tests pin down writer↔reader agreement; third-party
//! interoperability (Bandizip / WinRAR / bsdtar) lives in
//! `scripts/verify-sevenz.ps1`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use ac_engine::limits::Limits;
use ac_engine::{
    create, extract_archive, open, CreateRequest, Entry, ExtractRequest, FormatKind, IntoFolder,
    Level, OpenOptions, Overwrite, Progress, TaskCtx,
};

fn unique_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ac-7zw-{}-{tag}", std::process::id()));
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

fn run<T>(body: impl FnOnce(&TaskCtx<'_>) -> T) -> T {
    let cancel = AtomicBool::new(false);
    let sink = |_: Progress| {};
    let ctx = TaskCtx {
        cancel: &cancel,
        on_progress: &sink,
    };
    body(&ctx)
}

/// `open` returns a non-`Debug` trait object, so unwrap the error by hand.
fn open_error(path: &Path, opts: &OpenOptions) -> ac_engine::ArchiveError {
    match open(path, opts) {
        Ok(_) => panic!("expected {} to fail", path.display()),
        Err(err) => err,
    }
}

fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    fn walk(root: &Path, dir: &Path, files: &mut BTreeMap<String, Vec<u8>>) {
        for item in fs::read_dir(dir).expect("read dir") {
            let item = item.expect("dir entry");
            let path = item.path();
            if path.is_dir() {
                walk(root, &path, files);
            } else {
                let rel = path
                    .strip_prefix(root)
                    .expect("strip prefix")
                    .to_string_lossy()
                    .replace('\\', "/");
                files.insert(rel, fs::read(&path).expect("read file"));
            }
        }
    }
    walk(root, root, &mut files);
    files
}

/// Semi-structured text so LZMA2 presets 1 / 5 / 9 differ measurably.
fn sample_text(seed: u64, target_len: usize) -> Vec<u8> {
    const WORDS: [&str; 12] = [
        "archive", "seven", "lzma", "solid", "header", "entry", "stream", "buffer", "windows",
        "unicode", "checksum", "payload",
    ];
    let mut state = seed | 1;
    let mut out = String::with_capacity(target_len + 32);
    while out.len() < target_len {
        let count = 3 + (next(&mut state) % 9) as usize;
        for index in 0..count {
            if index > 0 {
                out.push(' ');
            }
            out.push_str(WORDS[(next(&mut state) % WORDS.len() as u64) as usize]);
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

fn request(
    inputs: Vec<PathBuf>,
    dest: &Path,
    level: Level,
    password: Option<&str>,
    encrypt_names: bool,
    solid: bool,
) -> CreateRequest {
    CreateRequest {
        inputs,
        dest_path: dest.to_path_buf(),
        format: FormatKind::SevenZ,
        level,
        password: password.map(str::to_owned),
        encrypt_names,
        solid,
    }
}

fn extract_request(dest: &Path, password: Option<&str>) -> ExtractRequest {
    ExtractRequest {
        dest_dir: dest.to_path_buf(),
        entries: None,
        password: password.map(str::to_owned),
        overwrite: Overwrite::Overwrite,
        into_folder: IntoFolder::Never,
        limits: Limits {
            disk_reserve: 0,
            ..Limits::default()
        },
    }
}

fn fixture_tree(tag: &str) -> (PathBuf, PathBuf) {
    let root = unique_dir(tag);
    let payload = root.join("payload");
    write_file(&payload.join("hello.txt"), b"hello 7z\n");
    write_file(&payload.join("sub/zh.txt"), "中文内容\n".as_bytes());
    write_file(&payload.join("sub/deep/blob.bin"), &[0u8, 1, 2, 3, 255]);
    fs::create_dir_all(payload.join("empty")).expect("empty dir");
    (root, payload)
}

fn extract_all(archive: &Path, dest: &Path, password: Option<&str>) -> Result<u64, String> {
    let req = extract_request(dest, password);
    run(|ctx| {
        extract_archive(archive, &OpenOptions::default(), &req, ctx)
            .map(|report| report.bytes_written)
            .map_err(|err| err.code().to_string())
    })
}

fn list_paths(archive: &Path) -> Vec<Entry> {
    let mut reader = open(archive, &OpenOptions::default()).expect("open 7z");
    reader.list().expect("list 7z")
}

#[test]
fn solid_archive_roundtrips() {
    let (root, payload) = fixture_tree("solid");
    let archive = root.join("solid.7z");
    let req = request(
        vec![payload.clone()],
        &archive,
        Level::Normal,
        None,
        false,
        true,
    );
    let report = run(|ctx| create(&req, ctx)).expect("create solid 7z");
    assert_eq!(report.entries, 7, "4 dirs + 3 files");
    assert_eq!(report.files, 3);
    assert_eq!(report.dirs, 4);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    assert_eq!(
        report.bytes_out,
        fs::metadata(&archive).expect("stat").len()
    );

    let entries = list_paths(&archive);
    assert_eq!(entries.len(), 7);
    let hello = entries
        .iter()
        .find(|entry| entry.path == "payload/hello.txt")
        .expect("hello.txt listed");
    assert!(!hello.is_dir);
    assert_eq!(hello.size, 9);
    assert!(!hello.encrypted);
    assert!(hello.mtime.is_some(), "7z entries keep their mtime");
    let empty_dir = entries
        .iter()
        .find(|entry| entry.path == "payload/empty")
        .expect("empty dir listed");
    assert!(empty_dir.is_dir);

    let out = root.join("out");
    let written = extract_all(&archive, &out, None).expect("extract solid");
    assert!(written >= 9 + 5 + "中文内容\n".len() as u64);
    assert_eq!(snapshot(&payload), snapshot(&out.join("payload")));
    assert!(out.join("payload/empty").is_dir(), "empty dir restored");
}

#[test]
fn non_solid_archive_roundtrips_and_matches_solid() {
    let (root, payload) = fixture_tree("nonsolid");
    let solid = root.join("solid.7z");
    let per_entry = root.join("per-entry.7z");
    run(|ctx| {
        create(
            &request(
                vec![payload.clone()],
                &solid,
                Level::Normal,
                None,
                false,
                true,
            ),
            ctx,
        )
    })
    .expect("create solid");
    run(|ctx| {
        create(
            &request(
                vec![payload.clone()],
                &per_entry,
                Level::Normal,
                None,
                false,
                false,
            ),
            ctx,
        )
    })
    .expect("create per-entry");

    let solid_out = root.join("out-solid");
    let per_out = root.join("out-per");
    extract_all(&solid, &solid_out, None).expect("extract solid");
    extract_all(&per_entry, &per_out, None).expect("extract per-entry");
    assert_eq!(snapshot(&payload), snapshot(&solid_out.join("payload")));
    assert_eq!(snapshot(&payload), snapshot(&per_out.join("payload")));
}

#[test]
fn levels_shrink_monotonically() {
    let root = unique_dir("levels");
    let payload = root.join("payload");
    write_file(&payload.join("big.txt"), &sample_text(11, 900_000));

    let mut sizes = Vec::new();
    for (index, level) in [Level::Fast, Level::Normal, Level::Max]
        .into_iter()
        .enumerate()
    {
        let dest = root.join(format!("level-{index}.7z"));
        run(|ctx| {
            create(
                &request(vec![payload.clone()], &dest, level, None, false, true),
                ctx,
            )
        })
        .expect("create level");
        sizes.push(fs::metadata(&dest).expect("stat").len());
    }
    assert!(
        sizes[0] > sizes[1] && sizes[1] > sizes[2],
        "LZMA2 presets 1/5/9 must shrink the archive: {sizes:?}"
    );
}

#[test]
fn content_encryption_needs_the_right_password() {
    let (root, payload) = fixture_tree("enc-content");
    let archive = root.join("enc.7z");
    run(|ctx| {
        create(
            &request(
                vec![payload.clone()],
                &archive,
                Level::Normal,
                Some("s3cret"),
                false,
                true,
            ),
            ctx,
        )
    })
    .expect("create encrypted 7z");

    // The header is plaintext, so listing works without a password.
    let entries = list_paths(&archive);
    assert!(entries
        .iter()
        .filter(|entry| !entry.is_dir)
        .all(|entry| entry.encrypted));

    // No password -> PasswordRequired.
    assert_eq!(
        extract_all(&archive, &root.join("no-pw"), None).expect_err("no password"),
        "PasswordRequired"
    );
    // Wrong password -> WrongPassword (§5.4).
    assert_eq!(
        extract_all(&archive, &root.join("bad-pw"), Some("wrong")).expect_err("wrong password"),
        "WrongPassword"
    );
    // Right password -> identical tree.
    let out = root.join("ok");
    extract_all(&archive, &out, Some("s3cret")).expect("right password");
    assert_eq!(snapshot(&payload), snapshot(&out.join("payload")));
}

#[test]
fn encrypted_names_need_the_password_before_listing() {
    let (root, payload) = fixture_tree("enc-names");
    let archive = root.join("names.7z");
    run(|ctx| {
        create(
            &request(
                vec![payload.clone()],
                &archive,
                Level::Normal,
                Some("s3cret"),
                true,
                true,
            ),
            ctx,
        )
    })
    .expect("create name-encrypted 7z");

    // The header is encrypted: not even a listing is possible without the password.
    let err = open_error(&archive, &OpenOptions::default());
    assert_eq!(err.code(), "PasswordRequired");

    let opts = OpenOptions {
        filename_encoding: None,
        password: Some(String::from("s3cret")),
    };
    let mut reader = open(&archive, &opts).expect("open with password");
    assert_eq!(reader.list().expect("list with password").len(), 7);

    // `extract_archive` forwards the request password to the open step.
    let out = root.join("ok");
    extract_all(&archive, &out, Some("s3cret")).expect("extract with password");
    assert_eq!(snapshot(&payload), snapshot(&out.join("payload")));
    assert_eq!(
        extract_all(&archive, &root.join("bad"), Some("nope")).expect_err("wrong header password"),
        "WrongPassword"
    );
}

#[test]
fn encrypt_names_without_password_is_rejected() {
    let (root, payload) = fixture_tree("names-no-pw");
    let archive = root.join("bad.7z");
    let req = request(vec![payload], &archive, Level::Normal, None, true, true);
    let err = run(|ctx| create(&req, ctx)).expect_err("encrypt_names needs a password");
    assert_eq!(err.code(), "Io");
    assert!(!archive.exists(), "no archive must be left behind");
}

#[test]
fn cancelled_create_leaves_no_partial_file() {
    let (root, payload) = fixture_tree("cancel");
    let archive = root.join("cancelled.7z");
    let req = request(vec![payload], &archive, Level::Normal, None, false, true);

    let cancel = AtomicBool::new(true);
    let sink = |_: Progress| {};
    let ctx = TaskCtx {
        cancel: &cancel,
        on_progress: &sink,
    };
    let err = create(&req, &ctx).expect_err("cancelled create");
    assert_eq!(err.code(), "Cancelled");
    assert!(!archive.exists());
    let leftovers: Vec<String> = fs::read_dir(&root)
        .expect("read root")
        .filter_map(|item| item.ok())
        .map(|item| item.file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains(".part"))
        .collect();
    assert!(leftovers.is_empty(), "partial files left: {leftovers:?}");
}

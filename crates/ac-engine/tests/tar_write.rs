//! M2c acceptance tests: TAR / TAR.GZ / GZ creation.
//!
//! Fixtures are built at run time; no archive binaries are committed.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;

use ac_engine::limits::Limits;
use ac_engine::{
    create, open, ArchiveError, CreateRequest, ExtractRequest, FormatKind, IntoFolder, Level,
    OpenOptions, Overwrite, Progress, TaskCtx,
};

fn unique_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ac-tarw-{}-{tag}", std::process::id()));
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

/// Semi-structured text so levels 1/6/9 differ measurably.
fn sample_text(seed: u64, target_len: usize) -> Vec<u8> {
    const WORDS: [&str; 12] = [
        "archive", "tar", "gzip", "header", "entry", "stream", "buffer", "windows", "unicode",
        "checksum", "payload", "deflate",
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

fn request(inputs: Vec<PathBuf>, dest: &Path, format: FormatKind, level: Level) -> CreateRequest {
    CreateRequest {
        inputs,
        dest_path: dest.to_path_buf(),
        format,
        level,
        password: None,
        encrypt_names: false,
        solid: true,
    }
}

fn extract_request(dest: &Path, into_folder: IntoFolder) -> ExtractRequest {
    ExtractRequest {
        dest_dir: dest.to_path_buf(),
        entries: None,
        password: None,
        overwrite: Overwrite::Rename,
        into_folder,
        limits: Limits {
            disk_reserve: 0,
            ..Limits::default()
        },
    }
}

fn fixture_tree(tag: &str) -> (PathBuf, PathBuf) {
    let root = unique_dir(tag);
    let payload = root.join("payload");
    write_file(&payload.join("hello.txt"), b"hello tar\n");
    write_file(&payload.join("nested/notes.md"), b"# notes\nbody\n");
    write_file(&payload.join("nested/deep/blob.bin"), &[0u8, 1, 2, 3, 255]);
    fs::create_dir_all(payload.join("empty")).expect("empty dir");
    (root, payload)
}

fn roundtrip(format: FormatKind, name: &str) {
    let tag = format!("tree-{}", format.as_str().replace('.', "_"));
    let (root, payload) = fixture_tree(&tag);
    let archive = root.join(name);
    let report = create(
        &request(vec![payload.clone()], &archive, format, Level::Normal),
        &ctx(),
    )
    .expect("create archive");
    assert!(archive.exists());
    assert!(report.bytes_out > 0);
    assert_eq!(report.files, 3);
    assert_eq!(report.dirs, 4, "payload, nested, deep, empty");

    let out = root.join("out");
    let mut reader = open(&archive, &OpenOptions::default()).expect("open archive");
    let listed = reader.list().expect("list");
    let names: Vec<String> = listed.iter().map(|entry| entry.path.clone()).collect();
    assert!(
        names.contains(&String::from("payload/hello.txt")),
        "{names:?}"
    );
    assert!(names.contains(&String::from("payload/nested/deep/blob.bin")));

    let extracted = reader
        .extract(&extract_request(&out, IntoFolder::Never), &ctx())
        .expect("extract");
    assert_eq!(extracted.extracted, 3);
    assert!(extracted.warnings.is_empty(), "{:?}", extracted.warnings);

    assert_eq!(snapshot(&payload), snapshot(&out.join("payload")));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn tar_roundtrip_is_lossless() {
    roundtrip(FormatKind::Tar, "bundle.tar");
}

#[test]
fn targz_roundtrip_is_lossless() {
    roundtrip(FormatKind::TarGz, "bundle.tar.gz");
}

#[test]
fn created_tar_and_targz_have_expected_magic() {
    let (root, payload) = fixture_tree("magic");
    let plain = root.join("bundle.tar");
    create(
        &request(
            vec![payload.clone()],
            &plain,
            FormatKind::Tar,
            Level::Normal,
        ),
        &ctx(),
    )
    .expect("create tar");
    let bytes = fs::read(&plain).expect("read tar");
    assert_eq!(&bytes[257..262], b"ustar", "POSIX ustar magic");

    let gz = root.join("bundle.tar.gz");
    create(
        &request(vec![payload], &gz, FormatKind::TarGz, Level::Normal),
        &ctx(),
    )
    .expect("create tar.gz");
    let bytes = fs::read(&gz).expect("read tar.gz");
    assert_eq!(&bytes[..2], &[0x1F, 0x8B], "gzip magic");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn gzip_levels_shrink_the_archive() {
    let root = unique_dir("levels");
    let input = root.join("data.txt");
    write_file(&input, &sample_text(7, 512 * 1024));

    let mut sizes = Vec::new();
    for level in [Level::Fast, Level::Normal, Level::Max] {
        let dest = root.join(format!("data-{}.tar.gz", level.gzip_level()));
        create(
            &request(vec![input.clone()], &dest, FormatKind::TarGz, level),
            &ctx(),
        )
        .expect("create");
        sizes.push(fs::metadata(&dest).expect("metadata").len());
    }
    assert!(
        sizes[0] >= sizes[1] && sizes[1] >= sizes[2],
        "levels should be monotone non-increasing: {sizes:?}"
    );
    assert!(sizes[0] > sizes[2], "max must beat fast: {sizes:?}");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn gzip_single_file_roundtrip() {
    let root = unique_dir("gz");
    let input = root.join("message.txt");
    let payload = b"single file gzip payload\n".to_vec();
    write_file(&input, &payload);
    let archive = root.join("message.txt.gz");
    let report = create(
        &request(vec![input.clone()], &archive, FormatKind::Gz, Level::Normal),
        &ctx(),
    )
    .expect("create gz");
    assert_eq!(report.entries, 1);
    assert_eq!(report.bytes_in, payload.len() as u64);

    let mut reader = open(&archive, &OpenOptions::default()).expect("open gz");
    let listed = reader.list().expect("list gz");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].path, "message.txt", "FNAME from the gzip header");
    assert_eq!(listed[0].size, payload.len() as u64);

    let out = root.join("out");
    let extracted = reader
        .extract(&extract_request(&out, IntoFolder::Never), &ctx())
        .expect("extract gz");
    assert_eq!(extracted.extracted, 1);
    assert_eq!(
        fs::read(out.join("message.txt")).expect("read out"),
        payload
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn gzip_rejects_directory_and_multiple_inputs() {
    let root = unique_dir("gz-bad");
    let dir = root.join("adir");
    fs::create_dir_all(&dir).expect("dir");
    let err = create(
        &request(
            vec![dir],
            &root.join("bad.gz"),
            FormatKind::Gz,
            Level::Normal,
        ),
        &ctx(),
    )
    .expect_err("directory input must fail");
    assert_eq!(err.code(), "UnsupportedMethod", "{err}");

    let a = root.join("a.txt");
    let b = root.join("b.txt");
    write_file(&a, b"a");
    write_file(&b, b"b");
    let err = create(
        &request(
            vec![a, b],
            &root.join("bad2.gz"),
            FormatKind::Gz,
            Level::Normal,
        ),
        &ctx(),
    )
    .expect_err("two inputs must fail");
    assert_eq!(err.code(), "UnsupportedMethod", "{err}");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn tar_and_gz_reject_password_and_name_encryption() {
    let root = unique_dir("crypt");
    let input = root.join("a.txt");
    write_file(&input, b"secret");

    for format in [FormatKind::Tar, FormatKind::TarGz, FormatKind::Gz] {
        let dest = root.join(format!("x.{}", format.as_str().replace('.', "_")));
        let mut req = request(vec![input.clone()], &dest, format, Level::Normal);
        req.password = Some(String::from("pw"));
        let err = create(&req, &ctx()).expect_err("password must be rejected");
        assert_eq!(err.code(), "UnsupportedMethod", "{format:?}: {err}");

        let mut req = request(vec![input.clone()], &dest, format, Level::Normal);
        req.encrypt_names = true;
        let err = create(&req, &ctx()).expect_err("encrypt_names must be rejected");
        assert_eq!(err.code(), "UnsupportedMethod", "{format:?}: {err}");
    }
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn cancel_during_create_leaves_no_output() {
    let root = unique_dir("cancel");
    let input = root.join("big.bin");
    write_file(&input, &sample_text(11, 4 * 1024 * 1024));
    let dest = root.join("big.tar.gz");

    let cancel = AtomicBool::new(true);
    let err = create(
        &request(vec![input], &dest, FormatKind::TarGz, Level::Fast),
        &TaskCtx {
            cancel: &cancel,
            on_progress: &|_: Progress| {},
        },
    )
    .expect_err("create must be cancelled");
    assert_eq!(err.code(), "Cancelled", "{err}");
    assert!(!dest.exists(), "half-written archive must not survive");
    let leftovers: Vec<_> = fs::read_dir(&root)
        .expect("read dir")
        .filter_map(|item| item.ok())
        .map(|item| item.file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains(".part"))
        .collect();
    assert!(
        leftovers.is_empty(),
        "temp files left behind: {leftovers:?}"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn long_utf8_paths_roundtrip_via_gnu_long_name() {
    let root = unique_dir("longname");
    let payload = root.join("payload");
    let deep: String = "很深很深的目录/".repeat(12);
    let name = format!("{deep}文件名很长很长很长.txt");
    assert!(
        name.len() > 200,
        "fixture name must exceed one tar block name"
    );
    write_file(&payload.join(&name), b"long name payload");
    let archive = root.join("deep.tar.gz");
    create(
        &request(
            vec![payload.clone()],
            &archive,
            FormatKind::TarGz,
            Level::Fast,
        ),
        &ctx(),
    )
    .expect("create");

    let out = root.join("out");
    let mut reader = open(&archive, &OpenOptions::default()).expect("open");
    let listed = reader.list().expect("list");
    let expected = format!("payload/{name}");
    assert!(
        listed.iter().any(|entry| entry.path == expected),
        "{:?}",
        listed[0].path
    );

    reader
        .extract(&extract_request(&out, IntoFolder::Never), &ctx())
        .expect("extract");
    assert_eq!(
        fs::read(out.join("payload").join(&name)).expect("read long file"),
        b"long name payload"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn progress_reports_input_bytes() {
    let root = unique_dir("progress");
    let input = root.join("data.txt");
    let data = sample_text(13, 1024 * 1024);
    write_file(&input, &data);
    let dest = root.join("data.tar.gz");

    let samples: Mutex<Vec<Progress>> = Mutex::new(Vec::new());
    let cancel = AtomicBool::new(false);
    let sink = |sample: Progress| samples.lock().expect("lock").push(sample);
    create(
        &request(vec![input], &dest, FormatKind::TarGz, Level::Fast),
        &TaskCtx {
            cancel: &cancel,
            on_progress: &sink,
        },
    )
    .expect("create");

    let samples = samples.into_inner().expect("into inner");
    assert!(!samples.is_empty(), "no progress samples");
    let last = samples.last().expect("last sample");
    assert_eq!(last.bytes_done, data.len() as u64);
    assert_eq!(last.bytes_total, data.len() as u64);
    assert!(samples
        .windows(2)
        .all(|pair| pair[0].bytes_done <= pair[1].bytes_done));
    let _ = fs::remove_dir_all(&root);
}

fn ctx() -> TaskCtx<'static> {
    static CANCEL: AtomicBool = AtomicBool::new(false);
    static SINK: fn(Progress) = |_| {};
    TaskCtx {
        cancel: &CANCEL,
        on_progress: &SINK,
    }
}

#[test]
fn engine_error_codes_stay_stable_for_bad_requests() {
    let root = unique_dir("bad");
    let err = create(
        &request(
            Vec::new(),
            &root.join("x.tar"),
            FormatKind::Tar,
            Level::Normal,
        ),
        &ctx(),
    )
    .expect_err("empty inputs must fail");
    assert_eq!(err.code(), "Io", "{err}");
    assert!(matches!(err, ArchiveError::Io(_)));
    let _ = fs::remove_dir_all(&root);
}

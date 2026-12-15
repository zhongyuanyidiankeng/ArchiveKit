//! M3 acceptance tests: 7Z reading (metadata, filters, overwrite, safety,
//! corruption, limits).
//!
//! Adversarial fixtures that the engine refuses to *create* (traversal names,
//! empty archives) are crafted directly with `sevenz-rust2`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use ac_engine::limits::Limits;
use ac_engine::{
    create, extract_archive, open, CreateRequest, ExtractReport, ExtractRequest, FormatKind,
    IntoFolder, Level, OpenOptions, Overwrite, Progress, TaskCtx,
};
use sevenz_rust2::{ArchiveEntry, ArchiveWriter};

fn unique_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ac-7zr-{}-{tag}", std::process::id()));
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

/// Craft an archive with arbitrary entry names (the engine's writer would
/// refuse some of them) using the 7z crate directly.
fn craft_archive(path: &Path, entries: &[(&str, &[u8])]) {
    let mut writer = ArchiveWriter::create(path).expect("craft writer");
    for (name, data) in entries {
        let entry = ArchiveEntry::new_file(name);
        writer
            .push_archive_entry(entry, Some(std::io::Cursor::new(data.to_vec())))
            .expect("craft entry");
    }
    writer.finish().expect("craft finish");
}

fn create_fixture(tag: &str, solid: bool) -> (PathBuf, PathBuf, PathBuf) {
    let root = unique_dir(tag);
    let payload = root.join("payload");
    write_file(&payload.join("hello.txt"), b"hello 7z\n");
    write_file(&payload.join("sub/zh.txt"), "中文内容\n".as_bytes());
    write_file(&payload.join("sub/deep/blob.bin"), &[0u8, 1, 2, 3, 255]);
    fs::create_dir_all(payload.join("empty")).expect("empty dir");

    let archive = root.join("fixture.7z");
    let req = CreateRequest {
        inputs: vec![payload.clone()],
        dest_path: archive.clone(),
        format: FormatKind::SevenZ,
        level: Level::Normal,
        password: None,
        encrypt_names: false,
        solid,
    };
    run(|ctx| create(&req, ctx)).expect("create fixture 7z");
    (root, payload, archive)
}

fn extract_to(archive: &Path, req: &ExtractRequest) -> Result<ExtractReport, String> {
    run(|ctx| {
        extract_archive(archive, &OpenOptions::default(), req, ctx)
            .map_err(|err| format!("{}: {}", err.code(), err))
    })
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

#[test]
fn list_reports_sizes_dirs_and_mtime() {
    let (_root, _payload, archive) = create_fixture("list", true);
    let mut reader = open(&archive, &OpenOptions::default()).expect("open");
    let entries = reader.list().expect("list");

    let hello = entries
        .iter()
        .find(|entry| entry.path == "payload/hello.txt")
        .expect("hello.txt");
    assert_eq!(hello.size, 9);
    assert!(!hello.is_dir);
    assert!(!hello.encrypted);
    // Solid archives carry no per-entry packed size.
    assert_eq!(hello.packed_size, None);

    let mtime = hello.mtime.expect("mtime present");
    // Sanity window: after 2000-01-01 and before tomorrow.
    assert!(mtime > 946_684_800, "implausible mtime {mtime}");
    assert!(
        mtime < 4_102_444_800,
        "mtime must stay below 2100-01-01, got {mtime}"
    );

    let dir = entries
        .iter()
        .find(|entry| entry.path == "payload/empty")
        .expect("empty dir");
    assert!(dir.is_dir);
    assert_eq!(dir.size, 0);
}

#[test]
fn non_solid_archives_report_packed_sizes() {
    let (_root, _payload, archive) = create_fixture("packed", false);
    let mut reader = open(&archive, &OpenOptions::default()).expect("open");
    let entries = reader.list().expect("list");
    let hello = entries
        .iter()
        .find(|entry| entry.path == "payload/hello.txt")
        .expect("hello.txt");
    assert!(hello.packed_size.is_some());
}

#[test]
fn entry_filter_extracts_only_the_selected_subtree() {
    let (root, _payload, archive) = create_fixture("filter", true);
    let out = root.join("out");
    let mut req = base_request(&out);
    req.entries = Some(vec![String::from("payload/sub")]);
    let report = extract_to(&archive, &req).expect("extract subtree");
    assert!(report.extracted >= 2);
    assert!(out.join("payload/sub/zh.txt").is_file());
    assert!(out.join("payload/sub/deep/blob.bin").is_file());
    assert!(
        !out.join("payload/hello.txt").exists(),
        "filter must exclude siblings"
    );
}

#[test]
fn existing_files_are_renamed_or_skipped() {
    let (root, _payload, archive) = create_fixture("overwrite", true);
    let out = root.join("out");

    extract_to(&archive, &base_request(&out)).expect("first extract");
    assert_eq!(
        fs::read(out.join("payload/hello.txt")).expect("read"),
        b"hello 7z\n"
    );

    // `Rename` keeps the first copy and writes `hello (1).txt`.
    let mut rename_req = base_request(&out);
    rename_req.overwrite = Overwrite::Rename;
    extract_to(&archive, &rename_req).expect("second extract");
    assert!(
        out.join("payload/hello (1).txt").is_file(),
        "{:?}",
        fs::read_dir(out.join("payload"))
            .expect("read payload")
            .filter_map(|item| item.ok())
            .map(|item| item.file_name().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
    );

    // `Skip` leaves the tree untouched and reports the skips.
    let mut skip_req = base_request(&out);
    skip_req.overwrite = Overwrite::Skip;
    let report = extract_to(&archive, &skip_req).expect("skip extract");
    assert_eq!(report.extracted, 0);
    assert!(report.skipped >= 3, "skipped = {}", report.skipped);

    // `Overwrite` replaces in place.
    fs::write(out.join("payload/hello.txt"), b"clobbered").expect("clobber");
    let mut over_req = base_request(&out);
    over_req.overwrite = Overwrite::Overwrite;
    extract_to(&archive, &over_req).expect("overwrite extract");
    assert_eq!(
        fs::read(out.join("payload/hello.txt")).expect("read"),
        b"hello 7z\n"
    );
}

#[test]
fn traversal_entry_names_are_skipped_with_warnings() {
    let root = unique_dir("traversal");
    let archive = root.join("evil.7z");
    craft_archive(
        &archive,
        &[
            ("../evil.txt", b"escaped"),
            ("C:\\abs.txt", b"drive"),
            ("good.txt", b"fine"),
        ],
    );

    let out = root.join("out");
    let report = extract_to(&archive, &base_request(&out)).expect("extract crafted");
    assert_eq!(report.skipped, 2, "warnings = {:?}", report.warnings);
    assert_eq!(report.warnings.len(), 2);
    assert_eq!(fs::read(out.join("good.txt")).expect("read"), b"fine");
    assert!(!out.join("evil.txt").exists());
    assert!(
        !root.join("evil.txt").exists(),
        "escape must not touch the parent"
    );
}

#[test]
fn corrupt_archives_map_to_corrupt_without_panicking() {
    let (root, _payload, archive) = create_fixture("corrupt", true);
    let bytes = fs::read(&archive).expect("read archive");

    // Truncated inside the signature header.
    let truncated = root.join("truncated.7z");
    fs::write(&truncated, &bytes[..20]).expect("write truncated");
    let err = open_error(&truncated, &OpenOptions::default());
    assert_eq!(err.code(), "Corrupt");

    // Flipped byte in the next-header CRC.
    let bad_header = root.join("bad-header.7z");
    let mut flipped = bytes.clone();
    let last = flipped.len() - 1;
    flipped[last] ^= 0xff;
    fs::write(&bad_header, &flipped).expect("write bad header");
    let err = open_error(&bad_header, &OpenOptions::default());
    assert_eq!(err.code(), "Corrupt");

    // Flipped byte in the packed data: the header parses, the decode fails.
    let bad_data = root.join("bad-data.7z");
    let mut flipped = bytes.clone();
    flipped[40] ^= 0xff;
    fs::write(&bad_data, &flipped).expect("write bad data");
    let out = root.join("out");
    let err = extract_to(&bad_data, &base_request(&out)).expect_err("bad data must fail");
    assert!(err.starts_with("Corrupt"), "got {err}");
}

#[test]
fn unrecognised_magic_is_an_unsupported_format() {
    let root = unique_dir("not7z");
    let path = root.join("plain.bin");
    fs::write(&path, b"definitely not a 7z archive").expect("write");
    let err = open_error(&path, &OpenOptions::default());
    assert_eq!(err.code(), "UnsupportedFormat");
}

#[test]
fn empty_archive_lists_nothing_and_extracts_nothing() {
    let root = unique_dir("empty");
    let archive = root.join("empty.7z");
    {
        let writer = ArchiveWriter::create(&archive).expect("empty writer");
        writer.finish().expect("empty finish");
    }
    let mut reader = open(&archive, &OpenOptions::default()).expect("open empty");
    assert!(reader.list().expect("list empty").is_empty());

    let out = root.join("out");
    let report = extract_to(&archive, &base_request(&out)).expect("extract empty");
    assert_eq!(report.extracted, 0);
    assert_eq!(report.bytes_written, 0);
}

#[test]
fn entry_count_limit_is_enforced() {
    let (root, _payload, archive) = create_fixture("limits", true);
    let out = root.join("out");
    let mut req = base_request(&out);
    req.limits = Limits {
        max_entries: 2,
        disk_reserve: 0,
        ..Limits::default()
    };
    let err = extract_to(&archive, &req).expect_err("entry limit");
    assert!(err.starts_with("LimitExceeded"), "got {err}");
}

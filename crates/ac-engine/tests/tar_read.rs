//! M2c acceptance tests: TAR / TAR.GZ / GZ reading, `intoFolder` and stream
//! progress.
//!
//! Fixtures are built at run time (through the `tar` crate itself, so the
//! reader is exercised against a writer it does not own).

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;

use ac_engine::limits::Limits;
use ac_engine::{
    extract_archive, open, ArchiveError, ExtractRequest, IntoFolder, OpenOptions, Overwrite,
    Progress, TaskCtx,
};
use flate2::write::GzEncoder;
use flate2::Compression;
use tar::{Builder, EntryType, Header};

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!("ac-tarr-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn join(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn ctx() -> TaskCtx<'static> {
    static CANCEL: AtomicBool = AtomicBool::new(false);
    static SINK: fn(Progress) = |_| {};
    TaskCtx {
        cancel: &CANCEL,
        on_progress: &SINK,
    }
}

fn request(dest: &Path, into_folder: IntoFolder) -> ExtractRequest {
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

/// Build a tar stream from directory names and `(name, bytes)` files.
fn tar_bytes(dirs: &[&str], files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut builder = Builder::new(&mut out);
        for dir in dirs {
            let mut header = Header::new_gnu();
            header.set_entry_type(EntryType::Directory);
            header.set_size(0);
            header.set_mode(0o755);
            header.set_mtime(1_700_000_000);
            header.set_path(dir).expect("dir path");
            header.set_cksum();
            builder.append(&header, &b""[..]).expect("append dir");
        }
        for (name, data) in files {
            let mut header = Header::new_gnu();
            header.set_entry_type(EntryType::Regular);
            header.set_size(data.len() as u64);
            header.set_mode(0o644);
            header.set_mtime(1_700_000_000);
            header.set_path(name).expect("file path");
            header.set_cksum();
            builder.append(&header, *data).expect("append file");
        }
        builder.finish().expect("finish tar");
    }
    out
}

fn tar_with_raw_name(raw_name: &[u8], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut builder = Builder::new(&mut out);
        let mut header = Header::new_gnu();
        header.set_entry_type(EntryType::Regular);
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        header.set_mtime(1_700_000_000);
        {
            let gnu = header.as_gnu_mut().expect("gnu header");
            let len = raw_name.len().min(gnu.name.len());
            gnu.name[..len].copy_from_slice(&raw_name[..len]);
        }
        header.set_cksum();
        builder.append(&header, data).expect("append raw entry");
        builder.finish().expect("finish tar");
    }
    out
}

fn tar_with_symlink(link: &str, target: &str) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut builder = Builder::new(&mut out);
        let mut file = Header::new_gnu();
        file.set_entry_type(EntryType::Regular);
        file.set_size(4);
        file.set_mode(0o644);
        file.set_path("real.txt").expect("file path");
        file.set_cksum();
        builder.append(&file, &b"real"[..]).expect("append file");

        let mut header = Header::new_gnu();
        header.set_entry_type(EntryType::Symlink);
        header.set_size(0);
        header.set_mode(0o777);
        header.set_path(link).expect("link path");
        header.set_link_name(target).expect("link target");
        header.set_cksum();
        builder
            .append(&header, &b""[..])
            .expect("append symlink header");
        builder.finish().expect("finish tar");
    }
    out
}

fn gzip(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = GzEncoder::new(&mut out, Compression::new(6));
    encoder.write_all(data).expect("gzip write");
    encoder.finish().expect("gzip finish");
    out
}

#[test]
fn regression_layout_overwrite_merges_and_preserves_other_files() {
    let tmp = TempDir::new("merge");
    let path = tmp.join("pkg.tar");
    write_bytes(
        &path,
        &tar_bytes(&[], &[("project/sub/a", b"new"), ("project/b", b"b")]),
    );
    for (mode, base) in [
        (IntoFolder::Auto, "project"),
        (IntoFolder::Always, "pkg/project"),
    ] {
        let out = tmp.join(&format!("out-{mode:?}"));
        let existing = out.join(base);
        fs::create_dir_all(existing.join("sub")).unwrap();
        fs::write(existing.join("sub/a"), b"old").unwrap();
        fs::write(existing.join("sub/keep"), b"keep").unwrap();
        let mut req = request(&out, mode);
        req.overwrite = Overwrite::Overwrite;
        let report = extract_archive(&path, &OpenOptions::default(), &req, &ctx()).unwrap();
        assert_eq!(report.extracted, 2);
        assert_eq!(fs::read(existing.join("sub/keep")).unwrap(), b"keep");
        assert_eq!(fs::read(existing.join("sub/a")).unwrap(), b"new");
        assert_eq!(fs::read(existing.join("b")).unwrap(), b"b");
    }
}

#[test]
fn regression_layout_never_replaces_directory_with_file() {
    let tmp = TempDir::new("dir-type");
    let path = tmp.join("pkg.tar");
    write_bytes(&path, &tar_bytes(&[], &[("project/sub", b"file")]));
    let out = tmp.join("out");
    fs::create_dir_all(out.join("project/sub")).unwrap();
    fs::write(out.join("project/sub/keep"), b"keep").unwrap();
    let mut req = request(&out, IntoFolder::Auto);
    req.overwrite = Overwrite::Overwrite;
    assert!(extract_archive(&path, &OpenOptions::default(), &req, &ctx()).is_err());
    assert_eq!(fs::read(out.join("project/sub/keep")).unwrap(), b"keep");
}

#[test]
fn regression_concatenated_gzip_checks_each_member() {
    let tmp = TempDir::new("multi");
    let path = tmp.join("combined.gz");
    let mut bytes = gzip(&[42; 100]);
    bytes.extend(gzip(b"end"));
    write_bytes(&path, &bytes);
    let req = request(&tmp.join("out"), IntoFolder::Never);
    let report = extract_archive(&path, &OpenOptions::default(), &req, &ctx()).unwrap();
    assert_eq!(report.bytes_written, 103);
    assert_eq!(
        fs::read(req.dest_dir.join("combined")).unwrap(),
        [&[42u8; 100][..], b"end"].concat()
    );
    let mut reader = open(&path, &OpenOptions::default()).unwrap();
    assert_eq!(reader.list().unwrap()[0].size, 103);
    bytes.pop();
    write_bytes(&path, &bytes);
    assert!(matches!(
        extract_archive(&path, &OpenOptions::default(), &req, &ctx()),
        Err(ArchiveError::Corrupt(_))
    ));
}

fn write_bytes(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("parent dir");
    }
    fs::write(path, bytes).expect("write fixture");
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .expect("read dir")
        .filter_map(|item| item.ok())
        .map(|item| item.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn list_reports_tar_entries() {
    let temp = TempDir::new("list");
    let archive = temp.join("sample.tar");
    write_bytes(
        &archive,
        &tar_bytes(
            &["top/"],
            &[("top/a.txt", b"aaa"), ("top/deep/b.bin", b"bbbb")],
        ),
    );
    let mut reader = open(&archive, &OpenOptions::default()).expect("open tar");
    let entries = reader.list().expect("list");
    let by_name: Vec<(&str, bool, u64)> = entries
        .iter()
        .map(|entry| (entry.path.as_str(), entry.is_dir, entry.size))
        .collect();
    assert_eq!(
        by_name,
        vec![
            ("top/", true, 0),
            ("top/a.txt", false, 3),
            ("top/deep/b.bin", false, 4)
        ]
    );
    assert!(entries.iter().all(|entry| entry.packed_size.is_none()));
    assert_eq!(entries[1].mtime, Some(1_700_000_000));
}

#[test]
fn extract_tar_into_destination() {
    let temp = TempDir::new("extract");
    let archive = temp.join("sample.tar");
    write_bytes(&archive, &tar_bytes(&["top/"], &[("top/a.txt", b"aaa")]));
    let out = temp.join("out");
    let report = extract_archive(
        &archive,
        &OpenOptions::default(),
        &request(&out, IntoFolder::Never),
        &ctx(),
    )
    .expect("extract");
    assert_eq!(report.extracted, 1);
    assert_eq!(fs::read(out.join("top/a.txt")).expect("read"), b"aaa");
}

#[test]
fn auto_keeps_single_top_level_directory() {
    let temp = TempDir::new("auto-single");
    let archive = temp.join("photos.tar.gz");
    write_bytes(
        &archive,
        &gzip(&tar_bytes(
            &["photos/"],
            &[("photos/1.jpg", b"j1"), ("photos/2.jpg", b"j2")],
        )),
    );
    let out = temp.join("out");
    let report = extract_archive(
        &archive,
        &OpenOptions::default(),
        &request(&out, IntoFolder::Auto),
        &ctx(),
    )
    .expect("extract");

    assert_eq!(report.extracted, 2);
    assert_eq!(names_in(&out), vec![String::from("photos")]);
    assert_eq!(fs::read(out.join("photos/2.jpg")).expect("read"), b"j2");
    assert!(
        !names_in(&out)
            .iter()
            .any(|name| name.starts_with(".ac-tmp-")),
        "temp directory left behind"
    );
}

#[test]
fn auto_wraps_flat_archives_in_a_folder() {
    let temp = TempDir::new("auto-flat");
    let archive = temp.join("bundle.tar.gz");
    write_bytes(
        &archive,
        &gzip(&tar_bytes(&[], &[("a.txt", b"a"), ("b.txt", b"b")])),
    );
    let out = temp.join("out");
    extract_archive(
        &archive,
        &OpenOptions::default(),
        &request(&out, IntoFolder::Auto),
        &ctx(),
    )
    .expect("extract");

    assert_eq!(names_in(&out), vec![String::from("bundle")]);
    assert_eq!(fs::read(out.join("bundle/a.txt")).expect("read"), b"a");
    assert_eq!(fs::read(out.join("bundle/b.txt")).expect("read"), b"b");
}

#[test]
fn always_and_never_layouts_differ() {
    let temp = TempDir::new("layouts");
    let archive = temp.join("readme.tar");
    write_bytes(
        &archive,
        &tar_bytes(&["docs/"], &[("docs/intro.md", b"hi")]),
    );

    let always = temp.join("always");
    extract_archive(
        &archive,
        &OpenOptions::default(),
        &request(&always, IntoFolder::Always),
        &ctx(),
    )
    .expect("extract always");
    assert_eq!(names_in(&always), vec![String::from("readme")]);
    assert_eq!(
        fs::read(always.join("readme/docs/intro.md")).expect("read"),
        b"hi"
    );

    let never = temp.join("never");
    extract_archive(
        &archive,
        &OpenOptions::default(),
        &request(&never, IntoFolder::Never),
        &ctx(),
    )
    .expect("extract never");
    assert_eq!(names_in(&never), vec![String::from("docs")]);
    assert_eq!(fs::read(never.join("docs/intro.md")).expect("read"), b"hi");
}

#[test]
fn corrupt_tar_header_is_reported_as_corrupt() {
    let temp = TempDir::new("corrupt-tar");
    let mut bytes = tar_bytes(&[], &[("a.txt", b"payload")]);
    bytes[10] ^= 0xFF; // mtime field -> checksum mismatch
    let archive = temp.join("broken.tar");
    write_bytes(&archive, &bytes);

    let err = extract_archive(
        &archive,
        &OpenOptions::default(),
        &request(&temp.join("out"), IntoFolder::Never),
        &ctx(),
    )
    .expect_err("corrupt tar must fail");
    assert_eq!(err.code(), "Corrupt", "{err}");
    assert!(matches!(err, ArchiveError::Corrupt(_)));
}

#[test]
fn truncated_tar_entry_is_reported_as_corrupt() {
    let temp = TempDir::new("truncated-tar");
    let payload = vec![7u8; 4096];
    let mut bytes = tar_bytes(&[], &[("big.bin", &payload)]);
    bytes.truncate(512 + 1024); // header + half of the data
    let archive = temp.join("truncated.tar");
    write_bytes(&archive, &bytes);

    let out = temp.join("out");
    let err = extract_archive(
        &archive,
        &OpenOptions::default(),
        &request(&out, IntoFolder::Never),
        &ctx(),
    )
    .expect_err("truncated tar must fail");
    assert_eq!(err.code(), "Corrupt", "{err}");
    assert!(
        !out.join("big.bin").exists(),
        "partial file must be removed after a corrupt entry"
    );
}

#[test]
fn truncated_targz_is_reported_as_corrupt() {
    let temp = TempDir::new("truncated-targz");
    let payload = vec![9u8; 256 * 1024];
    let mut bytes = gzip(&tar_bytes(&[], &[("big.bin", &payload)]));
    bytes.truncate(bytes.len() / 2);
    let archive = temp.join("truncated.tar.gz");
    write_bytes(&archive, &bytes);

    let err = extract_archive(
        &archive,
        &OpenOptions::default(),
        &request(&temp.join("out"), IntoFolder::Never),
        &ctx(),
    )
    .expect_err("truncated tar.gz must fail");
    assert_eq!(err.code(), "Corrupt", "{err}");
    assert!(matches!(err, ArchiveError::Corrupt(_)));
}

#[test]
fn corrupt_gzip_is_reported_as_corrupt() {
    let temp = TempDir::new("corrupt-gz");
    let mut bytes = gzip(b"hello");
    let len = bytes.len();
    for byte in &mut bytes[len - 6..len - 2] {
        *byte ^= 0xFF; // break the CRC32 trailer
    }
    let archive = temp.join("broken.gz");
    write_bytes(&archive, &bytes);

    let result = extract_archive(
        &archive,
        &OpenOptions::default(),
        &request(&temp.join("out"), IntoFolder::Never),
        &ctx(),
    );
    match result {
        Err(err) => assert_eq!(err.code(), "Corrupt", "{err}"),
        Ok(report) => panic!("corrupt gzip must fail, got {report:?}"),
    }
}

#[test]
fn gzip_with_fname_lists_and_extracts() {
    let temp = TempDir::new("gz-fname");
    let mut bytes = Vec::new();
    {
        let mut encoder = flate2::GzBuilder::new()
            .filename("original.txt".as_bytes().to_vec())
            .mtime(1_700_000_000u32)
            .write(&mut bytes, Compression::new(1));
        encoder.write_all(b"gz payload").expect("write");
        encoder.finish().expect("finish");
    }
    let archive = temp.join("renamed.gz");
    write_bytes(&archive, &bytes);

    let mut reader = open(&archive, &OpenOptions::default()).expect("open gz");
    let entries = reader.list().expect("list");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].path, "original.txt");
    assert_eq!(entries[0].size, 10);
    assert_eq!(entries[0].mtime, Some(1_700_000_000));

    let out = temp.join("out");
    let report = extract_archive(
        &archive,
        &OpenOptions::default(),
        &request(&out, IntoFolder::Never),
        &ctx(),
    )
    .expect("extract gz");
    assert_eq!(report.extracted, 1);
    assert_eq!(
        fs::read(out.join("original.txt")).expect("read"),
        b"gz payload"
    );
}

#[test]
fn path_traversal_entries_are_skipped_with_warnings() {
    let temp = TempDir::new("traversal");
    let archive = temp.join("evil.tar");
    // `Header::set_path` refuses `..`, so the hostile name goes in raw.
    let mut builder_bytes = Vec::new();
    {
        let mut builder = Builder::new(&mut builder_bytes);
        for (raw, data) in [
            (&b"../escape.txt"[..], &b"nope"[..]),
            (&b"ok.txt"[..], &b"yes"[..]),
        ] {
            let mut header = Header::new_gnu();
            header.set_entry_type(EntryType::Regular);
            header.set_size(data.len() as u64);
            header.set_mode(0o644);
            {
                let gnu = header.as_gnu_mut().expect("gnu header");
                gnu.name[..raw.len()].copy_from_slice(raw);
            }
            header.set_cksum();
            builder.append(&header, data).expect("append raw entry");
        }
        builder.finish().expect("finish tar");
    }
    write_bytes(&archive, &builder_bytes);
    let out = temp.join("out");
    let report = extract_archive(
        &archive,
        &OpenOptions::default(),
        &request(&out, IntoFolder::Never),
        &ctx(),
    )
    .expect("extract");

    assert_eq!(report.extracted, 1);
    assert_eq!(report.skipped, 1);
    assert!(report
        .warnings
        .iter()
        .any(|warning| warning.contains("escape.txt")));
    assert!(!temp.join("escape.txt").exists());
    assert!(out.join("ok.txt").exists());
}

#[test]
fn symlink_entries_are_skipped() {
    let temp = TempDir::new("symlink");
    let archive = temp.join("link.tar");
    write_bytes(&archive, &tar_with_symlink("link.txt", "real.txt"));
    let out = temp.join("out");
    let report = extract_archive(
        &archive,
        &OpenOptions::default(),
        &request(&out, IntoFolder::Never),
        &ctx(),
    )
    .expect("extract");
    assert_eq!(report.extracted, 1);
    assert_eq!(report.skipped, 1);
    assert!(report
        .warnings
        .iter()
        .any(|warning| warning.contains("link")));
    assert!(!out.join("link.txt").exists());
    assert_eq!(fs::read(out.join("real.txt")).expect("read"), b"real");
}

#[test]
fn gbk_entry_names_are_decoded() {
    let temp = TempDir::new("gbk");
    // GBK for 中文.txt
    let raw = &[0xD6u8, 0xD0, 0xCE, 0xC4, b'.', b't', b'x', b't'];
    let archive = temp.join("gbk.tar");
    write_bytes(&archive, &tar_with_raw_name(raw, b"gbk payload"));

    let mut reader = open(&archive, &OpenOptions::default()).expect("open");
    let entries = reader.list().expect("list");
    assert_eq!(entries[0].path, "中文.txt");

    let out = temp.join("out");
    extract_archive(
        &archive,
        &OpenOptions::default(),
        &request(&out, IntoFolder::Never),
        &ctx(),
    )
    .expect("extract");
    assert_eq!(
        fs::read(out.join("中文.txt")).expect("read"),
        b"gbk payload"
    );
}

#[test]
fn overwrite_policies_apply_to_tar_entries() {
    let temp = TempDir::new("overwrite");
    let archive = temp.join("dup.tar");
    write_bytes(&archive, &tar_bytes(&[], &[("a.txt", b"first")]));

    let out = temp.join("out");
    extract_archive(
        &archive,
        &OpenOptions::default(),
        &request(&out, IntoFolder::Never),
        &ctx(),
    )
    .expect("first extract");

    let mut rename_req = request(&out, IntoFolder::Never);
    rename_req.overwrite = Overwrite::Rename;
    extract_archive(&archive, &OpenOptions::default(), &rename_req, &ctx())
        .expect("second extract");
    assert_eq!(fs::read(out.join("a (1).txt")).expect("read"), b"first");

    let mut skip_req = request(&out, IntoFolder::Never);
    skip_req.overwrite = Overwrite::Skip;
    let report = extract_archive(&archive, &OpenOptions::default(), &skip_req, &ctx())
        .expect("third extract");
    assert_eq!(report.skipped, 1);
    assert_eq!(report.extracted, 0);
}

#[test]
fn entry_filter_selects_prefixes() {
    let temp = TempDir::new("filter");
    let archive = temp.join("two.tar");
    write_bytes(
        &archive,
        &tar_bytes(&["keep/"], &[("keep/a.txt", b"a"), ("skip.txt", b"s")]),
    );
    let out = temp.join("out");
    let mut req = request(&out, IntoFolder::Never);
    req.entries = Some(vec![String::from("keep")]);
    let report = extract_archive(&archive, &OpenOptions::default(), &req, &ctx()).expect("extract");
    assert_eq!(report.extracted, 1);
    assert!(out.join("keep/a.txt").exists());
    assert!(!out.join("skip.txt").exists());
}

#[test]
fn progress_counts_compressed_bytes() {
    let temp = TempDir::new("progress");
    let payload = vec![3u8; 512 * 1024];
    let archive = temp.join("progress.tar.gz");
    let bytes = gzip(&tar_bytes(&[], &[("blob.bin", &payload)]));
    write_bytes(&archive, &bytes);
    let archive_len = bytes.len() as u64;

    let samples: Mutex<Vec<Progress>> = Mutex::new(Vec::new());
    let cancel = AtomicBool::new(false);
    let sink = |sample: Progress| samples.lock().expect("lock").push(sample);
    let out = temp.join("out");
    let report = extract_archive(
        &archive,
        &OpenOptions::default(),
        &request(&out, IntoFolder::Never),
        &TaskCtx {
            cancel: &cancel,
            on_progress: &sink,
        },
    )
    .expect("extract");
    assert_eq!(report.bytes_written, payload.len() as u64);

    let samples = samples.into_inner().expect("into inner");
    assert!(!samples.is_empty(), "no progress samples");
    let last = samples.last().expect("last sample");
    assert_eq!(
        last.bytes_total, archive_len,
        "total = archive size on disk"
    );
    assert_eq!(last.bytes_done, archive_len, "stream fully consumed");
    assert!(samples
        .windows(2)
        .all(|pair| pair[0].bytes_done <= pair[1].bytes_done));
    assert!(samples
        .iter()
        .all(|sample| sample.bytes_done <= sample.bytes_total));
}

#[test]
fn extraction_can_be_cancelled() {
    let temp = TempDir::new("cancel");
    let payload = vec![1u8; 4 * 1024 * 1024];
    let archive = temp.join("big.tar.gz");
    write_bytes(&archive, &gzip(&tar_bytes(&[], &[("big.bin", &payload)])));

    let cancel = AtomicBool::new(false);
    let out = temp.join("out");
    let err = extract_archive(
        &archive,
        &OpenOptions::default(),
        &request(&out, IntoFolder::Never),
        &TaskCtx {
            cancel: &cancel,
            on_progress: &|_: Progress| {},
        },
    );
    // No cancellation: the run must succeed and produce the payload.
    assert!(err.is_ok(), "{err:?}");

    let cancel = AtomicBool::new(true);
    let out2 = temp.join("out2");
    let err = extract_archive(
        &archive,
        &OpenOptions::default(),
        &request(&out2, IntoFolder::Never),
        &TaskCtx {
            cancel: &cancel,
            on_progress: &|_: Progress| {},
        },
    )
    .expect_err("cancelled extraction must fail");
    assert_eq!(err.code(), "Cancelled", "{err}");
}

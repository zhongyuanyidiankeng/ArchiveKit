//! Acceptance tests for the CLI surface (M0 skeleton + M2a `list` + M2c
//! `list` / `extract` / `create` / `bench`).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const BIN: &str = env!("CARGO_BIN_EXE_ac-cli");

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ac-cli-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn write_sample_zip(path: &Path, files: &[(&str, &[u8])]) {
    let file = std::fs::File::create(path).expect("create sample zip");
    let mut writer = ZipWriter::new(file);
    for (name, data) in files {
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .name(name.as_bytes());
        writer
            .start_file_with_options(options)
            .expect("start entry");
        writer.write_all(data).expect("write entry");
    }
    writer.finish().expect("finish zip");
}

fn run(args: &[&str]) -> Output {
    Command::new(BIN)
        .args(args)
        .output()
        .expect("failed to spawn ac-cli")
}

fn stdout_of(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr_of(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn help_lists_every_subcommand() {
    let out = run(&["--help"]);
    assert!(out.status.success(), "--help must exit 0");
    let stdout = stdout_of(&out);
    for name in ["list", "extract", "create", "bench"] {
        assert!(
            stdout.contains(name),
            "--help is missing `{name}`:\n{stdout}"
        );
    }
}

#[test]
fn list_prints_entries_of_a_zip() {
    let dir = temp_dir("list");
    let archive = dir.join("sample.zip");
    write_sample_zip(&archive, &[("hello.txt", b"hello cli")]);
    let out = run(&["list", archive.to_str().expect("utf8 path")]);
    assert!(
        out.status.success(),
        "list must exit 0, stderr:\n{}",
        stderr_of(&out)
    );
    let stdout = stdout_of(&out);
    assert!(stdout.contains("1 entries"), "stdout:\n{stdout}");
    assert!(stdout.contains("hello.txt"), "stdout:\n{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn list_reports_corrupt_archives_as_corrupt() {
    let dir = temp_dir("corrupt");
    let path = dir.join("corrupt.zip");
    // Keep the ZIP magic so detection says "zip", then break the stream.
    std::fs::write(&path, b"PK\x03\x04not really a zip").expect("write corrupt zip");
    let out = run(&["list", path.to_str().expect("utf8 path")]);
    assert_eq!(out.status.code(), Some(2), "corrupt archive must exit 2");
    assert!(
        stderr_of(&out).contains("Corrupt"),
        "stderr:\n{}",
        stderr_of(&out)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn extract_writes_files_and_reports_counts() {
    let dir = temp_dir("extract");
    let archive = dir.join("sample.zip");
    write_sample_zip(&archive, &[("a.txt", b"aaa"), ("nested/b.txt", b"bbbb")]);
    let out_dir = dir.join("out");
    let out = run(&[
        "extract",
        archive.to_str().expect("utf8 path"),
        out_dir.to_str().expect("utf8 path"),
        "--into-folder",
        "never",
    ]);
    assert!(out.status.success(), "stderr:\n{}", stderr_of(&out));
    let stdout = stdout_of(&out);
    assert!(stdout.contains("extracted 2 files"), "stdout:\n{stdout}");
    assert_eq!(std::fs::read(out_dir.join("a.txt")).expect("a"), b"aaa");
    assert_eq!(
        std::fs::read(out_dir.join("nested/b.txt")).expect("b"),
        b"bbbb"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn create_then_list_tar_gz_roundtrip() {
    let dir = temp_dir("create-targz");
    let input = dir.join("payload");
    std::fs::create_dir_all(&input).expect("input dir");
    std::fs::write(input.join("note.txt"), b"hello tar.gz").expect("write note");
    let archive = dir.join("bundle.tar.gz");

    let out = run(&[
        "create",
        archive.to_str().expect("utf8 path"),
        input.to_str().expect("utf8 path"),
    ]);
    assert!(out.status.success(), "stderr:\n{}", stderr_of(&out));
    assert!(
        stdout_of(&out).contains("created"),
        "stdout:\n{}",
        stdout_of(&out)
    );
    let bytes = std::fs::read(&archive).expect("read archive");
    assert_eq!(&bytes[..2], &[0x1F, 0x8B], "gzip magic");

    let listed = run(&["list", archive.to_str().expect("utf8 path")]);
    assert!(listed.status.success(), "stderr:\n{}", stderr_of(&listed));
    let stdout = stdout_of(&listed);
    assert!(stdout.contains("payload/note.txt"), "stdout:\n{stdout}");

    let out_dir = dir.join("out");
    let extracted = run(&[
        "extract",
        archive.to_str().expect("utf8 path"),
        out_dir.to_str().expect("utf8 path"),
    ]);
    assert!(
        extracted.status.success(),
        "stderr:\n{}",
        stderr_of(&extracted)
    );
    // `--into-folder auto` keeps the single top-level `payload` folder.
    assert_eq!(
        std::fs::read(out_dir.join("payload/note.txt")).expect("roundtrip"),
        b"hello tar.gz"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn create_zip_infers_format_from_extension() {
    let dir = temp_dir("create-zip");
    let input = dir.join("file.txt");
    std::fs::write(&input, b"zip me").expect("write input");
    let archive = dir.join("out.zip");
    let out = run(&[
        "create",
        archive.to_str().expect("utf8 path"),
        input.to_str().expect("utf8 path"),
        "--level",
        "fast",
    ]);
    assert!(out.status.success(), "stderr:\n{}", stderr_of(&out));
    let bytes = std::fs::read(&archive).expect("read zip");
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unknown_extension_without_format_exits_2() {
    let dir = temp_dir("noformat");
    let input = dir.join("file.txt");
    std::fs::write(&input, b"data").expect("write input");
    let out = run(&[
        "create",
        dir.join("out.weird").to_str().expect("utf8 path"),
        input.to_str().expect("utf8 path"),
    ]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr_of(&out).contains("UnsupportedFormat"),
        "stderr:\n{}",
        stderr_of(&out)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bench_prints_throughput() {
    let out = run(&["bench", "--size-mib", "1"]);
    assert!(out.status.success(), "stderr:\n{}", stderr_of(&out));
    let stdout = stdout_of(&out);
    assert!(stdout.contains("MiB/s"), "stdout:\n{stdout}");
    assert!(stdout.contains("level=fast"), "stdout:\n{stdout}");
}

#[test]
fn missing_archive_exits_2_with_io_code() {
    let dir = temp_dir("missing");
    let out = run(&["list", dir.join("nope.zip").to_str().expect("utf8 path")]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr_of(&out).contains("error[Io]"),
        "stderr:\n{}",
        stderr_of(&out)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn create_list_extract_7z_with_password() {
    let dir = temp_dir("sevenz");
    let input = dir.join("payload");
    std::fs::create_dir_all(input.join("sub")).expect("mkdir");
    std::fs::write(input.join("note.txt"), b"hello 7z").expect("write");
    std::fs::write(input.join("sub/zh.txt"), "中文".as_bytes()).expect("write");

    let archive = dir.join("out.7z");
    let out = run(&[
        "create",
        archive.to_str().expect("utf8 path"),
        input.to_str().expect("utf8 path"),
        "--password",
        "s3cret",
        "--encrypt-names",
    ]);
    assert!(out.status.success(), "stderr:\n{}", stderr_of(&out));
    assert!(
        stdout_of(&out).contains("7z"),
        "stdout:\n{}",
        stdout_of(&out)
    );

    // Encrypted names: listing needs the password.
    let out = run(&["list", archive.to_str().expect("utf8 path")]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr_of(&out).contains("error[PasswordRequired]"),
        "stderr:\n{}",
        stderr_of(&out)
    );

    let out = run(&[
        "list",
        archive.to_str().expect("utf8 path"),
        "--password",
        "s3cret",
    ]);
    assert!(out.status.success(), "stderr:\n{}", stderr_of(&out));
    assert!(
        stdout_of(&out).contains("payload/note.txt"),
        "stdout:\n{}",
        stdout_of(&out)
    );

    let dest = dir.join("out");
    let out = run(&[
        "extract",
        archive.to_str().expect("utf8 path"),
        dest.to_str().expect("utf8 path"),
        "--password",
        "wrong",
    ]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr_of(&out).contains("error[WrongPassword]"),
        "stderr:\n{}",
        stderr_of(&out)
    );

    let out = run(&[
        "extract",
        archive.to_str().expect("utf8 path"),
        dest.to_str().expect("utf8 path"),
        "--password",
        "s3cret",
    ]);
    assert!(out.status.success(), "stderr:\n{}", stderr_of(&out));
    assert_eq!(
        std::fs::read(dest.join("payload/note.txt")).expect("roundtrip"),
        b"hello 7z"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

//! Magic-number detection tests: one positive per format + negatives.
use ac_engine::detect::{detect_path, detect_reader, is_gzip, is_tar_block, sniff_bytes};
use ac_engine::FormatKind;
use flate2::write::GzEncoder;
use flate2::Compression;
use std::io::{Cursor, Write};
use std::sync::atomic::{AtomicU32, Ordering};

fn tar_header() -> Vec<u8> {
    let mut b = vec![0u8; 512];
    b[257..262].copy_from_slice(b"ustar");
    b
}

fn gzip(data: &[u8]) -> Vec<u8> {
    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    enc.write_all(data).expect("gzip write");
    enc.finish().expect("gzip finish")
}

#[test]
fn detects_zip_empty_local_and_zip64() {
    assert_eq!(
        sniff_bytes(&[0x50, 0x4B, 0x05, 0x06]),
        Some(FormatKind::Zip)
    );
    assert_eq!(
        sniff_bytes(&[0x50, 0x4B, 0x03, 0x04]),
        Some(FormatKind::Zip)
    );
    assert_eq!(
        sniff_bytes(&[0x50, 0x4B, 0x06, 0x06]),
        Some(FormatKind::Zip)
    );
}

#[test]
fn detects_7z() {
    assert_eq!(
        sniff_bytes(&[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C]),
        Some(FormatKind::SevenZ)
    );
}

#[test]
fn detects_rar4_and_rar5() {
    assert_eq!(
        sniff_bytes(&[0x52, 0x61, 0x72, 0x21, 0x1A, 0x07, 0x00]),
        Some(FormatKind::Rar)
    );
    assert_eq!(
        sniff_bytes(&[0x52, 0x61, 0x72, 0x21, 0x1A, 0x07, 0x01, 0x00]),
        Some(FormatKind::Rar)
    );
}

#[test]
fn detects_gzip_magic() {
    assert!(is_gzip(&[0x1F, 0x8B, 0x08, 0x00]));
    assert_eq!(sniff_bytes(&[0x1F, 0x8B, 0x08, 0x00]), Some(FormatKind::Gz));
}

#[test]
fn detects_tar_via_ustar_offset() {
    let h = tar_header();
    assert!(is_tar_block(&h));
    assert_eq!(sniff_bytes(&h), Some(FormatKind::Tar));
}

#[test]
fn detects_targz_by_inflating_head() {
    let gz = gzip(&tar_header());
    let mut cur = Cursor::new(gz);
    assert_eq!(
        detect_reader(&mut cur).expect("detect"),
        Some(FormatKind::TarGz)
    );
}

#[test]
fn detects_plain_gz() {
    let gz = gzip(b"plain text, not a tar");
    let mut cur = Cursor::new(gz);
    assert_eq!(
        detect_reader(&mut cur).expect("detect"),
        Some(FormatKind::Gz)
    );
}

#[test]
fn rejects_too_short_buffer() {
    assert_eq!(sniff_bytes(&[0x50, 0x4B]), None);
    assert_eq!(sniff_bytes(&[]), None);
}

#[test]
fn rejects_pk_signature_in_the_middle() {
    let mut b = vec![0u8; 512];
    b[300..304].copy_from_slice(&[0x50, 0x4B, 0x03, 0x04]);
    assert_eq!(sniff_bytes(&b), None);
}

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn temp_file(name: &str, contents: &[u8]) -> std::path::PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let path =
        std::env::temp_dir().join(format!("ac_detect_{}_{}_{}", std::process::id(), n, name));
    std::fs::write(&path, contents).expect("write temp");
    path
}

#[test]
fn content_beats_extension_mismatch() {
    // .zip name, but plain text content -> None
    let path = temp_file("fake.zip", b"this is not a zip");
    assert_eq!(detect_path(&path).expect("detect"), None);
    let _ = std::fs::remove_file(&path);

    // .zip name, but real tar content -> Tar (content wins over extension)
    let path = temp_file("reallytar.zip", &tar_header());
    assert_eq!(detect_path(&path).expect("detect"), Some(FormatKind::Tar));
    let _ = std::fs::remove_file(&path);
}

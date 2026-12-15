//! M2c API probe for `tar` 0.4.46 + `flate2` 1.1.11 gzip surfaces.
//!
//! Run with: cargo run -p ac-engine --example tar_probe
//! Prints what was verified; exits non-zero on the first unexpected behaviour.

use std::io::{Cursor, Read, Write};

use flate2::read::MultiGzDecoder;
use flate2::write::GzEncoder;
use flate2::{Compression, GzBuilder};
use tar::{Archive, Builder, EntryType, Header};

fn main() {
    let mut gz = Vec::new();
    {
        let enc = GzEncoder::new(&mut gz, Compression::new(6));
        let mut enc = enc;
        enc.write_all(b"hello gz").expect("write gz");
        enc.finish().expect("finish gz");
    }
    println!("gz magic = {:02X?}", &gz[..2]);
    {
        let mut dec = MultiGzDecoder::new(Cursor::new(&gz));
        let mut out = String::new();
        dec.read_to_string(&mut out).expect("read gz");
        assert_eq!(out, "hello gz");
        assert!(dec.header().is_some(), "gz header available");
        println!("gz header = {:?}", dec.header().map(|h| h.mtime()));
    }

    let mut named = Vec::new();
    {
        let mut enc = GzBuilder::new()
            .filename("inner.txt".as_bytes().to_vec())
            .mtime(1_700_000_000u32)
            .write(&mut named, Compression::new(1));
        enc.write_all(b"abc").expect("write named gz");
        enc.finish().expect("finish named gz");
    }
    {
        let mut dec = MultiGzDecoder::new(Cursor::new(&named));
        let mut probe = [0u8; 1];
        let _ = dec.read(&mut probe).expect("read named gz");
        let h = dec.header().expect("named header");
        println!(
            "named gz: filename={:?} mtime={}",
            h.filename()
                .map(|f| String::from_utf8_lossy(f).into_owned()),
            h.mtime()
        );
    }

    // ---- tar writing: plain + long GNU name ----
    let mut tar_bytes = Vec::new();
    {
        let mut builder = Builder::new(&mut tar_bytes);
        let mut header = Header::new_gnu();
        header.set_size(5);
        header.set_mode(0o644);
        header.set_mtime(1_700_000_000);
        header.set_entry_type(EntryType::Regular);
        header.set_path("a.txt").expect("set path");
        header.set_cksum();
        builder
            .append(&header, &b"hello"[..])
            .expect("append a.txt");

        builder.finish().expect("finish tar");
    }
    println!(
        "tar magic at 257 = {:?}",
        String::from_utf8_lossy(&tar_bytes[257..262])
    );

    let mut archive = Archive::new(Cursor::new(&tar_bytes));
    let mut names = Vec::new();
    for entry in archive.entries().expect("entries") {
        let entry = entry.expect("entry");
        names.push((
            String::from_utf8_lossy(&entry.path_bytes()).into_owned(),
            entry.size(),
            entry.header().entry_type(),
        ));
    }
    println!("entries = {names:?}");
    assert_eq!(names.len(), 1, "one entry expected");
    assert_eq!(names[0].0, "a.txt");
    assert_eq!(names[0].1, 5);
    assert_eq!(names[0].2, EntryType::Regular);

    // long name manual GNU longname emission
    let long_name: String = "deep/".repeat(30) + "file.txt";
    let mut long_tar = Vec::new();
    {
        let mut builder = Builder::new(&mut long_tar);
        let mut long_header = Header::new_gnu();
        let payload = format!("{long_name}\0").into_bytes();
        long_header.set_size(payload.len() as u64);
        long_header.set_entry_type(EntryType::GNULongName);
        long_header
            .set_path("././@LongLink")
            .expect("longlink path");
        long_header.set_cksum();
        builder
            .append(&long_header, Cursor::new(payload))
            .expect("append longname");

        let mut header = Header::new_gnu();
        header.set_size(2);
        header.set_mode(0o644);
        header.set_entry_type(EntryType::Regular);
        {
            let gnu = header.as_gnu_mut().expect("gnu header");
            let bytes = long_name.as_bytes();
            let n = bytes.len().min(gnu.name.len());
            gnu.name[..n].copy_from_slice(&bytes[..n]);
        }
        header.set_cksum();
        builder.append(&header, &b"ok"[..]).expect("append file");
        builder.finish().expect("finish long tar");
    }
    let mut archive = Archive::new(Cursor::new(&long_tar));
    let mut found = Vec::new();
    for entry in archive.entries().expect("entries") {
        let entry = entry.expect("entry");
        found.push(String::from_utf8_lossy(&entry.path_bytes()).into_owned());
    }
    println!("long name entries = {found:?}");
    assert_eq!(found, vec![long_name.clone()], "gnu longname round-trip");

    // ---- truncation behaviour ----
    let mut archive = Archive::new(Cursor::new(&tar_bytes[..tar_bytes.len() / 2]));
    let mut short = 0usize;
    for entry in archive.entries().expect("entries") {
        let mut entry = entry.expect("entry");
        let mut buf = Vec::new();
        let read = entry.read_to_end(&mut buf).expect("read entry");
        short = read;
    }
    println!("truncated tar read {short} bytes without error (caller must compare sizes)");

    let mut short_gz = named.clone();
    short_gz.truncate(named.len() / 2);
    let mut dec = MultiGzDecoder::new(Cursor::new(short_gz));
    let mut sink = Vec::new();
    let err = dec.read_to_end(&mut sink).unwrap_err();
    println!("truncated gz error = {err:?}");

    println!("TAR PROBE: PASS");
}

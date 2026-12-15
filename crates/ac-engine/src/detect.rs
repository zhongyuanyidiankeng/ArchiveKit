//! Magic-number format detection (§5.2). Content wins over file extension.

use crate::{ArchiveError, FormatKind};
use std::fs::File;
use std::io::{self, BufReader, Cursor, Read};
use std::path::Path;

/// Tar stores its `ustar` magic at this offset inside the first 512-byte block.
pub const TAR_MAGIC_OFFSET: usize = 257;
const TAR_MAGIC: &[u8; 5] = b"ustar";
/// Enough bytes to cover the deepest magic we look at (tar @ 257).
const SNIFF_LEN: usize = 512;

/// `true` if `buf` looks like a tar block (`ustar` at offset 257).
pub fn is_tar_block(buf: &[u8]) -> bool {
    buf.len() >= TAR_MAGIC_OFFSET + TAR_MAGIC.len()
        && &buf[TAR_MAGIC_OFFSET..TAR_MAGIC_OFFSET + TAR_MAGIC.len()] == TAR_MAGIC
}

/// `true` if `buf` starts with the gzip magic `1F 8B`.
pub fn is_gzip(buf: &[u8]) -> bool {
    buf.len() >= 2 && buf[0] == 0x1F && buf[1] == 0x8B
}

/// Classify an already-read header by magic alone.
///
/// A gzip header reports [`FormatKind::Gz`] because distinguishing `.tar.gz`
/// needs inflation — use [`detect_reader`] for that.
pub fn sniff_bytes(head: &[u8]) -> Option<FormatKind> {
    if head.starts_with(b"PK\x03\x04")
        || head.starts_with(b"PK\x05\x06")
        || head.starts_with(b"PK\x06\x06")
        || head.starts_with(b"PK\x06\x07")
        || head.starts_with(b"PK\x07\x08")
    {
        return Some(FormatKind::Zip);
    }
    if head.starts_with(b"7z\xBC\xAF\x27\x1C") {
        return Some(FormatKind::SevenZ);
    }
    if head.starts_with(b"Rar!\x1A\x07\x00") || head.starts_with(b"Rar!\x1A\x07\x01\x00") {
        return Some(FormatKind::Rar);
    }
    if is_gzip(head) {
        return Some(FormatKind::Gz);
    }
    if is_tar_block(head) {
        return Some(FormatKind::Tar);
    }
    None
}

/// Detect from any reader by sniffing the header. For gzip inputs the first
/// 512 bytes are inflated to tell `.tar.gz` from a bare `.gz`.
pub fn detect_reader<R: Read>(reader: &mut R) -> io::Result<Option<FormatKind>> {
    let mut head = vec![0u8; SNIFF_LEN];
    let n = read_up_to(reader, &mut head)?;
    head.truncate(n);
    if head.is_empty() {
        return Ok(None);
    }

    if is_gzip(&head) {
        let chain = Cursor::new(head).chain(reader);
        let inner = inflate_head(chain, SNIFF_LEN)?;
        let kind = if is_tar_block(&inner) {
            FormatKind::TarGz
        } else {
            FormatKind::Gz
        };
        return Ok(Some(kind));
    }

    Ok(sniff_bytes(&head))
}

/// Detect a file's format by opening and sniffing it. The extension is ignored.
pub fn detect_path(path: &Path) -> Result<Option<FormatKind>, ArchiveError> {
    let file = File::open(path).map_err(map_io)?;
    let mut reader = BufReader::new(file);
    detect_reader(&mut reader).map_err(map_io)
}

/// Sniffing a gzip stream inflates its first block, so a broken payload or
/// checksum here is a corrupt archive (not an OS failure).
fn map_io(err: io::Error) -> ArchiveError {
    match err.kind() {
        io::ErrorKind::PermissionDenied => ArchiveError::PermissionDenied(err.to_string()),
        io::ErrorKind::InvalidData | io::ErrorKind::InvalidInput | io::ErrorKind::UnexpectedEof => {
            ArchiveError::Corrupt(err.to_string())
        }
        _ => ArchiveError::Io(err.to_string()),
    }
}

/// Fill `buf` as far as possible, tolerating a short read at EOF.
fn read_up_to<R: Read>(reader: &mut R, buf: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        match reader.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(ref e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(filled)
}

/// Inflate up to `want` bytes from a gzip stream.
fn inflate_head<R: Read>(src: R, want: usize) -> io::Result<Vec<u8>> {
    let mut decoder = flate2::read::GzDecoder::new(src);
    let mut out = vec![0u8; want];
    let mut filled = 0;
    while filled < want {
        match decoder.read(&mut out[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(ref e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    out.truncate(filled);
    Ok(out)
}

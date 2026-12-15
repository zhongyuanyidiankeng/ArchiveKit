//! Archive entry-name decoding (§5.4 ZIP encoding rules).
//!
//! Decoding order, matching the plan:
//! 1. UTF-8 language-encoding flag set -> UTF-8 (lossy if the flag lies).
//! 2. No flag -> strict UTF-8, then strict GBK (`encoding_rs`), then CP437.
//!
//! `OpenOptions::filename_encoding` (see `crate::OpenOptions`) forces one
//! encoding for every entry. Supported labels are the WHATWG encoding labels
//! understood by `encoding_rs` plus CP437 aliases (`cp437`, `ibm437`, `437`),
//! which `encoding_rs` does not implement; CP437 uses the table below (extracted
//! from Python's `cp437` codec in M2a, not from memory).

use crate::error::ArchiveError;

/// CP437 code points for bytes 0x80..=0xFF (0x00..=0x7F map to ASCII).
const CP437_HIGH: [u16; 128] = [
    0x00C7, 0x00FC, 0x00E9, 0x00E2, 0x00E4, 0x00E0, 0x00E5, 0x00E7, 0x00EA, 0x00EB, 0x00E8, 0x00EF,
    0x00EE, 0x00EC, 0x00C4, 0x00C5, 0x00C9, 0x00E6, 0x00C6, 0x00F4, 0x00F6, 0x00F2, 0x00FB, 0x00F9,
    0x00FF, 0x00D6, 0x00DC, 0x00A2, 0x00A3, 0x00A5, 0x20A7, 0x0192, 0x00E1, 0x00ED, 0x00F3, 0x00FA,
    0x00F1, 0x00D1, 0x00AA, 0x00BA, 0x00BF, 0x2310, 0x00AC, 0x00BD, 0x00BC, 0x00A1, 0x00AB, 0x00BB,
    0x2591, 0x2592, 0x2593, 0x2502, 0x2524, 0x2561, 0x2562, 0x2556, 0x2555, 0x2563, 0x2551, 0x2557,
    0x255D, 0x255C, 0x255B, 0x2510, 0x2514, 0x2534, 0x252C, 0x251C, 0x2500, 0x253C, 0x255E, 0x255F,
    0x255A, 0x2554, 0x2569, 0x2566, 0x2560, 0x2550, 0x256C, 0x2567, 0x2568, 0x2564, 0x2565, 0x2559,
    0x2558, 0x2552, 0x2553, 0x256B, 0x256A, 0x2518, 0x250C, 0x2588, 0x2584, 0x258C, 0x2590, 0x2580,
    0x03B1, 0x00DF, 0x0393, 0x03C0, 0x03A3, 0x03C3, 0x00B5, 0x03C4, 0x03A6, 0x0398, 0x03A9, 0x03B4,
    0x221E, 0x03C6, 0x03B5, 0x2229, 0x2261, 0x00B1, 0x2265, 0x2264, 0x2320, 0x2321, 0x00F7, 0x2248,
    0x00B0, 0x2219, 0x00B7, 0x221A, 0x207F, 0x00B2, 0x25A0, 0x00A0,
];

/// Decode CP437 bytes; every byte is valid, so this never fails.
pub fn decode_cp437(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for &byte in bytes {
        if byte < 0x80 {
            out.push(byte as char);
        } else {
            let cp = CP437_HIGH[usize::from(byte - 0x80)];
            out.push(char::from_u32(u32::from(cp)).unwrap_or('\u{FFFD}'));
        }
    }
    out
}

/// A forced filename encoding, resolved once at `open()` time.
#[derive(Debug, Clone, Copy)]
pub enum NameEncoding {
    Utf8,
    Cp437,
    /// Any WHATWG encoding label supported by `encoding_rs`.
    Codec(&'static encoding_rs::Encoding),
}

impl NameEncoding {
    /// Resolve an `OpenOptions::filename_encoding` label.
    pub fn resolve(label: &str) -> Result<Self, ArchiveError> {
        let normalised = label.trim().to_ascii_lowercase();
        match normalised.as_str() {
            "utf-8" | "utf8" | "utf_8" => Ok(NameEncoding::Utf8),
            "cp437" | "cp-437" | "ibm437" | "ibm-437" | "437" | "dos" => Ok(NameEncoding::Cp437),
            _ => match encoding_rs::Encoding::for_label(normalised.as_bytes()) {
                Some(codec) => Ok(NameEncoding::Codec(codec)),
                None => Err(ArchiveError::UnsupportedMethod(format!(
                    "unknown filename encoding: {label}"
                ))),
            },
        }
    }
}

/// Filename decoder configured from `OpenOptions`.
#[derive(Debug, Clone, Copy, Default)]
pub struct FilenameDecoder {
    forced: Option<NameEncoding>,
}

impl FilenameDecoder {
    /// Build a decoder from an optional forced encoding label.
    pub fn from_override(label: Option<&str>) -> Result<Self, ArchiveError> {
        match label {
            Some(label) => Ok(Self {
                forced: Some(NameEncoding::resolve(label)?),
            }),
            None => Ok(Self::default()),
        }
    }

    /// Decode one raw entry name.
    pub fn decode_name(&self, raw: &[u8], utf8_flag: bool) -> String {
        if let Some(forced) = self.forced {
            return match forced {
                NameEncoding::Utf8 => String::from_utf8_lossy(raw).into_owned(),
                NameEncoding::Cp437 => decode_cp437(raw),
                NameEncoding::Codec(codec) => decode_with(codec, raw),
            };
        }
        if utf8_flag {
            return String::from_utf8_lossy(raw).into_owned();
        }
        if let Ok(text) = std::str::from_utf8(raw) {
            return text.to_owned();
        }
        if let Some(text) = decode_strict(encoding_rs::GBK, raw) {
            return text;
        }
        decode_cp437(raw)
    }
}

/// Decode with `encoding_rs`, replacing invalid sequences instead of failing.
fn decode_with(codec: &'static encoding_rs::Encoding, raw: &[u8]) -> String {
    codec.decode_without_bom_handling(raw).0.into_owned()
}

/// Decode with `encoding_rs`; `None` if any byte sequence was invalid.
fn decode_strict(codec: &'static encoding_rs::Encoding, raw: &[u8]) -> Option<String> {
    let (text, had_errors) = codec.decode_without_bom_handling(raw);
    if had_errors {
        None
    } else {
        Some(text.into_owned())
    }
}

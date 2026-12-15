//! Unified error model.
//!
//! The 11 variants and their [`ArchiveError::code`] strings are the single
//! source of truth shared with the frontend (`apps/desktop/src/api/contract.ts`
//! `ErrorCode`). Do not rename a variant or a code string without updating
//! `contract.ts` in the same commit.

/// Every failure surfaced by the engine.
#[derive(Debug, thiserror::Error)]
pub enum ArchiveError {
    /// Container format is recognised but not supported by this build.
    #[error("unsupported format: {0}")]
    UnsupportedFormat(String),
    /// Container format is supported, the compression/encryption method is not.
    #[error("unsupported method: {0}")]
    UnsupportedMethod(String),
    /// Archive is encrypted and no password was supplied.
    #[error("password required")]
    PasswordRequired,
    /// Password was supplied but rejected by the archive.
    #[error("wrong password")]
    WrongPassword,
    /// Archive structure or checksum is broken.
    #[error("corrupt archive: {0}")]
    Corrupt(String),
    /// Anti-bomb / entry-count / ratio guard tripped.
    #[error("limit exceeded: {0}")]
    LimitExceeded(String),
    /// Target volume ran out of space.
    #[error("disk full: {0}")]
    DiskFull(String),
    /// OS refused access to a path.
    #[error("permission denied: {0}")]
    PermissionDenied(String),
    /// Generic IO failure.
    #[error("io error: {0}")]
    Io(String),
    /// Operation was cancelled by the user.
    #[error("cancelled")]
    Cancelled,
    /// Bug or unimplemented path; always reported, never silently swallowed.
    #[error("internal error: {0}")]
    Internal(String),
}

impl ArchiveError {
    /// Stable, machine-readable code. Must match `ErrorCode` in `contract.ts`.
    pub fn code(&self) -> &'static str {
        match self {
            ArchiveError::UnsupportedFormat(_) => "UnsupportedFormat",
            ArchiveError::UnsupportedMethod(_) => "UnsupportedMethod",
            ArchiveError::PasswordRequired => "PasswordRequired",
            ArchiveError::WrongPassword => "WrongPassword",
            ArchiveError::Corrupt(_) => "Corrupt",
            ArchiveError::LimitExceeded(_) => "LimitExceeded",
            ArchiveError::DiskFull(_) => "DiskFull",
            ArchiveError::PermissionDenied(_) => "PermissionDenied",
            ArchiveError::Io(_) => "Io",
            ArchiveError::Cancelled => "Cancelled",
            ArchiveError::Internal(_) => "Internal",
        }
    }
}

impl From<std::io::Error> for ArchiveError {
    fn from(err: std::io::Error) -> Self {
        ArchiveError::Io(err.to_string())
    }
}

/// Map a raw [`std::io::Error`] onto [`ArchiveError`], keeping the stable
/// `DiskFull` / `PermissionDenied` codes (§5.5).
pub fn map_io(err: std::io::Error) -> ArchiveError {
    use std::io::ErrorKind;
    match err.kind() {
        ErrorKind::PermissionDenied => ArchiveError::PermissionDenied(err.to_string()),
        ErrorKind::NotFound => ArchiveError::Io(err.to_string()),
        ErrorKind::InvalidData => ArchiveError::Corrupt(err.to_string()),
        _ => {
            // ENOSPC (39) / ERROR_DISK_FULL (112) are not a stable `ErrorKind`.
            if matches!(err.raw_os_error(), Some(39) | Some(112)) {
                ArchiveError::DiskFull(err.to_string())
            } else {
                ArchiveError::Io(err.to_string())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ArchiveError;

    /// Every code string that the frontend `ErrorCode` union declares.
    const EXPECTED_CODES: [&str; 11] = [
        "UnsupportedFormat",
        "UnsupportedMethod",
        "PasswordRequired",
        "WrongPassword",
        "Corrupt",
        "LimitExceeded",
        "DiskFull",
        "PermissionDenied",
        "Io",
        "Cancelled",
        "Internal",
    ];

    fn sample_errors() -> Vec<ArchiveError> {
        vec![
            ArchiveError::UnsupportedFormat("rar5-solid".into()),
            ArchiveError::UnsupportedMethod("ppmd".into()),
            ArchiveError::PasswordRequired,
            ArchiveError::WrongPassword,
            ArchiveError::Corrupt("bad crc".into()),
            ArchiveError::LimitExceeded("ratio 1200:1".into()),
            ArchiveError::DiskFull("C:".into()),
            ArchiveError::PermissionDenied("C:/Windows".into()),
            ArchiveError::Io("unexpected eof".into()),
            ArchiveError::Cancelled,
            ArchiveError::Internal("not implemented".into()),
        ]
    }

    #[test]
    fn all_eleven_codes_are_covered_and_stable() {
        let actual: Vec<&str> = sample_errors().iter().map(ArchiveError::code).collect();
        assert_eq!(actual, EXPECTED_CODES.to_vec());
    }

    #[test]
    fn io_error_maps_to_io_code() {
        let err = std::io::Error::new(std::io::ErrorKind::NotFound, "missing");
        assert_eq!(ArchiveError::from(err).code(), "Io");
    }
}

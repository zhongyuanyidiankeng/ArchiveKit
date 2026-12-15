//! Anti-bomb / disk-space guard tests.
use ac_engine::limits::{available_space, Limits, MAX_ENTRIES, WRITE_TOLERANCE_BYTES};
use ac_engine::ArchiveError;

#[test]
fn entry_count_boundary() {
    let l = Limits::default();
    assert!(l.check_entry_count(0).is_ok());
    assert!(l.check_entry_count(MAX_ENTRIES).is_ok());
    assert!(matches!(
        l.check_entry_count(MAX_ENTRIES + 1),
        Err(ArchiveError::LimitExceeded(_))
    ));
}

#[test]
fn declared_ten_actual_hundred_exceeds_tolerance() {
    let l = Limits::default();
    let _ = WRITE_TOLERANCE_BYTES;
    assert!(matches!(
        l.check_entry_write(10, 100),
        Err(ArchiveError::LimitExceeded(_))
    ));
    // exactly at the tolerance edge is still accepted
    assert!(l.check_entry_write(10, 10 + WRITE_TOLERANCE_BYTES).is_ok());
}

#[test]
fn compression_ratio_guard() {
    let l = Limits::default();
    // > 1000:1 AND > 1 GB -> LimitExceeded
    assert!(matches!(
        l.check_ratio(1_000_000, 1_500_000_000),
        Err(ArchiveError::LimitExceeded(_))
    ));
    // > 1000:1 but under 1 GB -> allowed
    assert!(l.check_ratio(1_000, 2_000_000).is_ok());
    // over 1 GB but low ratio -> allowed
    assert!(l.check_ratio(2_000_000_000, 2_500_000_000).is_ok());
}

#[test]
fn disk_reserve_guard() {
    let l = Limits::default();
    let dir = std::env::temp_dir();
    let avail = available_space(&dir).expect("available space");
    assert!(avail > 0);
    // Asking for all currently-available space leaves less than the reserve.
    assert!(matches!(
        l.ensure_disk_space(&dir, avail),
        Err(ArchiveError::DiskFull(_))
    ));
    // A zero-byte request passes when the volume has more than the reserve free.
    if avail > l.disk_reserve {
        assert!(l.ensure_disk_space(&dir, 0).is_ok());
    }
}

//! Progress throttling + CountingReader tests.
use ac_engine::progress::{CountingReader, ThrottledProgress};
use ac_engine::Progress;
use std::cell::RefCell;
use std::io::{Cursor, Read};
use std::time::{Duration, Instant};

#[test]
fn throttle_caps_and_flushes_final() {
    let seen: RefCell<Vec<u64>> = RefCell::new(Vec::new());
    let mut tp = ThrottledProgress::new(|p: Progress| seen.borrow_mut().push(p.bytes_done));
    let base = Instant::now();
    for i in 0..1000u64 {
        tp.emit_at(
            base + Duration::from_millis(i),
            Progress {
                bytes_done: i,
                bytes_total: 1000,
                current: None,
            },
        );
    }
    let periodic = seen.borrow().len();
    assert!(periodic >= 1, "expected at least one periodic emit");
    assert!(periodic <= 20, "throttle emitted {periodic} times in ~1s");

    // The final value must be force-delivered.
    tp.finish(Progress {
        bytes_done: 999,
        bytes_total: 1000,
        current: None,
    });
    let last = *seen.borrow().last().expect("some emissions");
    assert_eq!(last, 999);
}

#[test]
fn counting_reader_counts_bytes() {
    let data = b"hello world!!".to_vec();
    let mut reader = CountingReader::new(Cursor::new(data.clone()));
    let mut out = Vec::new();
    reader.read_to_end(&mut out).expect("read");
    assert_eq!(out, data);
    assert_eq!(reader.count(), data.len() as u64);
}

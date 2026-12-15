//! Progress throttling and read accounting (§5.1 `TaskCtx`; §5.4 `CountingReader`).

use crate::Progress;
use std::io::{self, Read};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Minimum spacing between progress pushes (=> at most 20 per second).
const MIN_INTERVAL: Duration = Duration::from_millis(50);

/// Rate-limiting wrapper around a progress callback: coalesces bursts to at
/// most one push per [`MIN_INTERVAL`], and guarantees the final sample is
/// delivered via [`ThrottledProgress::finish`].
pub struct ThrottledProgress<F> {
    sink: F,
    interval: Duration,
    last_emit: Option<Instant>,
    pending: Option<Progress>,
}

impl<F: FnMut(Progress)> ThrottledProgress<F> {
    /// Build with the default 50 ms interval (<= 20 pushes/second).
    pub fn new(sink: F) -> Self {
        Self::with_interval(sink, MIN_INTERVAL)
    }

    /// Build with a custom minimum interval.
    pub fn with_interval(sink: F, interval: Duration) -> Self {
        Self {
            sink,
            interval,
            last_emit: None,
            pending: None,
        }
    }

    /// Offer a progress sample; it is pushed only if the interval has elapsed.
    pub fn emit(&mut self, progress: Progress) {
        self.emit_at(Instant::now(), progress);
    }

    /// Time-injectable variant of [`ThrottledProgress::emit`] (used by tests).
    pub fn emit_at(&mut self, now: Instant, progress: Progress) {
        self.pending = Some(progress);
        let ready = match self.last_emit {
            None => true,
            Some(last) => now.saturating_duration_since(last) >= self.interval,
        };
        if ready {
            self.last_emit = Some(now);
            if let Some(p) = self.pending.take() {
                (self.sink)(p);
            }
        }
    }

    /// Force-deliver the final sample (ignores throttling).
    pub fn finish(&mut self, progress: Progress) {
        self.pending = None;
        (self.sink)(progress);
    }
}

/// A [`Read`] adapter that counts how many bytes have been read through it.
///
/// The counter is kept both as a plain `u64` (for the owner) and in an
/// [`Arc<AtomicU64>`] handle ([`CountingReader::counter`]), so a streaming
/// backend can report "compressed bytes consumed / archive size" while the
/// decoder that owns the reader is buried inside another type
/// (e.g. `tar::Archive<MultiGzDecoder<CountingReader<..>>>`).
pub struct CountingReader<R> {
    inner: R,
    count: u64,
    shared: Arc<AtomicU64>,
}

impl<R> CountingReader<R> {
    /// Wrap `inner`; the counter starts at zero.
    pub fn new(inner: R) -> Self {
        Self {
            inner,
            count: 0,
            shared: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Bytes read so far.
    pub fn count(&self) -> u64 {
        self.count
    }

    /// Shared handle updated on every read (safe to move into the decoder).
    pub fn counter(&self) -> Arc<AtomicU64> {
        Arc::clone(&self.shared)
    }

    /// Consume the wrapper and return the inner reader.
    pub fn into_inner(self) -> R {
        self.inner
    }
}

impl<R: Read> Read for CountingReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.count += n as u64;
        self.shared.fetch_add(n as u64, Ordering::Relaxed);
        Ok(n)
    }
}

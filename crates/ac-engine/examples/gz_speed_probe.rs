use std::io::Write;
use std::time::Instant;

fn main() {
    let chunk = vec![0u8; 256 * 1024];
    for level in [1u32, 6] {
        let started = Instant::now();
        let mut out = Vec::new();
        let mut enc = flate2::write::GzEncoder::new(&mut out, flate2::Compression::new(level));
        for _ in 0..1024 {
            enc.write_all(&chunk).expect("write");
        }
        enc.finish().expect("finish");
        let secs = started.elapsed().as_secs_f64();
        println!(
            "level {level}: {} MiB in {:.2}s = {:.1} MiB/s, out {} bytes",
            (1024.0 * 256.0 / 1024.0),
            secs,
            256.0 / secs,
            out.len()
        );
    }
}

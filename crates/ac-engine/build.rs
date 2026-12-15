//! Work around `unrar_sys` 0.5.8 missing `advapi32` on Windows.
//!
//! `unrar_sys` links only `powrprof` and `shell32` from its own build script, but
//! the bundled RARLAB C++ sources (pathfn/system/extinfo/crypt) also call
//! registry, token and `CryptGenRandom` APIs from `advapi32`, so MSVC fails with
//! LNK2019 unresolved externals. Emitting the link flag here applies to the
//! ac-engine lib, bins and integration tests, and propagates through the rlib
//! metadata to downstream binaries such as `ac-cli`. Cargo does not forward
//! build-script link flags to examples of the same package, so
//! `examples/rar_probe.rs` declares `advapi32` itself.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var_os("CARGO_FEATURE_RAR_UNRAR").is_some()
    {
        println!("cargo:rustc-link-lib=advapi32");
    }
}

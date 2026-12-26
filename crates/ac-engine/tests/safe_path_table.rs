//! Table-driven path-traversal / sanitisation tests (>= 30 cases).
use ac_engine::safe_path::{self, safe_join, safe_join_notifying, SkipReason, WarningSink};
use std::cell::Cell;
use std::path::{Component, Path};

const ROOT: &str = "C:/dest";

struct MockSink {
    count: Cell<u32>,
}

impl MockSink {
    fn new() -> Self {
        Self {
            count: Cell::new(0),
        }
    }
    fn count(&self) -> u32 {
        self.count.get()
    }
}

impl WarningSink for MockSink {
    fn warn(&self, _reason: SkipReason) {
        self.count.set(self.count.get() + 1);
    }
}

enum Expected {
    Ok(&'static str),
    Skip,
}

fn rel_string(out: &Path) -> String {
    let root = Path::new(ROOT);
    let rel = out
        .strip_prefix(root)
        .expect("result must be under dest_root");
    rel.components()
        .map(|c| match c {
            Component::Normal(s) => s.to_string_lossy().into_owned(),
            other => format!("<non-normal:{other:?}>"),
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn assert_ok_invariants(out: &Path) {
    let root = Path::new(ROOT);
    assert!(out.starts_with(root));
    let rel = out.strip_prefix(root).expect("strip prefix");
    for comp in rel.components() {
        match comp {
            Component::Normal(s) => assert!(!s.is_empty(), "empty segment in {out:?}"),
            other => panic!("non-normal component {other:?} in {out:?}"),
        }
    }
}

const TABLE: &[(&str, Expected)] = &[
    ("../etc/passwd", Expected::Skip),
    ("a/../../b", Expected::Skip),
    ("/abs/path", Expected::Skip),
    (r"C:\Windows\x", Expected::Skip),
    ("C:relative", Expected::Skip),
    (r"\\srv\share\x", Expected::Skip),
    (r"\\?\C:\x", Expected::Skip),
    ("CON", Expected::Ok("_CON")),
    ("con.txt", Expected::Ok("_con.txt")),
    ("NUL", Expected::Ok("_NUL")),
    ("COM1.log", Expected::Ok("_COM1.log")),
    ("LPT9", Expected::Ok("_LPT9")),
    ("aux.", Expected::Ok("_aux")),
    ("a ", Expected::Ok("a")),
    ("a.txt:stream", Expected::Ok("a.txt_stream")),
    ("a:b", Expected::Skip),
    ("a//b", Expected::Ok("a/b")),
    ("./a", Expected::Ok("a")),
    ("a/./b", Expected::Ok("a/b")),
    ("..", Expected::Skip),
    (".", Expected::Skip),
    ("", Expected::Skip),
    ("中文/emoji😀", Expected::Ok("中文/emoji😀")),
    ("a\u{0}b", Expected::Ok("a_b")),
    (r"a\b\c", Expected::Ok("a/b/c")),
    ("a:/b", Expected::Skip),
    ("a/../CON", Expected::Skip),
    ("x/..", Expected::Skip),
    ("a/", Expected::Ok("a")),
    ("nul.TXT", Expected::Ok("_nul.TXT")),
    ("...", Expected::Skip),
    ("a*b?c<d>e|f\"g", Expected::Ok("a_b_c_d_e_f_g")),
];

#[test]
fn table_has_at_least_thirty_cases() {
    assert!(TABLE.len() >= 30, "table has {} cases", TABLE.len());
}

#[test]
fn table_expectations_hold() {
    let root = Path::new(ROOT);
    for (input, expected) in TABLE {
        match expected {
            Expected::Ok(exp_rel) => {
                let out = safe_join(root, input)
                    .unwrap_or_else(|r| panic!("expected Ok for {input:?}, got Skip({r:?})"));
                assert_ok_invariants(&out);
                assert_eq!(rel_string(&out), *exp_rel, "input {input:?}");
            }
            Expected::Skip => {
                let sink = MockSink::new();
                let notified = safe_join_notifying(root, input, &sink);
                assert!(notified.is_none(), "expected Skip for {input:?}");
                assert_eq!(sink.count(), 1, "exactly one warning for {input:?}");
                assert!(
                    safe_join(root, input).is_err(),
                    "direct call must Err for {input:?}"
                );
            }
        }
    }
}

#[test]
fn oversized_segment_is_skipped() {
    let root = Path::new(ROOT);
    let seg = "a".repeat(256);
    let sink = MockSink::new();
    assert!(safe_join_notifying(root, &seg, &sink).is_none());
    assert_eq!(sink.count(), 1);
    assert!(matches!(
        safe_join(root, &seg),
        Err(SkipReason::NameTooLong(_))
    ));
}

#[test]
fn oversized_total_path_is_skipped() {
    let root = Path::new(ROOT);
    let long = "ab/".repeat(12_000); // ~36k chars, way past 32767
    assert!(matches!(
        safe_join(root, &long),
        Err(SkipReason::PathTooLong(_))
    ));
}

#[test]
fn device_name_variants_are_prefixed() {
    let root = Path::new(ROOT);
    for name in ["CON", "con", "PRN", "AUX", "NUL", "com9", "Lpt1.txt"] {
        let out = safe_join(root, name).expect("should sanitise, not skip");
        assert!(rel_string(&out).starts_with('_'), "{name} -> {out:?}");
    }
}

#[cfg(windows)]
#[test]
fn to_verbatim_resolves_relative_paths_and_preserves_unc() {
    let relative = Path::new("out/child");
    let absolute = std::path::absolute(relative).unwrap();
    assert_eq!(
        safe_path::to_verbatim(relative),
        safe_path::to_verbatim(&absolute)
    );
    assert_eq!(
        safe_path::to_verbatim(Path::new(r"\\server\share\out")),
        Path::new(r"\\?\UNC\server\share\out")
    );
}

#[cfg(windows)]
#[test]
fn to_verbatim_prepends_prefix() {
    let p = safe_path::to_verbatim(Path::new(r"C:\dest\a"));
    assert!(p.as_os_str().to_string_lossy().starts_with(r"\\?\"));
    let p2 = safe_path::to_verbatim(&p);
    assert_eq!(p, p2);
}

#[cfg(windows)]
#[test]
fn to_simplified_strips_prefix() {
    let simplified = safe_path::to_simplified(Path::new(r"\\?\C:\dest\a"));
    assert_eq!(simplified, Path::new(r"C:\dest\a"));
}

#[cfg(windows)]
#[test]
fn reparse_helper_false_for_plain_directory() {
    let base = std::env::temp_dir().join(format!("ac_reparse_{}", std::process::id()));
    std::fs::create_dir_all(&base).expect("mkdir");
    assert!(!safe_path::has_reparse_ancestor(&base, &base.join("child")));
    let _ = std::fs::remove_dir_all(&base);
}

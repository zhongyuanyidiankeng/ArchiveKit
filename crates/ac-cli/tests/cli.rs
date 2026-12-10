//! Acceptance tests for the M0 CLI surface.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_ac-cli");

#[test]
fn help_lists_every_subcommand() {
    let out = Command::new(BIN)
        .arg("--help")
        .output()
        .expect("failed to spawn ac-cli --help");
    assert!(out.status.success(), "--help must exit 0");
    let stdout = String::from_utf8_lossy(&out.stdout);
    for name in ["list", "extract", "create", "bench"] {
        assert!(
            stdout.contains(name),
            "--help is missing `{name}`:\n{stdout}"
        );
    }
}

#[test]
fn unimplemented_subcommands_exit_with_code_2() {
    let cases: &[&[&str]] = &[
        &["list", "sample.zip"],
        &["extract", "sample.zip", "out"],
        &["create", "out.zip", "a.txt"],
        &["bench"],
    ];

    for args in cases {
        let out = Command::new(BIN)
            .args(*args)
            .output()
            .expect("failed to spawn ac-cli");
        assert_eq!(out.status.code(), Some(2), "args {args:?} must exit with 2");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("not implemented"),
            "args {args:?} must report not implemented, got:\n{stderr}"
        );
    }
}

//! Tests for the output of `boa --version`.
#![allow(unused_crate_dependencies)]

use std::process::Command;

#[test]
fn version_starts_with_package_version() {
    let expected = concat!("boa ", env!("CARGO_PKG_VERSION"));

    for flag in ["-V", "--version"] {
        let output = Command::new(env!("CARGO_BIN_EXE_boa"))
            .arg(flag)
            .output()
            .expect("failed to run `boa`");
        assert!(output.status.success());

        let stdout = String::from_utf8(output.stdout).expect("version should be valid UTF-8");
        assert!(
            stdout.starts_with(expected),
            "expected `{stdout}` to start with `{expected}`"
        );
    }
}

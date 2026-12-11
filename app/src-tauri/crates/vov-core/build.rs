//! The app's version, not this crate's.
//!
//! vov-core owns the snapshot the UI reads, but it has its own version number;
//! using CARGO_PKG_VERSION here made the About page print the domain crate's
//! version (0.8.4) while the updater compared the shell's (0.8.6). Read the
//! shell manifest once and expose it as VOV_APP_VERSION so both agree.

use std::path::PathBuf;

fn main() {
    let shell = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml");
    println!("cargo:rerun-if-changed={}", shell.display());
    let text = std::fs::read_to_string(&shell).unwrap_or_default();
    // package.metadata.release-version is the user-facing release number
    // (0.9.1.1); Cargo's own version has to stay three-part semver.
    let release = text
        .lines()
        .find_map(|line| line.trim().strip_prefix("release-version = \""))
        .and_then(|rest| rest.split('"').next());
    let version = release
        .or_else(|| {
            text.lines()
                .find_map(|line| line.trim().strip_prefix("version = \""))
                .and_then(|rest| rest.split('"').next())
        })
        .unwrap_or("0.0.0");
    println!("cargo:rustc-env=VOV_APP_VERSION={version}");
}

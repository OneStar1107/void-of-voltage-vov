//! Build script.
//!
//! Until 0.7.0 this was one line (`tauri_build::build()`), so cargo considered
//! the crate fresh after an edit under `app/ui` and the *previous* front end was
//! copied into the bundle: the 0.7.0 report "I changed the UI but the zip still
//! has the old one" was exactly this. `tauri_build` only tracks
//! `tauri.conf.json` and the icons it knows about, not the `frontendDist`
//! directory or the JSON data the binary embeds with `include_str!`.
//!
//! Every input the build reads is declared below, file by file, so cargo reruns
//! this script (and therefore re-copies the front end and re-links) whenever one
//! of them changes. Directories are listed too, because a file added to or
//! removed from `app/ui` changes the bundle but not any file cargo already saw.

use std::path::{Path, PathBuf};

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));

    // Release number. Cargo/Tauri require three-part semver, so 0.9.1.1 lives
    // in package.metadata and is injected here; the About page and the updater
    // both read this one value.
    let manifest_text = std::fs::read_to_string(manifest.join("Cargo.toml")).unwrap_or_default();
    let release = manifest_text
        .lines()
        .find_map(|line| line.trim().strip_prefix("release-version = \""))
        .and_then(|rest| rest.split('"').next())
        .unwrap_or("0.0.0");
    println!("cargo:rustc-env=VOV_RELEASE_VERSION={release}");

    // The script itself and the files tauri-build reads directly.
    println!("cargo:rerun-if-changed=build.rs");
    for file in [
        "tauri.conf.json",
        "Cargo.toml",
        "icons/icon.ico",
        "icons/32x32.png",
        "icons/64x64.png",
        "icons/128x128.png",
        "icons/128x128@2x.png",
    ] {
        watch(&manifest.join(file));
    }

    // frontendDist ("../ui"): the WebView loads these at run time from the
    // bundle, and tauri-build copies the directory at compile time.
    walk(&manifest.join("../ui"));
    // app/data/*.json, embedded by vov-core with include_str!.
    walk(&manifest.join("../data"));
    // The generated tray mark table (include_bytes! in brand_marks.rs).
    watch(&manifest.join("../../assets/tray/brand-marks.bin"));

    tauri_build::build()
}

fn watch(path: &Path) {
    if path.exists() {
        println!("cargo:rerun-if-changed={}", path.display());
    }
}

fn walk(dir: &Path) {
    // The directory itself: catches files added or removed inside it.
    watch(dir);
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path);
        } else {
            watch(&path);
        }
    }
}

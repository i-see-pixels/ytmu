//! Tells the linker where libmpv is, on systems without a standard place for it.

use std::env;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=MPV_DIR");

    let folder = match env::var("CARGO_CFG_TARGET_OS").as_deref() {
        // Put there by packaging/windows/get-libraries.ps1. As it is inside
        // `target`, `cargo run` and `cargo test` find the DLL there too.
        Ok("windows") => concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/windows/mpv"),
        Ok("macos") => "/opt/homebrew/lib",
        _ => return,
    };
    let folder = env::var("MPV_DIR").unwrap_or(folder.into());
    println!("cargo:rustc-link-search=native={folder}");
}

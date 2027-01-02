//! Tells the linker where libmpv is, on systems without a standard place for it.
//! `MPV_DIR` overrides the folder.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=MPV_DIR");

    let chosen = env::var_os("MPV_DIR").map(PathBuf::from);
    match env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("windows") => {
            // Put there by packaging/windows/get-libraries.ps1.
            let downloaded = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/windows/mpv");
            let output = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR"));
            if let Err(error) = copy_mpv(&chosen.unwrap_or(downloaded.into()), &output) {
                println!(
                    "cargo:warning=libmpv is missing; run packaging\\windows\\get-libraries.ps1 ({error})"
                );
            }
            link_search(&output);
        }
        Ok("macos") => link_search(&chosen.unwrap_or("/opt/homebrew/lib".into())),
        _ => {}
    }
}

/// `cargo run` and `cargo test` only let Windows find DLLs in Cargo's own output
/// folders, so libmpv has to be in one.
fn copy_mpv(from: &Path, to: &Path) -> io::Result<()> {
    for name in ["mpv.lib", "libmpv-2.dll"] {
        println!("cargo:rerun-if-changed={}", from.join(name).display());
        fs::copy(from.join(name), to.join(name))?;
    }
    Ok(())
}

fn link_search(folder: &Path) {
    println!("cargo:rustc-link-search=native={}", folder.display());
}

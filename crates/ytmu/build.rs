//! Gives ytmu.exe its icon.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=../../packaging/windows/ytmu.rc");
        println!("cargo:rerun-if-changed=../../packaging/windows/ytmu.ico");
        embed_resource::compile("../../packaging/windows/ytmu.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("the icon should compile");
    }
}

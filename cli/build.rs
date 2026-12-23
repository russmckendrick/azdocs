//! Puts the icon into the Windows programs.

fn main() {
    println!("cargo:rerun-if-changed=../packaging/windows/app.rc");
    println!("cargo:rerun-if-changed=../packaging/windows/AppIcon.ico");
    #[cfg(windows)]
    embed_resource::compile("../packaging/windows/app.rc", embed_resource::NONE)
        .manifest_optional()
        .expect("the icon could not be added");
}

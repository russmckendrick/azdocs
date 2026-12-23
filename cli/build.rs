//! Puts the icon into the Windows programs, and gives them a full-sized stack.

fn main() {
    println!("cargo:rerun-if-changed=../packaging/windows/app.rc");
    println!("cargo:rerun-if-changed=../packaging/windows/AppIcon.ico");
    // Windows gives the main thread 1 MB, where macOS and Linux give 8. Writing a
    // report needs more than 1 MB in a debug build, and running out ends the program.
    let target = |key: &str| std::env::var(key).unwrap_or_default();
    if target("CARGO_CFG_TARGET_OS") == "windows" && target("CARGO_CFG_TARGET_ENV") == "msvc" {
        println!("cargo:rustc-link-arg-bins=/STACK:8388608");
    }
    #[cfg(windows)]
    embed_resource::compile("../packaging/windows/app.rc", embed_resource::NONE)
        .manifest_optional()
        .expect("the icon could not be added");
}

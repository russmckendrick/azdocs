//! `azdocs app`: hand over to the installed app, or be it.

pub mod capture;

use std::path::PathBuf;

use anyhow::Result;

/// Set by the app bundle's Info.plist, so only Finder, the Dock and `open`
/// start the program this way. Cleared at once: what the app starts must not
/// inherit it.
#[cfg(target_os = "macos")]
pub fn opened_from_finder() -> bool {
    const LAUNCH: &str = "AZDOCS_LAUNCH";
    let opened = std::env::var_os(LAUNCH).is_some_and(|value| value == "app");
    // SAFETY: called first in `main`, before any other thread exists.
    unsafe { std::env::remove_var(LAUNCH) };
    opened
}

pub fn open(database: Option<PathBuf>, config: Option<PathBuf>) -> Result<()> {
    if let Some(path) = database.as_ref().filter(|path| !path.is_file()) {
        return Err(
            std::io::Error::new(std::io::ErrorKind::NotFound, path.display().to_string()).into(),
        );
    }
    // Going through `open` reuses an app that is already running and gives the
    // terminal back. It cannot carry options, so those run the window here.
    #[cfg(target_os = "macos")]
    if database.is_none()
        && config.is_none()
        && let Some(bundle) = bundle()
        && std::process::Command::new("/usr/bin/open")
            .arg("-a")
            .arg(bundle)
            .status()?
            .success()
    {
        return Ok(());
    }
    azdocs_gpui::run(azdocs_gpui::Launch { database, config })
}

/// The `.app` this program is inside, if it is.
#[cfg(target_os = "macos")]
fn bundle() -> Option<PathBuf> {
    // Homebrew links the command from outside the bundle.
    let program = std::env::current_exe().ok()?.canonicalize().ok()?;
    let bundle = program.parent()?.parent()?.parent()?;
    bundle
        .extension()
        .is_some_and(|extension| extension == "app")
        .then(|| bundle.to_path_buf())
}

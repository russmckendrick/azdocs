//! What the Windows Start menu opens. `azdocs.exe` is a console program, so
//! Explorer would show an empty console behind the app; this starts it without
//! one and leaves.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() -> std::process::ExitCode {
    let started = std::env::current_exe().and_then(|here| {
        let mut app = std::process::Command::new(
            here.with_file_name(format!("azdocs{}", std::env::consts::EXE_SUFFIX)),
        );
        app.arg("app").args(std::env::args_os().skip(1));
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            app.creation_flags(CREATE_NO_WINDOW);
        }
        app.spawn()
    });
    match started {
        Ok(_) => std::process::ExitCode::SUCCESS,
        Err(_) => std::process::ExitCode::FAILURE,
    }
}

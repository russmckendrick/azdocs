//! Short-lived isolated capture host. The GPUI process supplies a snapshot
//! and a subset of its discovered URLs on stdin. Closing the pipe cancels it.
use azdocs_desktop_lib::{
    WebsiteCaptureRequest,
    capture::{self, CaptureControl},
};
use std::{path::PathBuf, sync::Arc};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut pipe = std::io::stdin().lines();
    let (path, request): (PathBuf, WebsiteCaptureRequest) = serde_json::from_str(
        &pipe
            .next()
            .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::UnexpectedEof))??,
    )?;
    drop(pipe);
    if !path.is_file() {
        return Err(std::io::Error::from(std::io::ErrorKind::NotFound).into());
    }
    let mut context = azdocs_desktop_lib::desktop_context();
    context.config_mut().app.windows.truncate(1);
    let window = &mut context.config_mut().app.windows[0];
    window.url = tauri::WebviewUrl::External("about:blank".parse()?);
    window.visible = false;
    let app = tauri::Builder::default()
        .setup(move |app| {
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let control = Arc::new(CaptureControl::default());
                let result = async {
                    let lease = control.begin()?;
                    let cancel = control.clone();
                    std::thread::spawn(move || {
                        let _ = std::io::stdin().read_line(&mut String::new());
                        cancel.cancel();
                    });
                    capture::run(&handle, &path, request, &lease, |_| {}).await
                }
                .await;
                match result {
                    Ok(batch) => {
                        if let Ok(json) = serde_json::to_string(&batch) {
                            println!("{json}");
                        }
                        handle.exit(0);
                    }
                    Err(error) => {
                        eprintln!("{error}");
                        handle.exit(1);
                    }
                }
            });
            Ok(())
        })
        .build(context)?;
    app.run(|_, _| {});
    Ok(())
}

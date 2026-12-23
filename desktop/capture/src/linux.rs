use super::{CaptureError, ImageSender, NavigationError, record};
use gtk::prelude::*;
use tao::event_loop::EventLoopWindowTarget;
use webkit2gtk::{
    AuthenticationRequestExt, PermissionRequestExt, SnapshotOptions, SnapshotRegion, WebViewExt,
};
use wry::{WebView, WebViewBuilder, WebViewBuilderExtUnix, WebViewExtUnix};

pub const RENDERER: &str = "WebKitGTK";

/// GTK's own off-screen window: it paints like a mapped one, on X11 and on
/// Wayland, without ever appearing.
pub struct Surface(gtk::OffscreenWindow);

impl Surface {
    /// The event loop has initialised GTK by the time it can be passed here.
    pub fn new<T>(_events: &EventLoopWindowTarget<T>) -> Result<Self, CaptureError> {
        let window = gtk::OffscreenWindow::new();
        window.set_default_size(super::WIDTH as i32, super::HEIGHT as i32);
        Ok(Self(window))
    }

    pub fn attach(&self, page: WebViewBuilder<'static>) -> Result<WebView, CaptureError> {
        let view = page.build_gtk(&self.0).map_err(CaptureError::native)?;
        view.webview()
            .set_size_request(super::WIDTH as i32, super::HEIGHT as i32);
        self.0.show_all();
        Ok(view)
    }
}

/// WebKitGTK owns its signal handlers.
pub struct Policies;

pub fn configure(view: &WebView, error: NavigationError) -> Result<Policies, CaptureError> {
    let webview = view.webview();
    webview.connect_permission_request(|_, request| {
        request.deny();
        true
    });
    webview.connect_authenticate(|_, request| {
        request.cancel();
        true
    });
    let load_error = error.clone();
    webview.connect_load_failed(move |_, _, _, failure| {
        record(&load_error, CaptureError::native(failure));
        true
    });
    webview.connect_load_failed_with_tls_errors(move |_, _, _, flags| {
        record(
            &error,
            CaptureError::native(format!("TLS certificate validation failed: {flags:?}")),
        );
        true
    });
    Ok(Policies)
}

pub fn evaluate(
    view: &WebView,
    js: &str,
    sender: tokio::sync::oneshot::Sender<Result<String, CaptureError>>,
) {
    super::evaluate_json(view, js, sender);
}

pub fn screenshot(view: &WebView, sender: ImageSender) {
    view.webview().snapshot(
        SnapshotRegion::Visible,
        SnapshotOptions::NONE,
        None::<&webkit2gtk::gio::Cancellable>,
        move |result| {
            let png = result.map_err(CaptureError::native).and_then(|surface| {
                let mut bytes = Vec::new();
                surface
                    .write_to_png(&mut bytes)
                    .map_err(CaptureError::native)?;
                Ok(bytes)
            });
            let _ = sender.send(png);
        },
    );
}

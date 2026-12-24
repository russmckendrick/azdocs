use super::{CaptureError, ImageSender, NavigationError, record};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use tao::{
    dpi::{LogicalPosition, LogicalSize},
    event_loop::EventLoopWindowTarget,
    platform::windows::WindowBuilderExtWindows,
    window::{Window, WindowBuilder},
};
use webview2_com::{
    BasicAuthenticationRequestedEventHandler, CapturePreviewCompletedHandler,
    ClientCertificateRequestedEventHandler, Microsoft::Web::WebView2::Win32::*,
    NavigationCompletedEventHandler, NavigationStartingEventHandler,
    PermissionRequestedEventHandler, take_pwstr,
};
use windows::{
    Win32::{
        System::Com::{IStream, STATFLAG_NONAME, STATSTG, STREAM_SEEK_SET},
        UI::Shell::SHCreateMemStream,
    },
    core::{BOOL, Interface, PWSTR},
};
use wry::{Rect, WebView, WebViewBuilder, WebViewExtWindows};

pub const RENDERER: &str = "WebView2";

/// WebView2 only paints in a window that is showing, so this one shows far
/// outside every display, without focus and without a taskbar button.
pub struct Surface(Window);

impl Surface {
    pub fn new<T>(events: &EventLoopWindowTarget<T>) -> Result<Self, CaptureError> {
        WindowBuilder::new()
            .with_focused(false)
            .with_decorations(false)
            .with_skip_taskbar(true)
            .with_position(LogicalPosition::new(-20_000, -20_000))
            .with_inner_size(LogicalSize::new(super::WIDTH, super::HEIGHT))
            .build(events)
            .map(Self)
            .map_err(CaptureError::native)
    }

    /// The page has a size of its own: Windows keeps a window no larger than
    /// the display, and a page that fills one would be laid out too small.
    pub fn attach(&self, page: WebViewBuilder<'static>) -> Result<WebView, CaptureError> {
        page.with_bounds(Rect {
            position: LogicalPosition::new(0, 0).into(),
            size: LogicalSize::new(super::WIDTH, super::HEIGHT).into(),
        })
        .build_as_child(&self.0)
        .map_err(CaptureError::native)
    }
}

/// WebView2 owns its handlers.
pub struct Policies;

pub fn configure(view: &WebView, error: NavigationError) -> Result<Policies, CaptureError> {
    (|| -> windows::core::Result<()> {
        // All COM access stays on the main thread.
        unsafe {
            let webview = view.controller().CoreWebView2()?;
            let settings = webview.Settings()?;
            settings.SetIsWebMessageEnabled(false)?;
            settings.SetAreHostObjectsAllowed(false)?;
            settings.SetAreDefaultScriptDialogsEnabled(false)?;
            let mut token = 0;
            webview.add_PermissionRequested(
                &PermissionRequestedEventHandler::create(Box::new(|_, args| {
                    if let Some(args) = args {
                        args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            webview
                .cast::<ICoreWebView2_10>()?
                .add_BasicAuthenticationRequested(
                    &BasicAuthenticationRequestedEventHandler::create(Box::new(|_, args| {
                        if let Some(args) = args {
                            args.SetCancel(true)?;
                        }
                        Ok(())
                    })),
                    &mut token,
                )?;
            webview
                .cast::<ICoreWebView2_5>()?
                .add_ClientCertificateRequested(
                    &ClientCertificateRequestedEventHandler::create(Box::new(|_, args| {
                        if let Some(args) = args {
                            args.SetCancel(true)?;
                        }
                        Ok(())
                    })),
                    &mut token,
                )?;
            // Opening the address cuts short the blank page before it, which is
            // reported as a failure. Only a web address can fail a capture.
            let current = Rc::new(Cell::new(None));
            let started = Rc::clone(&current);
            webview.add_NavigationStarting(
                &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut uri = PWSTR::null();
                        args.Uri(&mut uri)?;
                        if super::allowed_navigation(&take_pwstr(uri)) {
                            let mut id = 0;
                            args.NavigationId(&mut id)?;
                            started.set(Some(id));
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            let errors = error;
            webview.add_NavigationCompleted(
                &NavigationCompletedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut success = BOOL::default();
                        args.IsSuccess(&mut success)?;
                        let mut id = 0;
                        args.NavigationId(&mut id)?;
                        if !success.as_bool() && current.get() == Some(id) {
                            let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                            args.WebErrorStatus(&mut status)?;
                            let mut code = 0;
                            args.cast::<ICoreWebView2NavigationCompletedEventArgs2>()?
                                .HttpStatusCode(&mut code)?;
                            // The site's own error page is evidence like any other.
                            let answered =
                                status == COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN && code >= 400;
                            if !answered {
                                record(
                                    &errors,
                                    CaptureError::native(format!(
                                        "Navigation failed: {}",
                                        status.0
                                    )),
                                );
                            }
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )?;
        }
        Ok(())
    })()
    .map_err(CaptureError::native)?;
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
    let sender = Rc::new(RefCell::new(Some(sender)));
    let callback_sender = Rc::clone(&sender);
    let result = (|| -> Result<(), CaptureError> {
        let stream = unsafe { SHCreateMemStream(None) }
            .ok_or_else(|| CaptureError::native("Could not allocate screenshot stream"))?;
        let captured = stream.clone();
        let callback = CapturePreviewCompletedHandler::create(Box::new(move |result| {
            let bytes = result
                .map_err(CaptureError::native)
                .and_then(|_| read_stream(&captured));
            if let Some(sender) = callback_sender.borrow_mut().take() {
                let _ = sender.send(bytes);
            }
            Ok(())
        }));
        unsafe {
            view.controller()
                .CoreWebView2()
                .map_err(CaptureError::native)?
                .CapturePreview(
                    COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
                    &stream,
                    &callback,
                )
                .map_err(CaptureError::native)?;
        }
        Ok(())
    })();
    if let Err(error) = result
        && let Some(sender) = sender.borrow_mut().take()
    {
        let _ = sender.send(Err(error));
    }
}

fn read_stream(stream: &IStream) -> Result<Vec<u8>, CaptureError> {
    unsafe {
        let mut stat = STATSTG::default();
        stream
            .Stat(&mut stat, STATFLAG_NONAME)
            .map_err(CaptureError::native)?;
        let length = u32::try_from(stat.cbSize).map_err(CaptureError::native)?;
        // A fixed viewport must never require unbounded allocation.
        if length > 64 * 1024 * 1024 {
            return Err(CaptureError::native("Screenshot stream exceeds 64 MiB"));
        }
        let mut bytes = vec![0; length as usize];
        let mut read = 0;
        stream
            .Seek(0, STREAM_SEEK_SET, None)
            .map_err(CaptureError::native)?;
        stream
            .Read(bytes.as_mut_ptr().cast(), length, Some(&mut read))
            .ok()
            .map_err(CaptureError::native)?;
        bytes.truncate(read as usize);
        Ok(bytes)
    }
}

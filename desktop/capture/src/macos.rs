use super::{CaptureError, ImageSender, NavigationError, record};
use block2::{DynBlock, RcBlock};
use objc2::{
    DefinedClass, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
};
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSImage};
use objc2_foundation::{
    MainThreadMarker, NSDictionary, NSError, NSObject, NSObjectProtocol, NSString,
};
use objc2_web_kit::*;
use std::sync::Mutex;
use tao::{
    dpi::LogicalSize,
    event_loop::EventLoopWindowTarget,
    window::{Window, WindowBuilder},
};
use wry::{WebView, WebViewBuilder, WebViewExtMacOS};

pub const RENDERER: &str = "WebKit";

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = NavigationError]
    struct CaptureDelegate;

    unsafe impl NSObjectProtocol for CaptureDelegate {}
    unsafe impl WKNavigationDelegate for CaptureDelegate {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn policy(
            &self,
            _view: &WKWebView,
            action: &WKNavigationAction,
            handler: &DynBlock<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            let url = unsafe { action.request().URL() }
                .and_then(|u| u.absoluteString())
                .map(|u| u.to_string());
            let allowed = url.as_deref().is_some_and(super::allowed_navigation);
            handler.call((if allowed {
                WKNavigationActionPolicy::Allow
            } else {
                WKNavigationActionPolicy::Cancel
            },));
        }
        #[unsafe(method(webView:decidePolicyForNavigationResponse:decisionHandler:))]
        fn response(
            &self,
            _view: &WKWebView,
            response: &WKNavigationResponse,
            handler: &DynBlock<dyn Fn(WKNavigationResponsePolicy)>,
        ) {
            let allowed = unsafe { response.canShowMIMEType() };
            if !allowed {
                record(
                    self.ivars(),
                    CaptureError::native("Response is a download, not a webpage"),
                );
            }
            handler.call((if allowed {
                WKNavigationResponsePolicy::Allow
            } else {
                WKNavigationResponsePolicy::Cancel
            },));
        }
        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn provisional_failure(
            &self,
            _view: &WKWebView,
            _navigation: Option<&WKNavigation>,
            error: &NSError,
        ) {
            record(
                self.ivars(),
                CaptureError::native(error.localizedDescription()),
            );
        }
        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn failure(&self, _view: &WKWebView, _navigation: Option<&WKNavigation>, error: &NSError) {
            record(
                self.ivars(),
                CaptureError::native(error.localizedDescription()),
            );
        }
        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn terminated(&self, _view: &WKWebView) {
            record(
                self.ivars(),
                CaptureError::native("Web content process terminated"),
            );
        }
    }
    unsafe impl WKUIDelegate for CaptureDelegate {
        #[unsafe(method(webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:))]
        fn media(
            &self,
            _view: &WKWebView,
            _origin: &WKSecurityOrigin,
            _frame: &WKFrameInfo,
            _kind: WKMediaCaptureType,
            handler: &DynBlock<dyn Fn(WKPermissionDecision)>,
        ) {
            handler.call((WKPermissionDecision::Deny,));
        }
        #[unsafe(method(webView:requestDeviceOrientationAndMotionPermissionForOrigin:initiatedByFrame:decisionHandler:))]
        fn motion(
            &self,
            _view: &WKWebView,
            _origin: &WKSecurityOrigin,
            _frame: &WKFrameInfo,
            handler: &DynBlock<dyn Fn(WKPermissionDecision)>,
        ) {
            handler.call((WKPermissionDecision::Deny,));
        }
    }
);

/// A window that is never shown. WebKit still lays out and paints its page.
pub struct Surface(Window);

impl Surface {
    pub fn new<T>(events: &EventLoopWindowTarget<T>) -> Result<Self, CaptureError> {
        WindowBuilder::new()
            .with_visible(false)
            .with_focused(false)
            .with_decorations(false)
            .with_inner_size(LogicalSize::new(super::WIDTH, super::HEIGHT))
            .build(events)
            .map(Self)
            .map_err(CaptureError::native)
    }

    pub fn attach(&self, page: WebViewBuilder<'static>) -> Result<WebView, CaptureError> {
        page.build(&self.0).map_err(CaptureError::native)
    }
}

/// WebKit holds its delegates weakly, so the page keeps this alive.
pub struct Policies {
    _delegate: Retained<CaptureDelegate>,
}

pub fn configure(view: &WebView, error: NavigationError) -> Result<Policies, CaptureError> {
    let mtm = MainThreadMarker::new().ok_or(CaptureError::WindowClosed)?;
    let delegate: Retained<CaptureDelegate> =
        unsafe { msg_send![super(CaptureDelegate::alloc(mtm).set_ivars(error)), init] };
    let webview = view.webview();
    unsafe {
        webview.setNavigationDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        webview.setUIDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    }
    Ok(Policies {
        _delegate: delegate,
    })
}

pub fn screenshot(view: &WebView, sender: ImageSender) {
    let sender = Mutex::new(Some(sender));
    let callback = RcBlock::new(move |image: *mut NSImage, error: *mut NSError| {
        let result = if !error.is_null() {
            Err(CaptureError::native(
                unsafe { &*error }.localizedDescription(),
            ))
        } else if image.is_null() {
            Err(CaptureError::native("WebKit returned no image"))
        } else {
            png(unsafe { &*image })
        };
        if let Ok(mut sender) = sender.lock()
            && let Some(sender) = sender.take()
        {
            let _ = sender.send(result);
        }
    });
    unsafe {
        view.webview()
            .takeSnapshotWithConfiguration_completionHandler(None, &callback);
    }
}

fn png(image: &NSImage) -> Result<Vec<u8>, CaptureError> {
    let data = image
        .TIFFRepresentation()
        .ok_or_else(|| CaptureError::native("WebKit image could not be decoded"))?;
    let bitmap = NSBitmapImageRep::imageRepWithData(&data)
        .ok_or_else(|| CaptureError::native("WebKit bitmap could not be decoded"))?;
    let png = unsafe {
        bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
    }
    .ok_or_else(|| CaptureError::native("WebKit PNG encoding failed"))?;
    Ok(png.to_vec())
}

// Wry queues eval calls until its navigation delegate reports a finished load.
// Our restrictive delegate owns that callback, so use WK's evaluation API
// directly rather than leaving readiness callbacks in Wry's pending queue.
pub fn evaluate(
    view: &WebView,
    js: &str,
    sender: tokio::sync::oneshot::Sender<Result<String, CaptureError>>,
) {
    let sender = Mutex::new(Some(sender));
    let callback = RcBlock::new(move |value: *mut AnyObject, error: *mut NSError| {
        let result = if !error.is_null() {
            Err(CaptureError::native(
                unsafe { &*error }.localizedDescription(),
            ))
        } else {
            unsafe { value.as_ref() }
                .and_then(|value| value.downcast_ref::<NSString>())
                .map(|value| value.to_string())
                .ok_or_else(|| CaptureError::native("Evaluation returned no text"))
        };
        if let Ok(mut sender) = sender.lock()
            && let Some(sender) = sender.take()
        {
            let _ = sender.send(result);
        }
    });
    unsafe {
        view.webview()
            .evaluateJavaScript_completionHandler(&NSString::from_str(js), Some(&callback));
    }
}

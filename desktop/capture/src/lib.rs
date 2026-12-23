//! Serial native webview capture. No browser driver and no Azure token enters
//! here: the caller supplies URLs and gets PNG bytes back.
//!
//! A webview needs the process's main thread and an event loop, which the
//! desktop window already owns. So capture runs in a process of its own:
//! [`run`] takes over the main thread, and the job drives a [`Browser`] from
//! another thread.

mod error;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod platform;
#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod platform;
#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod platform;

pub use error::CaptureError;
pub use platform::RENDERER;

use std::{
    future::Future,
    io::Cursor,
    sync::{Arc, Mutex},
    time::Duration,
};
use tao::{
    event::Event,
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
};
use tokio::sync::oneshot;
use wry::{NewWindowResponse, WebView, WebViewBuilder};

/// The viewport report evidence is captured at.
pub const WIDTH: u32 = 1440;
pub const HEIGHT: u32 = 900;
const PAGE_LIMIT: Duration = Duration::from_secs(30);

type NavigationError = Arc<Mutex<Option<CaptureError>>>;
type ImageSender = oneshot::Sender<Result<Vec<u8>, CaptureError>>;
type Task = Box<dyn FnOnce(&mut Stage) + Send>;

enum Signal {
    Task(Task),
    Finished(i32),
}

/// What lives on the main thread. The page is declared before the surface it
/// is drawn on so that it is destroyed first.
struct Stage {
    page: Option<Page>,
    surface: platform::Surface,
}

/// The view goes before the native policies it holds weak references to.
struct Page {
    view: WebView,
    _policies: platform::Policies,
}

/// A captured page.
#[derive(Debug, Clone)]
pub struct Shot {
    pub final_url: String,
    pub png: Vec<u8>,
}

/// Only plain web addresses, and never one that carries credentials.
pub fn allowed_navigation(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|u| {
        matches!(u.scheme(), "http" | "https") && u.username().is_empty() && u.password().is_none()
    })
}

/// Take over the main thread, hand `job` a browser on another thread, and
/// exit the process with the code it returns.
pub fn run<F, Fut>(job: F) -> !
where
    F: FnOnce(Browser) -> Fut + Send + 'static,
    Fut: Future<Output = i32>,
{
    let mut builder = EventLoopBuilder::<Signal>::with_user_event();
    #[allow(unused_mut)]
    let mut events = builder.build();
    #[cfg(target_os = "macos")]
    {
        use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
        // No Dock icon and no focus change for a background helper.
        events.set_activation_policy(ActivationPolicy::Accessory);
    }
    let surface = match platform::Surface::new(&events) {
        Ok(surface) => surface,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };
    let proxy = events.create_proxy();
    let browser = Browser {
        proxy: proxy.clone(),
    };
    std::thread::spawn(move || {
        let code = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime.block_on(job(browser)),
            Err(error) => {
                eprintln!("{error}");
                1
            }
        };
        let _ = proxy.send_event(Signal::Finished(code));
    });
    let mut stage = Stage {
        page: None,
        surface,
    };
    events.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(Signal::Task(task)) => task(&mut stage),
            Event::UserEvent(Signal::Finished(code)) => {
                stage.page = None;
                *flow = ControlFlow::ExitWithCode(code);
            }
            _ => {}
        }
    })
}

/// Drives the webview from the job's thread.
pub struct Browser {
    proxy: EventLoopProxy<Signal>,
}

/// Closes the page even when a timeout or cancellation drops the capture.
/// Tasks run in order, so the next page always opens after this one is gone.
struct OpenPage<'a>(&'a Browser);

impl Drop for OpenPage<'_> {
    fn drop(&mut self) {
        let _ = self
            .0
            .proxy
            .send_event(Signal::Task(Box::new(|stage| stage.page = None)));
    }
}

impl Browser {
    /// Run `work` on the main thread and wait for its answer.
    async fn on_main<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Stage) -> T + Send + 'static,
    ) -> Result<T, CaptureError> {
        let (tx, rx) = oneshot::channel();
        self.proxy
            .send_event(Signal::Task(Box::new(move |stage| {
                let _ = tx.send(work(stage));
            })))
            .map_err(|_| CaptureError::WindowClosed)?;
        rx.await.map_err(|_| CaptureError::WindowClosed)
    }

    /// Load `url` in a fresh private page and return what it looks like.
    /// `cancelled` stops it at once when it completes.
    pub async fn capture(
        &self,
        url: &str,
        cancelled: impl Future<Output = ()>,
    ) -> Result<Shot, CaptureError> {
        if !allowed_navigation(url) {
            return Err(CaptureError::UnsupportedUrl);
        }
        tokio::select! {
            () = cancelled => Err(CaptureError::Cancelled),
            shot = tokio::time::timeout(PAGE_LIMIT, self.shoot(url)) => {
                shot.unwrap_or(Err(CaptureError::Timeout))
            }
        }
    }

    async fn shoot(&self, url: &str) -> Result<Shot, CaptureError> {
        let error = NavigationError::default();
        let policy_error = Arc::clone(&error);
        let address = url.to_owned();
        let _open = OpenPage(self);
        self.on_main(move |stage| {
            // Start blank so native policies are installed before any remote
            // code runs.
            let view = stage.surface.attach(page_builder())?;
            let policies = platform::configure(&view, policy_error)?;
            view.load_url(&address).map_err(CaptureError::native)?;
            stage.page = Some(Page {
                view,
                _policies: policies,
            });
            Ok(())
        })
        .await??;

        loop {
            failed(&error)?;
            let state = self.ready_state().await?;
            if let Some(current) = state.strip_prefix("ready ")
                && allowed_navigation(current)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        // Applications commonly paint after load; give them time to settle.
        tokio::time::sleep(Duration::from_secs(2)).await;
        failed(&error)?;
        let final_url = self
            .on_main(|stage| stage.page.as_ref().and_then(|page| page.view.url().ok()))
            .await?
            .ok_or(CaptureError::WindowClosed)?;
        let png = normalise(&self.screenshot().await?)?;
        Ok(Shot { final_url, png })
    }

    /// `ready <address>` once the document and its fonts have loaded, and
    /// anything else until then.
    async fn ready_state(&self) -> Result<String, CaptureError> {
        const JS: &str = "((document.readyState==='complete'&&(!document.fonts||document.fonts.status==='loaded'))?'ready ':'loading ')+location.href";
        let (tx, rx) = oneshot::channel();
        let open = self
            .on_main(move |stage| {
                let page = stage.page.as_ref()?;
                platform::evaluate(&page.view, JS, tx);
                Some(())
            })
            .await?;
        open.ok_or(CaptureError::WindowClosed)?;
        // WebKitGTK gives no answer until the first page has begun to load.
        rx.await.unwrap_or_else(|_| Ok("loading".to_owned()))
    }

    async fn screenshot(&self) -> Result<Vec<u8>, CaptureError> {
        let (tx, rx) = oneshot::channel();
        self.on_main(move |stage| match &stage.page {
            Some(page) => platform::screenshot(&page.view, tx),
            None => drop(tx),
        })
        .await?;
        rx.await.map_err(|_| CaptureError::WindowClosed)?
    }
}

fn page_builder() -> WebViewBuilder<'static> {
    WebViewBuilder::new()
        .with_url("about:blank")
        .with_focused(false)
        .with_incognito(true)
        .with_navigation_handler(|url| url == "about:blank" || allowed_navigation(&url))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_download_started_handler(|_, _| false)
        .with_initialization_script_for_main_only(include_str!("isolation.js"), false)
}

fn failed(error: &NavigationError) -> Result<(), CaptureError> {
    match error.lock() {
        Ok(error) => error.clone().map_or(Ok(()), Err),
        Err(poisoned) => Err(CaptureError::native(poisoned)),
    }
}

fn record(error: &NavigationError, cause: CaptureError) {
    if let Ok(mut error) = error.lock() {
        *error = Some(cause);
    }
}

/// Wry hands results back as JSON on every platform but macOS, where our
/// delegate has to bypass its evaluation queue.
#[cfg(not(target_os = "macos"))]
fn evaluate_json(view: &WebView, js: &str, sender: oneshot::Sender<Result<String, CaptureError>>) {
    let sender = Mutex::new(Some(sender));
    // Dropping the sender tells the caller that there was no answer. An empty
    // one is the same: the script did not run, as when the page is changing.
    let _ = view.evaluate_script_with_callback(js, move |result| {
        if !result.is_empty()
            && let Ok(mut sender) = sender.lock()
            && let Some(sender) = sender.take()
        {
            let _ = sender.send(serde_json::from_str(&result).map_err(CaptureError::native));
        }
    });
}

/// Every capture is stored at the same size whatever the display's scale is.
fn normalise(bytes: &[u8]) -> Result<Vec<u8>, CaptureError> {
    let image = image::load_from_memory(bytes).map_err(CaptureError::native)?;
    if image.width() == 0 || image.height() == 0 {
        return Err(CaptureError::EmptyImage);
    }
    let image = image.resize_exact(WIDTH, HEIGHT, image::imageops::FilterType::Lanczos3);
    let mut png = Cursor::new(Vec::new());
    image
        .write_to(&mut png, image::ImageFormat::Png)
        .map_err(CaptureError::native)?;
    Ok(png.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_navigation_allows_web_addresses_but_rejects_local_files_and_credentials() {
        assert!(allowed_navigation("https://internal.example/"));
        for url in [
            "file:///tmp/private",
            "about:blank",
            "javascript:alert(1)",
            "https://user:secret@example.test/",
        ] {
            assert!(!allowed_navigation(url), "{url}");
        }
    }

    #[test]
    fn unit_normalise_resizes_to_the_report_viewport_when_the_display_is_scaled() {
        let mut png = Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(2880, 1800)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();

        let image = image::load_from_memory(&normalise(png.get_ref()).unwrap()).unwrap();

        assert_eq!((image.width(), image.height()), (WIDTH, HEIGHT));
    }
}

//! Why one page could not be captured. The text is stored with the attempt.
#[derive(Debug, Clone, thiserror::Error)]
pub enum CaptureError {
    #[error("Unsupported website URL")]
    UnsupportedUrl,
    #[error("Capture cancelled")]
    Cancelled,
    #[error("Website capture exceeded 30 seconds")]
    Timeout,
    #[error("The capture window closed unexpectedly")]
    WindowClosed,
    #[error("Empty native screenshot")]
    EmptyImage,
    #[error("{renderer}: {detail}")]
    Native {
        renderer: &'static str,
        detail: String,
    },
}

impl CaptureError {
    pub(crate) fn native(detail: impl std::fmt::Display) -> Self {
        Self::Native {
            renderer: crate::RENDERER,
            detail: detail.to_string(),
        }
    }
}

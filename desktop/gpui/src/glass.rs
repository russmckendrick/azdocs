//! Liquid Glass behind the sidebar, on macOS 26 and later.
//!
//! GPUI draws the whole window in one view and cannot draw glass. The system's
//! glass view goes beneath that view and shows wherever the app paints nothing.

use gpui_kit::{Bounds, Pixels, Window};

#[cfg(target_os = "macos")]
mod system {
    use super::*;
    use objc2::{MainThreadMarker, rc::Retained, runtime::AnyClass};
    use objc2_app_kit::{
        NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
        NSAutoresizingMaskOptions, NSGlassEffectView, NSView, NSWindowOrderingMode,
    };
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    pub(crate) fn available() -> bool {
        AnyClass::get(c"NSGlassEffectView").is_some()
    }

    pub(crate) struct Glass {
        view: Retained<NSGlassEffectView>,
        placed: Option<(Bounds<Pixels>, bool)>,
    }

    impl Glass {
        pub(crate) fn attach(window: &Window) -> Option<Self> {
            if !available() {
                return None;
            }
            let main = MainThreadMarker::new()?;
            let handle = HasWindowHandle::window_handle(window).ok()?;
            let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
                return None;
            };
            // SAFETY: the handle holds the window's own NSView, which outlives
            // this borrow of the window, and this is the main thread.
            let drawing: &NSView = unsafe { handle.ns_view.cast().as_ref() };
            // SAFETY: as above; the superview is retained.
            let content = unsafe { drawing.superview() }?;
            let view = NSGlassEffectView::new(main);
            view.setCornerRadius(0.);
            // Its height follows the window while it is being resized, between
            // the frames GPUI draws.
            view.setAutoresizingMask(NSAutoresizingMaskOptions::ViewHeightSizable);
            content.addSubview_positioned_relativeTo(
                &view,
                NSWindowOrderingMode::Below,
                Some(drawing),
            );
            Some(Self { view, placed: None })
        }

        /// `bounds` count from the top left of the window, as GPUI's do.
        pub(crate) fn place(&mut self, bounds: Bounds<Pixels>, dark: bool, window: &Window) {
            if self.placed == Some((bounds, dark)) {
                return;
            }
            self.placed = Some((bounds, dark));
            // AppKit counts from the bottom left.
            let bottom = window.viewport_size().height - bounds.bottom();
            self.view.setFrame(NSRect::new(
                NSPoint::new(f32::from(bounds.left()).into(), f32::from(bottom).into()),
                NSSize::new(
                    f32::from(bounds.size.width).into(),
                    f32::from(bounds.size.height).into(),
                ),
            ));
            // The app's own light or dark choice can differ from the system's.
            // SAFETY: both names are constants AppKit exports.
            let name = unsafe {
                if dark {
                    NSAppearanceNameDarkAqua
                } else {
                    NSAppearanceNameAqua
                }
            };
            self.view
                .setAppearance(NSAppearance::appearanceNamed(name).as_deref());
        }
    }

    impl Drop for Glass {
        fn drop(&mut self) {
            self.view.removeFromSuperview();
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod system {
    use super::*;

    pub(crate) fn available() -> bool {
        false
    }

    /// Never made: the other systems have no such view.
    pub(crate) enum Glass {}

    impl Glass {
        pub(crate) fn attach(_: &Window) -> Option<Self> {
            None
        }

        pub(crate) fn place(&mut self, _: Bounds<Pixels>, _: bool, _: &Window) {
            match *self {}
        }
    }
}

pub(crate) use system::{Glass, available};

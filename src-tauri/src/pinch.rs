//! A pinch on a trackpad or touchscreen magnifies the main window's page apart
//! from the zoom (033 FR-011, research.md §8). It is kept only where the
//! zoom's return to 100% can return it to 1× as well, which `reset` does;
//! elsewhere it is off.
//!
//! - Linux: WebKitGTK pinches by default. From 2.54 it has
//!   `webkit_web_view_set_magnification`, so the pinch is kept and reset;
//!   before that nothing resets it, so `install` turns it off.
//! - macOS: WKWebView's `allowsMagnification` is false unless set, and wry
//!   leaves it so. `install` sets it, and `reset` sets the magnification to 1.
//! - Windows: wry turns WebView2's pinch off with its zoom keys, which stay
//!   off (033 FR-004). `install` turns the pinch back on, and `reset` sets
//!   the page scale factor to 1 through the DevTools protocol, which is
//!   WebView2's only way to (033 research.md §8).

use tauri::{Runtime, Webview};

/// Sets the main web view's pinch up, from `setup()`.
pub fn install<R: Runtime>(main: &Webview<R>) {
    if let Err(err) = main.with_webview(|platform| {
        if !install_on(&platform) {
            log::info!("this web view can't reset a pinch, so the pinch is off");
        }
    }) {
        log::warn!("the main web view's pinch could not be set up: {err}");
    }
}

/// Returns a kept pinch to 1×, with the zoom's return to 100%.
pub fn reset<R: Runtime>(main: &Webview<R>) {
    if let Err(err) = main.with_webview(|platform| reset_on(&platform)) {
        log::warn!("the main web view's pinch could not be reset: {err}");
    }
}

/// A pinch to `scale`, as the platform's web view does one, for the E2E suite,
/// which has no trackpad or touchscreen (a real one is tried by hand,
/// 033 research.md §8).
#[cfg(feature = "e2e")]
pub fn pinch<R: Runtime>(main: &Webview<R>, scale: f64) {
    let _ = main.with_webview(move |platform| pinch_on(&platform, scale));
}

#[cfg(target_os = "linux")]
fn install_on(platform: &tauri::webview::PlatformWebview) -> bool {
    linux::install(&platform.inner())
}
#[cfg(target_os = "linux")]
fn reset_on(platform: &tauri::webview::PlatformWebview) {
    linux::reset(&platform.inner());
}
#[cfg(all(target_os = "linux", feature = "e2e"))]
fn pinch_on(platform: &tauri::webview::PlatformWebview, scale: f64) {
    linux::pinch(&platform.inner(), scale);
}

#[cfg(target_os = "macos")]
fn install_on(platform: &tauri::webview::PlatformWebview) -> bool {
    macos::install(platform.inner())
}
#[cfg(target_os = "macos")]
fn reset_on(platform: &tauri::webview::PlatformWebview) {
    macos::magnify(platform.inner(), 1.0);
}
#[cfg(all(target_os = "macos", feature = "e2e"))]
fn pinch_on(platform: &tauri::webview::PlatformWebview, scale: f64) {
    macos::magnify(platform.inner(), scale);
}

#[cfg(windows)]
fn install_on(platform: &tauri::webview::PlatformWebview) -> bool {
    windows::install(platform)
}
#[cfg(windows)]
fn reset_on(platform: &tauri::webview::PlatformWebview) {
    windows::scale_page(platform, 1.0);
}
#[cfg(all(windows, feature = "e2e"))]
fn pinch_on(platform: &tauri::webview::PlatformWebview, scale: f64) {
    windows::scale_page(platform, scale);
}

#[cfg(target_os = "macos")]
pub mod macos {
    use std::ffi::c_void;

    use objc2_web_kit::WKWebView;

    /// The web view `inner` is, wry's WryWebView, which is a WKWebView.
    fn web_view<'a>(inner: *mut c_void) -> Option<&'a WKWebView> {
        // SAFETY: `PlatformWebview::inner` is a live WKWebView, and this runs
        // on the main thread, which `with_webview` does.
        unsafe { inner.cast::<WKWebView>().as_ref() }
    }

    /// Lets the trackpad's pinch magnify the page, as Safari's does.
    pub fn install(inner: *mut c_void) -> bool {
        let Some(view) = web_view(inner) else { return false };
        // SAFETY: a plain property setter on the main thread.
        unsafe { view.setAllowsMagnification(true) };
        true
    }

    /// Sets the pinch's magnification, `1.0` being none.
    pub fn magnify(inner: *mut c_void, scale: f64) {
        if let Some(view) = web_view(inner) {
            // SAFETY: a plain property setter on the main thread.
            unsafe { view.setMagnification(scale) };
        }
    }
}

#[cfg(windows)]
pub mod windows {
    use ::windows::core::{HSTRING, Interface, w};
    use tauri::webview::PlatformWebview;
    use webview2_com::{
        CallDevToolsProtocolMethodCompletedHandler, Microsoft::Web::WebView2::Win32::*,
    };

    /// Turns WebView2's pinch on, which wry turned off with its zoom keys.
    /// False, leaving it off, when the runtime has no setting for it.
    pub fn install(platform: &PlatformWebview) -> bool {
        // SAFETY: COM calls on the web view's own objects, on the thread that
        // owns them (`with_webview`'s, the main one).
        unsafe {
            let Ok(core) = platform.controller().CoreWebView2() else { return false };
            let Ok(settings) = core.Settings() else { return false };
            let Ok(settings5) = settings.cast::<ICoreWebView2Settings5>() else { return false };
            settings5.SetIsPinchZoomEnabled(true).is_ok()
        }
    }

    /// Sets the page's scale factor, the pinch's, to `scale`. WebView2 has no
    /// call for it: this is the DevTools protocol's `Emulation.setPageScaleFactor`,
    /// which Microsoft marks experimental, so a runtime may change or drop it
    /// (033 research.md §8; the E2E suite fails when it does).
    pub fn scale_page(platform: &PlatformWebview, scale: f64) {
        let params = HSTRING::from(format!("{{\"pageScaleFactor\":{scale}}}"));
        let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|result, _| {
            if let Err(err) = result {
                log::warn!("the page's pinch could not be reset: {err}");
            }
            Ok(())
        }));
        // SAFETY: a COM call on the web view's own object, on its thread;
        // the strings outlive the call, which copies them.
        let called = unsafe {
            platform.controller().CoreWebView2().and_then(|core| {
                core.CallDevToolsProtocolMethod(w!("Emulation.setPageScaleFactor"), &params, &done)
            })
        };
        if let Err(err) = called {
            log::warn!("the page's pinch could not be reset: {err}");
        }
    }
}

#[cfg(target_os = "linux")]
pub mod linux {
    use std::{ffi::c_void, sync::OnceLock};

    use gtk::glib::{
        self,
        translate::{FromGlibPtrNone, ToGlibPtr},
    };
    use gtk::prelude::*;
    use webkit2gtk::WebView;

    type SetMagnification = unsafe extern "C" fn(*mut c_void, f64);

    /// WebKitGTK 2.54's `webkit_web_view_set_magnification`, where the
    /// WebKitGTK the app runs on has it: the system's for a package, the
    /// runtime's for the Flatpak.
    fn set_magnification() -> Option<SetMagnification> {
        static FOUND: OnceLock<Option<usize>> = OnceLock::new();
        let found = *FOUND.get_or_init(|| {
            // SAFETY: a lookup by a NUL-terminated name in the loaded libraries.
            let symbol = unsafe {
                libc::dlsym(libc::RTLD_DEFAULT, c"webkit_web_view_set_magnification".as_ptr())
            };
            (!symbol.is_null()).then_some(symbol as usize)
        });
        // SAFETY: the symbol is that function, `void (WebKitWebView*, gdouble)`.
        found.map(|symbol| unsafe { std::mem::transmute::<usize, SetMagnification>(symbol) })
    }

    /// Keeps the pinch where it can be reset, and says so; otherwise turns it
    /// off.
    pub fn install(view: &WebView) -> bool {
        if set_magnification().is_some() {
            return true;
        }
        turn_off(view);
        false
    }

    /// Turns the pinch off: WebKitGTK's own zoom gesture, which it keeps on
    /// the widget as "wk-view-zoom-gesture" (GTK3), takes no events, from a
    /// trackpad or a touchscreen. Should a WebKitGTK not keep it there, a
    /// trackpad's pinch events stop at the widget instead.
    pub fn turn_off(view: &WebView) {
        // SAFETY: WebKitGTK sets this key to its GtkGestureZoom, and nothing
        // else sets it.
        let gesture = unsafe { view.data::<gtk::ffi::GtkEventController>("wk-view-zoom-gesture") };
        match gesture {
            Some(gesture) => {
                // SAFETY: a live controller the widget holds a reference to.
                let gesture = unsafe { gtk::EventController::from_glib_none(gesture.as_ptr()) };
                gesture.set_propagation_phase(gtk::PropagationPhase::None);
            }
            None => {
                view.connect_event(|_, event| {
                    if event.event_type() == gtk::gdk::EventType::TouchpadPinch {
                        glib::Propagation::Stop
                    } else {
                        glib::Propagation::Proceed
                    }
                });
            }
        }
    }

    /// Returns a kept pinch to 1×.
    pub fn reset(view: &WebView) {
        if let Some(set_magnification) = set_magnification() {
            let view: *mut webkit2gtk::ffi::WebKitWebView = view.to_glib_none().0;
            // SAFETY: a live web view, on the main thread.
            unsafe { set_magnification(view.cast(), 1.0) };
        }
    }

    /// A trackpad's pinch to `scale`, as GDK delivers one: a begin, updates
    /// and an end at the middle of the view, sent through GTK's own event
    /// handling. For the E2E suite, which has no trackpad.
    #[cfg(feature = "e2e")]
    pub fn pinch(view: &WebView, scale: f64) {
        use gtk::gdk::ffi as gdk;
        let Some(window) = view.window() else { return };
        let Some(pointer) =
            gtk::gdk::Display::default().and_then(|display| display.default_seat()?.pointer())
        else {
            return;
        };
        let (x, y) =
            (f64::from(view.allocated_width()) / 2.0, f64::from(view.allocated_height()) / 2.0);
        let mut steps = vec![(gdk::GDK_TOUCHPAD_GESTURE_PHASE_BEGIN, 1.0)];
        steps.extend((1..=5).map(|i| {
            (gdk::GDK_TOUCHPAD_GESTURE_PHASE_UPDATE, 1.0 + (scale - 1.0) * f64::from(i) / 5.0)
        }));
        steps.push((gdk::GDK_TOUCHPAD_GESTURE_PHASE_END, scale));
        // WebKit takes the updates only once it has the page's geometry, which
        // it asks for at the begin, so the events are spaced out.
        let mut steps = steps.into_iter();
        glib::timeout_add_local(std::time::Duration::from_millis(40), move || {
            let Some((phase, step)) = steps.next() else {
                return glib::ControlFlow::Break;
            };
            // SAFETY: a new event, filled in, handed to GTK and freed; the
            // event holds its own reference to the window.
            unsafe {
                let event = gdk::gdk_event_new(gdk::GDK_TOUCHPAD_PINCH);
                let pinch = &mut (*event).touchpad_pinch;
                pinch.window = window.to_glib_full();
                pinch.send_event = 1;
                pinch.phase = phase as i8;
                pinch.n_fingers = 2;
                pinch.x = x;
                pinch.y = y;
                pinch.scale = step;
                gdk::gdk_event_set_device(event, pointer.to_glib_none().0);
                gtk::ffi::gtk_main_do_event(event);
                gdk::gdk_event_free(event);
            }
            glib::ControlFlow::Continue
        });
    }
}

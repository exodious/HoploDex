//! A pinch on a trackpad or touchscreen magnifies the main window's page apart
//! from the zoom (033 FR-011, research.md §8). It is kept only where the
//! zoom's return to 100% can return it to 1× as well, which `reset` does;
//! elsewhere it is off.
//!
//! - Linux: WebKitGTK pinches by default. From 2.54 it has
//!   `webkit_web_view_set_magnification`, so the pinch is kept and reset;
//!   before that nothing resets it, so `install` turns it off.
//! - macOS: WKWebView's `allowsMagnification` is false unless set, and wry
//!   leaves it so: a pinch does nothing.
//! - Windows: wry turns WebView2's pinch off with its zoom keys, which stay
//!   off (033 FR-004).

use tauri::{Runtime, Webview};

/// Sets the main web view's pinch up, from `setup()`.
pub fn install<R: Runtime>(main: &Webview<R>) {
    #[cfg(target_os = "linux")]
    if let Err(err) = main.with_webview(|platform| {
        if !linux::install(&platform.inner()) {
            log::info!("WebKitGTK can't reset a pinch, so the pinch is off");
        }
    }) {
        log::warn!("the main web view's pinch could not be set up: {err}");
    }
    #[cfg(not(target_os = "linux"))]
    let _ = main;
}

/// Returns a kept pinch to 1×, with the zoom's return to 100%.
pub fn reset<R: Runtime>(main: &Webview<R>) {
    #[cfg(target_os = "linux")]
    if let Err(err) = main.with_webview(|platform| linux::reset(&platform.inner())) {
        log::warn!("the main web view's pinch could not be reset: {err}");
    }
    #[cfg(not(target_os = "linux"))]
    let _ = main;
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

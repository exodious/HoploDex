//! `services::preview::availability` with the checks of this computer's web
//! view (007 research.md §7, §17).

pub use hoplodex_core::services::preview::availability::*;

use crate::services::machine_settings::MachineSettings;

/// Decides at startup, in `setup()` before anything is shown: this version's
/// hold, then [`os_check`] (007 research.md §7).
pub fn decide_at_startup(machine: &MachineSettings) -> PdfAvailability {
    PdfAvailability::at_startup(machine, env!("CARGO_PKG_VERSION"), os_check())
}

/// Whether this computer's web view has what the PDF surface needs to be held
/// to 007 FR-003 and FR-004 (007 research.md §7), logging why not.
///
/// An E2E build (`e2e` feature only) reads `HOPLODEX_E2E_PDF_PREVIEW=off` to
/// fail it, so the frontend's handling can be tested and photographed.
pub fn os_check() -> bool {
    #[cfg(feature = "e2e")]
    if std::env::var("HOPLODEX_E2E_PDF_PREVIEW").is_ok_and(|v| v == "off") {
        log::warn!("PDF preview is switched off for this E2E run");
        return false;
    }
    let passed = platform_check();
    if !passed {
        log::warn!("the PDF viewer check failed; PDF preview is off for this run");
    }
    passed
}

/// WebKitGTK ships PDF.js from 2.40 (007 research.md §3).
#[cfg(target_os = "linux")]
fn platform_check() -> bool {
    // SAFETY: both only read the version WebKitGTK was built as.
    let (major, minor) = unsafe {
        (webkit2gtk::ffi::webkit_get_major_version(), webkit2gtk::ffi::webkit_get_minor_version())
    };
    (major, minor) >= (2, 40)
}

/// The WebKit SPI the macOS surface switches the PDF HUD and WebRTC off
/// with (007 research.md §6, §7): shared by [`platform_check`], which tries them
/// on a throwaway `WKPreferences` at startup, and the surface, which applies
/// them to its own web view's, so the two can't mean different things.
#[cfg(target_os = "macos")]
pub(crate) mod webkit_switches {
    use objc2::{ClassType, msg_send, rc::Retained, runtime::AnyObject, sel};
    use objc2_foundation::{NSArray, NSString};
    use objc2_web_kit::WKPreferences;

    /// WebKit's name for the HUD's feature flag.
    const HUD_FEATURE: &str = "PDFPluginHUDEnabled";

    /// Turns WebRTC off in `prefs` and reads it back (also the main window's,
    /// `main_navigation::web_view_configuration`).
    pub(crate) fn peer_connection_off(prefs: &WKPreferences) -> Result<(), &'static str> {
        // SAFETY: each selector is checked with `respondsToSelector:` before
        // it is sent, with the argument and return types WebKit declares.
        unsafe {
            let responds = |selector| -> bool { msg_send![prefs, respondsToSelector: selector] };
            if !responds(sel!(_setPeerConnectionEnabled:))
                || !responds(sel!(_peerConnectionEnabled))
            {
                return Err("this WebKit has no switch for WebRTC");
            }
            let _: () = msg_send![prefs, _setPeerConnectionEnabled: false];
            let on: bool = msg_send![prefs, _peerConnectionEnabled];
            if on {
                return Err("WebKit's WebRTC switch didn't hold");
            }
        }
        Ok(())
    }

    /// WebKit's name for the link-preconnect feature flag.
    const LINK_PRECONNECT_FEATURE: &str = "LinkPreconnect";

    /// Turns link preconnect off in `prefs` and reads it back (the main
    /// window's, `main_navigation::web_view_configuration`): a `<link
    /// rel="preconnect">` makes WebKit look up and connect to a host the CSP
    /// doesn't govern (001 FR-021, SC-008).
    pub(crate) fn link_preconnect_off(prefs: &WKPreferences) -> Result<(), &'static str> {
        // SAFETY: each selector is checked with `respondsToSelector:` before
        // it is sent, with the argument and return types WebKit declares.
        unsafe {
            let class_lists_features: bool =
                msg_send![WKPreferences::class(), respondsToSelector: sel!(_features)];
            let responds = |selector| -> bool { msg_send![prefs, respondsToSelector: selector] };
            if !class_lists_features
                || !responds(sel!(_setEnabled:forFeature:))
                || !responds(sel!(_isEnabledForFeature:))
            {
                return Err("this WebKit has no switches for its features");
            }
            let features: Retained<NSArray<AnyObject>> =
                msg_send![WKPreferences::class(), _features];
            let preconnect = features.iter().find(|feature| {
                let key: Retained<NSString> = msg_send![&**feature, key];
                key.to_string() == LINK_PRECONNECT_FEATURE
            });
            let Some(preconnect) = preconnect else {
                return Err("this WebKit lists no LinkPreconnect feature");
            };
            let _: () = msg_send![prefs, _setEnabled: false, forFeature: &*preconnect];
            let on: bool = msg_send![prefs, _isEnabledForFeature: &*preconnect];
            if on {
                return Err("WebKit's LinkPreconnect switch didn't hold");
            }
        }
        Ok(())
    }

    /// Turns the PDF HUD (Open in Preview, Download) and WebRTC off in
    /// `prefs`, and reads both back. Any SPI that is missing, any feature
    /// that isn't listed, or a switch that doesn't read back as off is an
    /// `Err`: the caller must then not show a PDF (007 FR-003, FR-004).
    /// `leave_hud_on` is only for the surface check's `--hud-on` variant
    /// (007 FR-003a), which tests the watch with the HUD on: the HUD is then
    /// neither switched nor required to read back off.
    pub(crate) fn switch_off(prefs: &WKPreferences, leave_hud_on: bool) -> Result<(), String> {
        // SAFETY: each selector is checked with `respondsToSelector:` before
        // it is sent, with the argument and return types WebKit declares.
        unsafe {
            let class_lists_features: bool =
                msg_send![WKPreferences::class(), respondsToSelector: sel!(_features)];
            let instance_responds =
                |selector| -> bool { msg_send![prefs, respondsToSelector: selector] };
            for (ok, name) in [
                (class_lists_features, "+[WKPreferences _features]"),
                (instance_responds(sel!(_setEnabled:forFeature:)), "_setEnabled:forFeature:"),
                (instance_responds(sel!(_isEnabledForFeature:)), "_isEnabledForFeature:"),
            ] {
                if !ok {
                    return Err(format!("this WebKit has no {name}"));
                }
            }
            let features: Retained<NSArray<AnyObject>> =
                msg_send![WKPreferences::class(), _features];
            let hud = features.iter().find(|feature| {
                let key: Retained<NSString> = msg_send![&**feature, key];
                key.to_string() == HUD_FEATURE
            });
            let Some(hud) = hud else {
                return Err(format!("this WebKit lists no {HUD_FEATURE} feature"));
            };
            if !leave_hud_on {
                let _: () = msg_send![prefs, _setEnabled: false, forFeature: &*hud];
            }
            let hud_on: bool = !leave_hud_on && msg_send![prefs, _isEnabledForFeature: &*hud];
            if hud_on {
                return Err("WebKit's PDF HUD switch didn't hold".into());
            }
            peer_connection_off(prefs)?;
        }
        Ok(())
    }
}

/// `WKPreferences`'s SPI switches exist, find the HUD's feature and hold
/// both settings off (007 research.md §7); see [`webkit_switches::switch_off`].
/// Must run on the main thread (`setup()` does).
#[cfg(target_os = "macos")]
fn platform_check() -> bool {
    use objc2::MainThreadMarker;
    use objc2_web_kit::WKPreferences;

    let Some(mtm) = MainThreadMarker::new() else {
        log::error!("the PDF viewer check must run on the main thread");
        return false;
    };
    // SAFETY: a fresh, unshared `WKPreferences`.
    let prefs = unsafe { WKPreferences::new(mtm) };
    match webkit_switches::switch_off(&prefs, false) {
        Ok(()) => true,
        Err(why) => {
            log::warn!("the PDF viewer check: {why}");
            false
        }
    }
}

/// The first WebView2 runtime that has every interface the surface uses.
/// Microsoft's API reference dates each to the SDK release that introduced
/// it, and an SDK's APIs need the runtime of the same build or later:
/// `ICoreWebView2Settings3` (`AreBrowserAcceleratorKeysEnabled`) 1.0.864.35,
/// `ICoreWebView2Settings7` (`HiddenPdfToolbarItems`) and `ICoreWebView2_11`
/// (`ContextMenuRequested`) 1.0.1185.39, and `ICoreWebView2_25`
/// (`SaveAsUIShowing`, the newest) 1.0.2739.15, which is runtime 128.0.2739.15.
/// The surface also queries each interface when it is built, so a threshold
/// set too low fails there instead (007 research.md §7).
#[cfg(windows)]
const MIN_WEBVIEW2_VERSION: windows::core::PCWSTR = windows::core::w!("128.0.2739.15");

/// The installed WebView2 runtime is at least [`MIN_WEBVIEW2_VERSION`].
///
/// Run on Windows Server 2025 with runtime 154.0.4258.62.
#[cfg(windows)]
fn platform_check() -> bool {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        CompareBrowserVersions, GetAvailableCoreWebView2BrowserVersionString,
    };
    use windows::core::{PCWSTR, PWSTR};

    let mut installed = PWSTR::null();
    // SAFETY: a null folder asks for the installed runtime; `installed`
    // receives a COM-allocated string, which `take_pwstr` frees.
    if unsafe { GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &mut installed) }
        .is_err()
        || installed.is_null()
    {
        return false;
    }
    let mut order = 0i32;
    // SAFETY: `installed` is a valid, null-terminated string until freed below.
    let compared =
        unsafe { CompareBrowserVersions(PCWSTR(installed.0), MIN_WEBVIEW2_VERSION, &mut order) };
    drop(webview2_com::take_pwstr(installed));
    compared.is_ok() && order >= 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hold_and_a_no_viewer_turn_pdf_preview_off_for_the_run() {
        let config = tempfile::TempDir::new().unwrap();
        let machine = MachineSettings::load(config.path()).unwrap();
        let state = PdfAvailabilityState::default();

        state.mark_no_viewer();
        assert_eq!(
            state.get(),
            PdfAvailability::Unavailable { reason: UnavailableReason::NoViewer }
        );

        state.hold(&machine);
        assert_eq!(state.get(), PdfAvailability::Unavailable { reason: UnavailableReason::Held });
        assert_eq!(
            machine.pdf_preview_hold().unwrap().version.as_deref(),
            Some(env!("CARGO_PKG_VERSION"))
        );
        assert_eq!(
            decide_at_startup(&machine),
            PdfAvailability::Unavailable { reason: UnavailableReason::Held }
        );
    }

    /// The test machine has a WebView2 runtime far newer than the minimum.
    #[cfg(windows)]
    #[test]
    fn the_windows_check_reads_the_installed_runtimes_version() {
        assert!(platform_check());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_linux_check_reads_webkitgtks_version() {
        // Built against WebKitGTK 2.40 or later (Cargo.toml's `v2_40`).
        assert!(platform_check());
    }
}

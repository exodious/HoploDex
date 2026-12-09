//! `services::crash_reports` with the WebView2 environments the app's web
//! views are built in, which have custom crash reporting on (#166).

#[cfg(windows)]
use std::path::Path;

pub use hoplodex_core::services::crash_reports::*;

/// wry's browser arguments, which it adds only when an app gives none (wry
/// 0.55's `webview2/mod.rs`), and which a web view whose environment is built
/// here doesn't get from wry at all, so they are written out here.
#[cfg(windows)]
pub const WRY_DEFAULT_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection";

/// The main window's browser arguments: what wry gave it when it built the
/// environment itself (its defaults and, since Tauri leaves autoplay on, the
/// autoplay policy).
#[cfg(windows)]
pub fn main_browser_args() -> String {
    format!("{WRY_DEFAULT_ARGS} --autoplay-policy=no-user-gesture-required")
}

/// A WebView2 environment for the web view data folder `data_directory`, as
/// wry builds one (the browser arguments `browser_args` and the user's UI
/// language), with custom crash reporting on: WebView2 then sends no crash
/// data to Microsoft, and only writes its dumps locally, where
/// [`sweep_web_view_reports`] deletes them (#166). wry has no setting for it,
/// so the environment is handed to the web view with Tauri's
/// `with_environment`. Call it on the main thread, which the web view is
/// built on and which this pumps messages on while it waits.
#[cfg(windows)]
pub fn web_view_environment(
    data_directory: &Path,
    browser_args: &str,
) -> Result<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Environment, String> {
    use std::sync::mpsc;

    use ::windows::Win32::Foundation::E_POINTER;
    use ::windows::core::{HSTRING, PCWSTR};
    use webview2_com::{
        CoreWebView2EnvironmentOptions, CreateCoreWebView2EnvironmentCompletedHandler,
        Microsoft::Web::WebView2::Win32::{
            CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2EnvironmentOptions,
        },
    };

    // As wry does before it builds one: setup() runs before any window has
    // initialized COM on the main thread. Already initialized is fine.
    // SAFETY: a plain system call with no pointer.
    let _ = unsafe {
        windows_sys::Win32::System::Com::CoInitializeEx(
            std::ptr::null(),
            windows_sys::Win32::System::Com::COINIT_APARTMENTTHREADED as u32,
        )
    };
    let options = CoreWebView2EnvironmentOptions::default();
    // SAFETY: setters of an options object only this function holds.
    unsafe {
        options.set_additional_browser_arguments(browser_args.to_owned());
        options.set_language(user_ui_language());
        options.set_is_custom_crash_reporting_enabled(true);
    }
    let (tx, rx) = mpsc::channel();
    let completed = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
        move |result: ::windows::core::Result<()>, environment| {
            let _ = tx.send(result.and_then(|()| environment.ok_or_else(|| E_POINTER.into())));
            Ok(())
        },
    ));
    // SAFETY: every argument outlives the call; the handler owns what it
    // captures.
    unsafe {
        CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(),
            &HSTRING::from(data_directory),
            &ICoreWebView2EnvironmentOptions::from(options),
            &completed,
        )
    }
    .map_err(|err| format!("could not create the web view's environment: {err}"))?;
    webview2_com::wait_with_pump(rx)
        .map_err(|err| format!("could not create the web view's environment: {err:?}"))?
        .map_err(|err| format!("could not create the web view's environment: {err}"))
}

/// The user's UI language as a locale name ("en-US"), which wry gives
/// WebView2 too.
#[cfg(windows)]
fn user_ui_language() -> String {
    use windows_sys::Win32::Globalization::{
        GetUserDefaultUILanguage, LCIDToLocaleName, LOCALE_ALLOW_NEUTRAL_NAMES,
    };
    use windows_sys::Win32::System::SystemServices::LOCALE_NAME_MAX_LENGTH;

    let mut name = [0u16; LOCALE_NAME_MAX_LENGTH as usize];
    // SAFETY: `name` is a local buffer of the length given.
    let written = unsafe {
        LCIDToLocaleName(
            u32::from(GetUserDefaultUILanguage()),
            name.as_mut_ptr(),
            name.len() as i32,
            LOCALE_ALLOW_NEUTRAL_NAMES,
        )
    };
    // `written` counts the terminating NUL; 0 is a failure, and leaves
    // WebView2 to choose.
    String::from_utf16_lossy(&name[..(written.max(1) as usize - 1)])
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// The main window's environment is built in `setup()`, on a thread
    /// that nothing has initialized COM on yet (#166).
    #[cfg(windows)]
    #[test]
    fn an_environment_is_built_on_a_thread_without_com() {
        let folder = tempfile::TempDir::new().unwrap();
        let path = folder.path().to_owned();
        let built = std::thread::spawn(move || {
            web_view_environment(&path, &main_browser_args()).map(|_| ())
        })
        .join()
        .unwrap();
        assert_eq!(built, Ok(()));
    }
}

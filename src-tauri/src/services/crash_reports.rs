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

/// The switches that keep a web view's traffic on this computer (007
/// research.md §6): all of it goes to `proxy` (`host:port`), loopback too,
/// WebRTC may use no UDP that goes around it, and no name resolves. The proxy
/// alone doesn't stop WebRTC looking up the name of a STUN or TURN server or
/// of a peer, which can carry data out.
#[cfg(windows)]
pub fn proxy_args(proxy: &str) -> String {
    let host = proxy.rsplit_once(':').map_or(proxy, |(host, _)| host);
    format!(
        "--proxy-server=http://{proxy} --proxy-bypass-list=<-loopback> \
         --webrtc-ip-handling-policy=disable_non_proxied_udp \
         --host-resolver-rules=\"MAP * ~NOTFOUND, EXCLUDE {host}\""
    )
}

/// The main window's browser arguments: what wry gave it when it built the
/// environment itself (its defaults and, since Tauri leaves autoplay on, the
/// autoplay policy), and no way out (001 FR-021, SC-008). WebView2 can't
/// remove WebRTC, and the CSP and the navigation filters don't see it, so the
/// window's `proxy` is `main_proxy`'s, which answers nothing. The app's own
/// origins are answered inside the web view, before the proxy; only a
/// development run's page, from `dev_url`, needs to reach its server.
#[cfg(windows)]
pub fn main_browser_args(proxy: &str, dev_url: Option<&tauri::Url>) -> String {
    let mut proxy = proxy_args(proxy);
    if let Some((host, port)) =
        dev_url.and_then(|url| Some((url.host_str()?, url.port_or_known_default()?)))
    {
        proxy = proxy
            .replace("<-loopback>", &format!("<-loopback>;{host}:{port}"))
            .replace("EXCLUDE 127.0.0.1", &format!("EXCLUDE 127.0.0.1, EXCLUDE {host}"));
    }
    format!("{WRY_DEFAULT_ARGS} --autoplay-policy=no-user-gesture-required {proxy}")
}

/// The main window's proxy: a port of the app's own, so no other program can
/// listen there, which closes every connection unread. It is not the PDF
/// preview's tripwire, whose count that surface's checks read, and it logs
/// nothing: WebView2's own background requests arrive here on ordinary runs.
/// If none can be bound it is the discard port, so the window still opens.
/// An `e2e` build always uses that one, where the #73 spec listens for a
/// request that got past the request filter.
#[cfg(any(windows, test))]
pub fn main_proxy() -> String {
    const DISCARD: &str = "127.0.0.1:9";
    if cfg!(feature = "e2e") {
        return DISCARD.into();
    }
    // The listener's thread holds the port until the process exits.
    match crate::services::preview::tripwire::Tripwire::bind(None) {
        Ok(tripwire) => tripwire.addr().to_string(),
        Err(err) => {
            log::warn!("could not hold a port for the main window's proxy: {err}");
            DISCARD.into()
        }
    }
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

#[cfg(all(test, not(feature = "e2e")))]
mod proxy_tests {
    #[test]
    fn the_main_windows_proxy_port_is_held() {
        let proxy: std::net::SocketAddr = super::main_proxy().parse().unwrap();
        assert!(proxy.ip().is_loopback());
        let taken = std::net::TcpListener::bind(proxy).unwrap_err();
        assert_eq!(taken.kind(), std::io::ErrorKind::AddrInUse);
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn the_main_window_has_no_way_out() {
        let args = main_browser_args("127.0.0.1:50000", None);
        for switch in [
            "--proxy-server=http://127.0.0.1:50000 ",
            "--proxy-bypass-list=<-loopback> ",
            "--webrtc-ip-handling-policy=disable_non_proxied_udp ",
            "--host-resolver-rules=\"MAP * ~NOTFOUND, EXCLUDE 127.0.0.1\"",
        ] {
            assert!(args.contains(switch), "{args}");
        }
        let dev = tauri::Url::parse("http://localhost:1420").unwrap();
        let args = main_browser_args("127.0.0.1:50000", Some(&dev));
        assert!(args.contains("--proxy-bypass-list=<-loopback>;localhost:1420 "), "{args}");
        assert!(args.contains("EXCLUDE 127.0.0.1, EXCLUDE localhost\""), "{args}");
    }

    /// The main window's environment is built in `setup()`, on a thread
    /// that nothing has initialized COM on yet (#166).
    #[cfg(windows)]
    #[test]
    fn an_environment_is_built_on_a_thread_without_com() {
        let folder = tempfile::TempDir::new().unwrap();
        let path = folder.path().to_owned();
        let built = std::thread::spawn(move || {
            web_view_environment(&path, &main_browser_args(&main_proxy(), None)).map(|_| ())
        })
        .join()
        .unwrap();
        assert_eq!(built, Ok(()));
    }
}

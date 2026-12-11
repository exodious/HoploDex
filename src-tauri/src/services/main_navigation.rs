//! Where the main window's web view may navigate (#73).
//!
//! The main web view shows the app's own page and nothing else. Its content
//! security policy stops the page's scripts reaching the network, but a
//! top-level navigation (a link, a script setting `location`, a redirect, a
//! dropped file) is not governed by it, and could carry data out in the URL
//! or replace the app with another page. So the window gets a native
//! navigation allowlist: the origin the app is served from, and in a
//! development run the dev server's. Everything else is refused, and so is a
//! new window (`on_new_window` denies it, main.rs).
//!
//! On Windows the navigation handler is not enough on its own: WebView2 may
//! send a navigation's GET request while `NavigationStarting` is still being
//! answered ("for performance reasons, GET HTTP requests may happen, while
//! the host is responding", per Microsoft's documentation of its `Cancel`),
//! so a refused navigation leaves the window on the app but its URL, and
//! whatever the URL carries, has reached the server. So the main web view
//! there also gets a request filter (`refuse_foreign_documents`), as the PDF
//! surface has: a document request to anywhere but the app's origins is
//! answered by the web view itself and never goes out.
//!
//! The PDF surface's child web view has its own, narrower allowlist
//! (`services::preview::surface`, 007 research.md §6); this is the main window's
//! (007 research.md §6, amended for #73).

use tauri::Url;

/// The origin Tauri serves the packaged frontend from: `tauri://localhost`
/// on Linux and macOS, `http://tauri.localhost` on Windows (WebView2 has no
/// custom schemes, so wry maps `tauri:` to that host). HoploDex does not set
/// `useHttpsScheme`, so the `https` form is not an app origin.
pub fn packaged_origin(windows: bool) -> Url {
    let origin = if windows { "http://tauri.localhost" } else { "tauri://localhost" };
    Url::parse(origin).expect("a constant URL")
}

/// The origins the main web view may be on: the packaged one for this OS
/// and, only when a development run supplies it, the dev server's.
pub fn app_origins(windows: bool, dev_url: Option<&Url>) -> Vec<Url> {
    let mut origins = vec![packaged_origin(windows)];
    origins.extend(dev_url.cloned());
    origins
}

/// Whether the main web view may navigate to `target`: only a page of one of
/// the app's `origins`, compared by scheme, host and port. The comparison is
/// on the parsed URL's parts, never on text, so a look-alike host
/// (`tauri.localhost.evil.com`) or userinfo (`tauri://localhost@evil.com`,
/// whose host is `evil.com`) doesn't pass; a URL that carries userinfo at
/// all is refused. `file:`, `data:`, `blob:`, `javascript:` and `about:`
/// have no matching origin.
pub fn navigation_allowed(origins: &[Url], target: &Url) -> bool {
    if !target.username().is_empty() || target.password().is_some() {
        return false;
    }
    origins.iter().any(|origin| {
        target.scheme() == origin.scheme()
            && target.host_str().is_some()
            && target.host_str() == origin.host_str()
            && target.port_or_known_default() == origin.port_or_known_default()
    })
}

/// The main window's WebKit configuration, with WebRTC and link preconnect
/// off: either would send whatever a compromised page can read to a server of
/// its choosing, past the CSP and the navigation allowlist (001 FR-021,
/// SC-008). Its data store is
/// the non-persistent one, set here because wry keeps the store of a
/// configuration it is given, whatever `incognito` says.
#[cfg(target_os = "macos")]
pub fn web_view_configuration()
-> Result<objc2::rc::Retained<objc2_web_kit::WKWebViewConfiguration>, &'static str> {
    use objc2_web_kit::{WKWebViewConfiguration, WKWebsiteDataStore};

    let mtm = objc2::MainThreadMarker::new().ok_or("not on the main thread")?;
    // SAFETY: a fresh configuration, not yet any web view's.
    let config = unsafe { WKWebViewConfiguration::new(mtm) };
    // SAFETY: as above.
    unsafe { config.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm)) };
    // A WebKit without the switch still opens the app: refusing to would shut
    // the user out of their records. The E2E spec fails on such a WebKit.
    // SAFETY: as above.
    let preferences = unsafe { config.preferences() };
    if let Err(why) =
        crate::services::preview::availability::webkit_switches::peer_connection_off(&preferences)
    {
        log::warn!("WebRTC could not be turned off in the main window: {why}");
    }
    // Likewise: the E2E spec fails on a WebKit that has renamed it.
    if let Err(why) =
        crate::services::preview::availability::webkit_switches::link_preconnect_off(&preferences)
    {
        log::warn!("link preconnect could not be turned off in the main window: {why}");
    }
    Ok(config)
}

/// Turns WebKit's `LinkPreconnect` feature off in the main web view and reads
/// it back (001 FR-021, SC-008): a `<link rel="preconnect">` makes WebKitGTK
/// look up and connect to a host of the page's choosing, which the CSP doesn't
/// govern. The feature is found by its identifier, and the functions
/// (WebKitGTK 2.42 and later) by name at run time, so an older WebKitGTK only
/// gets a warning and the package needs no newer one. From `setup()`, right
/// after the window is built, before the page can run.
#[cfg(target_os = "linux")]
pub fn link_preconnect_off(view: &webkit2gtk::WebView) -> Result<(), &'static str> {
    use std::ffi::{CStr, c_char, c_void};
    use webkit2gtk::{WebViewExt, glib::translate::ToGlibPtr};

    /// A WebKitGTK function, by name, where this one has it.
    fn symbol<F: Copy>(name: &CStr) -> Option<F> {
        assert_eq!(size_of::<F>(), size_of::<*mut c_void>());
        // SAFETY: a lookup by a NUL-terminated name in the loaded libraries.
        let found = unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) };
        // SAFETY: `F` is the pointer type of the function `name` names.
        (!found.is_null()).then(|| unsafe { std::mem::transmute_copy(&found) })
    }
    type Features = unsafe extern "C" fn() -> *mut c_void;
    type Length = unsafe extern "C" fn(*mut c_void) -> usize;
    type At = unsafe extern "C" fn(*mut c_void, usize) -> *mut c_void;
    type Identifier = unsafe extern "C" fn(*mut c_void) -> *const c_char;
    type Set = unsafe extern "C" fn(*mut c_void, *mut c_void, i32);
    type Enabled = unsafe extern "C" fn(*mut c_void, *mut c_void) -> i32;
    type Unref = unsafe extern "C" fn(*mut c_void);

    const NO_SWITCHES: &str = "this WebKitGTK has no switches for its features";
    let (
        Some(all),
        Some(length),
        Some(at),
        Some(identifier),
        Some(set),
        Some(enabled),
        Some(unref),
    ) = (
        symbol::<Features>(c"webkit_settings_get_all_features"),
        symbol::<Length>(c"webkit_feature_list_get_length"),
        symbol::<At>(c"webkit_feature_list_get"),
        symbol::<Identifier>(c"webkit_feature_get_identifier"),
        symbol::<Set>(c"webkit_settings_set_feature_enabled"),
        symbol::<Enabled>(c"webkit_settings_get_feature_enabled"),
        symbol::<Unref>(c"webkit_feature_list_unref"),
    )
    else {
        return Err(NO_SWITCHES);
    };
    let settings = WebViewExt::settings(view).ok_or("the main web view has no settings")?;
    let settings: *mut webkit2gtk::ffi::WebKitSettings = settings.to_glib_none().0;
    let settings: *mut c_void = settings.cast();
    // SAFETY: the functions are WebKitGTK's, with the signatures above; the
    // list is ours until `unref`, and the feature is the list's, used before
    // it; `settings` is the live web view's, on the main thread.
    unsafe {
        let list = all();
        let found = (0..length(list))
            .map(|i| at(list, i))
            .find(|&feature| CStr::from_ptr(identifier(feature)).to_bytes() == b"LinkPreconnect");
        let result = match found {
            None => Err("this WebKitGTK lists no LinkPreconnect feature"),
            Some(feature) => {
                set(settings, feature, 0);
                if enabled(settings, feature) == 0 {
                    Ok(())
                } else {
                    Err("WebKitGTK's LinkPreconnect switch didn't hold")
                }
            }
        };
        unref(list);
        result
    }
}

/// How long `refuse_foreign_documents` waits for the web view to be set up.
/// From `setup()`, on the main thread, it is done before `with_webview`
/// returns; this is for a call from elsewhere.
#[cfg(windows)]
const FILTER_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// Gives the main web view a request filter on Windows (see the module
/// comment): every document request, a navigation's included, is checked
/// with `navigation_allowed` before it goes out, and one to anywhere else is
/// answered with a 403 by the web view. Other requests are left to the CSP,
/// and to the handlers of the other filters (the handler checks the request's
/// context, because it is also run for theirs).
/// An error means the filter isn't in place, and the app shouldn't start.
#[cfg(windows)]
pub fn refuse_foreign_documents<R: tauri::Runtime>(
    window: &tauri::WebviewWindow<R>,
    origins: Vec<Url>,
) -> tauri::Result<()> {
    use ::windows::core::{HSTRING, PWSTR, Result as ComResult};
    use std::sync::mpsc;
    use webview2_com::{
        Microsoft::Web::WebView2::Win32::{
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
        },
        WebResourceRequestedEventHandler, take_pwstr,
    };

    let (done, result) = mpsc::channel::<ComResult<()>>();
    window.with_webview(move |platform| {
        // SAFETY: COM calls on the web view's own objects, made on the
        // thread that owns them; each out-parameter is a local that
        // outlives its call.
        let set = (|| unsafe {
            let environment = platform.environment();
            let webview = platform.controller().CoreWebView2()?;
            webview.AddWebResourceRequestedFilter(
                &HSTRING::from("*"),
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
            )?;
            let mut token = 0i64;
            webview.add_WebResourceRequested(
                &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    // WebView2 runs every handler for a request that matches
                    // any filter, so this one also sees what wry's own filters
                    // cover: the IPC custom protocol (`http://ipc.localhost`),
                    // for every context. Answering its CORS preflight with a
                    // 403 breaks that protocol, and Tauri falls back to
                    // `postMessage` (008 research.md §2). Leave all but documents.
                    let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
                    args.ResourceContext(&mut context)?;
                    if context != COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT {
                        return Ok(());
                    }
                    let mut uri = PWSTR::null();
                    args.Request()?.Uri(&mut uri)?;
                    let uri = take_pwstr(uri);
                    if Url::parse(&uri).is_ok_and(|url| navigation_allowed(&origins, &url)) {
                        return Ok(());
                    }
                    let refusal = environment.CreateWebResourceResponse(
                        None,
                        403,
                        &HSTRING::from("Blocked"),
                        &HSTRING::new(),
                    )?;
                    args.SetResponse(&refusal)
                })),
                &mut token,
            )
        })();
        let _ = done.send(set);
    })?;
    match result.recv_timeout(FILTER_TIMEOUT) {
        Ok(Ok(())) => Ok(()),
        Ok(Err(e)) => Err(std::io::Error::other(format!(
            "the main window's request filter could not be set: {e}"
        ))
        .into()),
        Err(_) => {
            Err(std::io::Error::other("the main window's request filter was not set in time")
                .into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    fn packaged(windows: bool) -> Vec<Url> {
        app_origins(windows, None)
    }

    #[test]
    fn the_packaged_page_is_allowed_in_the_form_each_os_serves_it() {
        // Linux and macOS.
        assert!(navigation_allowed(&packaged(false), &url("tauri://localhost")));
        assert!(navigation_allowed(&packaged(false), &url("tauri://localhost/")));
        assert!(navigation_allowed(&packaged(false), &url("tauri://localhost/index.html?x=1#y")));
        // Windows.
        assert!(navigation_allowed(&packaged(true), &url("http://tauri.localhost")));
        assert!(navigation_allowed(&packaged(true), &url("http://tauri.localhost/")));
        assert!(navigation_allowed(&packaged(true), &url("http://tauri.localhost/assets/a.js")));
    }

    #[test]
    fn one_oss_form_is_not_anothers() {
        assert!(!navigation_allowed(&packaged(false), &url("http://tauri.localhost/")));
        assert!(!navigation_allowed(&packaged(false), &url("https://tauri.localhost/")));
        assert!(!navigation_allowed(&packaged(true), &url("tauri://localhost/")));
        // HoploDex does not use the https form on Windows.
        assert!(!navigation_allowed(&packaged(true), &url("https://tauri.localhost/")));
    }

    #[test]
    fn a_foreign_page_is_refused() {
        for windows in [false, true] {
            let origins = packaged(windows);
            for target in [
                "http://example.com/",
                "https://example.com/collect?data=secret",
                "http://localhost/",
                "http://127.0.0.1:8080/",
                "http://[::1]/",
                "https://localhost/",
                "http://tauri.localhost:8080/",
                "tauri://localhost:1234/",
                "tauri://example.com/",
                "ws://localhost/",
                "ftp://tauri.localhost/",
            ] {
                assert!(
                    !navigation_allowed(&origins, &url(target)),
                    "{target} (windows: {windows})"
                );
            }
        }
    }

    #[test]
    fn other_schemes_are_refused() {
        for windows in [false, true] {
            let origins = packaged(windows);
            for target in [
                "file:///etc/passwd",
                "file://localhost/etc/passwd",
                "data:text/html,<script>alert(1)</script>",
                "javascript:alert(1)",
                "blob:tauri://localhost/00000000-0000-0000-0000-000000000000",
                "blob:http://tauri.localhost/00000000-0000-0000-0000-000000000000",
                "about:blank",
                "hdpreview://localhost/abc/document.pdf",
                "asset://localhost/etc/passwd",
                "ipc://localhost/get_database_status",
            ] {
                assert!(
                    !navigation_allowed(&origins, &url(target)),
                    "{target} (windows: {windows})"
                );
            }
        }
    }

    #[test]
    fn look_alike_hosts_and_userinfo_are_refused() {
        let linux = packaged(false);
        for target in [
            "tauri://localhost.evil.com/",
            "tauri://evil.com/localhost",
            "tauri://localhost@evil.com/",
            "tauri://localhost:pw@evil.com/",
            "tauri://user@localhost/",
            "tauri://user:pw@localhost/",
            "tauri://xlocalhost/",
            "tauri://localhostx/",
            "tauri://evil.localhost/",
        ] {
            assert!(!navigation_allowed(&linux, &url(target)), "{target}");
        }
        let windows = packaged(true);
        for target in [
            "http://tauri.localhost.evil.com/",
            "http://tauri.localhost@evil.com/",
            "http://tauri.localhost:80@evil.com/",
            "http://tauri.localhost%2f@evil.com/",
            "http://user@tauri.localhost/",
            "http://evil.com/?http://tauri.localhost/",
            "http://evil.com#@tauri.localhost/",
            "http://tauri.localhost.@evil.com/",
            "http://evil.tauri.localhost/",
            "http://xtauri.localhost/",
        ] {
            assert!(!navigation_allowed(&windows, &url(target)), "{target}");
        }
    }

    #[test]
    fn the_dev_server_is_allowed_only_when_one_is_given() {
        let dev = url("http://localhost:1420");
        let with_dev = app_origins(false, Some(&dev));
        assert!(navigation_allowed(&with_dev, &url("http://localhost:1420/")));
        assert!(navigation_allowed(&with_dev, &url("http://localhost:1420/src/main.tsx")));
        assert!(navigation_allowed(&with_dev, &url("tauri://localhost/")));
        // Not another port, host or scheme.
        assert!(!navigation_allowed(&with_dev, &url("http://localhost:1421/")));
        assert!(!navigation_allowed(&with_dev, &url("http://localhost/")));
        assert!(!navigation_allowed(&with_dev, &url("http://127.0.0.1:1420/")));
        assert!(!navigation_allowed(&with_dev, &url("https://localhost:1420/")));
        // Without it (a release or E2E build), the dev server is just a
        // foreign page.
        assert!(!navigation_allowed(&packaged(false), &url("http://localhost:1420/")));
    }
}

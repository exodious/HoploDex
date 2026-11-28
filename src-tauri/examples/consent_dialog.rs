// The native confirmation, alone, for screenshots (017 research.md §4,
// 017 quickstart.md M1). The screenshot walk can't show it: the web view
// doesn't draw it, and an E2E build answers it through `E2eConsent` without
// showing it. This shows one request through the app's own `DialogConsent`,
// over a blank main window, as `open_document`, `set_document_opening` and the
// export ask it:
//
//   cargo build --profile e2e --example consent_dialog --features custom-protocol,e2e
//   target/e2e/examples/consent_dialog document|document-first|setting|export [--scratch DIR]
//
// `document` is "Purchase receipt.pdf", a PDF; `document-first` adds the
// session's line (the setting is "Open in another app"); `export` is 3 records
// to "Shared drive". It prints the dialog's title, then the answer, and exits.
// It opens no database and reads no setting or keyring. Run it with a
// throwaway HOME (and every XDG_* folder on Linux, under xvfb-run there), as
// scripts/window-controls-check.sh does; on Windows the web view's data
// folder is under `--scratch` (a temporary folder without it).

use std::{path::PathBuf, sync::Mutex};

use hoplodex_lib::services::consent::{Consent, ConsentRequest, DialogConsent};
use tauri::{WebviewUrl, WebviewWindowBuilder};

fn usage() -> ! {
    eprintln!("usage: consent_dialog document|document-first|setting|export [--scratch DIR]");
    std::process::exit(3)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let which = args.next().unwrap_or_default();
    let mut scratch = None::<PathBuf>;
    while let Some(flag) = args.next() {
        match (flag.as_str(), args.next()) {
            ("--scratch", Some(dir)) => scratch = Some(dir.into()),
            _ => usage(),
        }
    }
    let request = match which.as_str() {
        "document" | "document-first" => ConsentRequest::Document {
            name: "Purchase receipt.pdf".into(),
            kind: "PDF".into(),
            first_of_session_with_external: which == "document-first",
        },
        "setting" => ConsentRequest::Setting,
        "export" => ConsentRequest::NetworkExport { folder: "Shared drive".into(), records: 3 },
        _ => usage(),
    };
    let temp = scratch.is_none().then(|| tempfile::tempdir().unwrap());
    let scratch = scratch.unwrap_or_else(|| temp.as_ref().unwrap().path().to_path_buf());
    #[cfg(not(windows))]
    let _ = &scratch;

    let mut ctx = tauri::generate_context!();
    ctx.config_mut().app.windows.clear();
    let request = Mutex::new(Some(request));
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            let main = WebviewWindowBuilder::new(
                app,
                "main",
                WebviewUrl::External("about:blank".parse().unwrap()),
            )
            .title("HoploDex consent dialog")
            .inner_size(900.0, 600.0)
            .incognito(true);
            #[cfg(windows)]
            let main = main.data_directory(scratch.join("main-webview"));
            main.build()?;
            let request = request.lock().unwrap().take().expect("setup runs once");
            let app = app.handle().clone();
            std::thread::spawn(move || {
                println!("title: {}", request.title());
                let answer = DialogConsent::new(app.clone()).ask(request);
                println!("answer: {answer:?}");
                app.exit(0);
            });
            Ok(())
        })
        .build(ctx)
        .expect("the example's app failed to build")
        .run(|_, _| {});
    drop(temp);
}

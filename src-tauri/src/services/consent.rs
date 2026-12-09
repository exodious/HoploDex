//! `services::consent` with the app's native dialog.

use tauri_plugin_dialog::MessageDialogKind;

pub use hoplodex_core::services::consent::*;

/// The request's dialog kind in `tauri-plugin-dialog`'s terms.
pub trait DialogKindExt {
    fn dialog_kind(&self) -> MessageDialogKind;
}

impl DialogKindExt for ConsentRequest {
    fn dialog_kind(&self) -> MessageDialogKind {
        match self.kind() {
            DialogKind::Info => MessageDialogKind::Info,
            DialogKind::Warning => MessageDialogKind::Warning,
        }
    }
}

/// The app's confirmation: a native message dialog on `tauri-plugin-dialog`, of
/// the request's kind, parented to the main window.
pub struct DialogConsent<R: tauri::Runtime> {
    app: tauri::AppHandle<R>,
}

impl<R: tauri::Runtime> DialogConsent<R> {
    pub fn new(app: tauri::AppHandle<R>) -> Self {
        Self { app }
    }
}

impl<R: tauri::Runtime> Consent for DialogConsent<R> {
    fn ask(&self, request: ConsentRequest) -> ConsentAnswer {
        use tauri::Manager;
        use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

        let (answered, answer) = std::sync::mpsc::channel();
        let mut dialog = self
            .app
            .dialog()
            .message(request.body())
            .title(request.title())
            .kind(request.dialog_kind())
            .buttons(MessageDialogButtons::OkCancelCustom(
                request.confirm_label().to_owned(),
                "Cancel".to_owned(),
            ));
        if let Some(window) = self.app.get_window("main") {
            dialog = dialog.parent(&window);
        }
        dialog.show(move |open| {
            let _ = answered.send(open);
        });
        // A dialog that never reports back (the app is going away) is a
        // Cancel: nothing is written.
        match answer.recv() {
            Ok(true) => ConsentAnswer::Open,
            _ => ConsentAnswer::Cancel,
        }
    }
}

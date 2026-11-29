//! The native confirmation's text and the session's consent rule
//! (007 research.md §16, §17; 017 contracts/ui-document-opening.md §2).
//!
//! Handing a document to another app, or an export to a folder that may be on
//! another computer, is decided by the user in a native dialog that Rust
//! shows, with text Rust builds from the stored file name or the chosen
//! folder, so a compromised web view can neither answer it nor put another
//! name in front of the user. [`Consent`] is the seam: the app's
//! [`DialogConsent`] shows the dialog, an E2E build's `E2eConsent` answers
//! from the environment, and the tests' fake records what it was asked.

use tauri_plugin_dialog::MessageDialogKind;

use crate::models::document_opening::DocumentOpening;

/// How the user answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsentAnswer {
    /// "Open in another app".
    Open,
    /// "Cancel", Escape, or the dialog could not be shown: nothing is
    /// written and nothing starts.
    Cancel,
}

/// What the user is asked about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConsentRequest {
    /// Opening one document (`open_document`).
    Document {
        /// The stored file name.
        name: String,
        /// The document type's label, "PDF" or "Word".
        kind: String,
        /// The setting is "Open in another app" and this session has not
        /// confirmed yet: the dialog adds that it won't ask again.
        first_of_session_with_external: bool,
    },
    /// Choosing "Open in another app" as this computer's setting
    /// (`set_document_opening`).
    Setting,
    /// An export to a folder that may be on another computer
    /// (`export_collection`).
    NetworkExport {
        /// The folder, as the chooser gave it.
        folder: String,
        /// The firearms, accessories and insurance policies the export holds
        /// (016 research.md §3).
        records: usize,
    },
}

/// The longest file name the dialog's title shows, in characters.
const NAME_LIMIT: usize = 120;

impl ConsentRequest {
    /// The dialog's title.
    pub fn title(&self) -> String {
        match self {
            Self::Document { name, .. } => {
                format!("Open \u{201C}{}\u{201D} in another app?", display_name(name))
            }
            Self::Setting => "Open documents in another app?".to_owned(),
            Self::NetworkExport { .. } => {
                "Export to a folder that may be on another computer?".to_owned()
            }
        }
    }

    /// The button that says yes.
    pub fn confirm_label(&self) -> &'static str {
        match self {
            Self::NetworkExport { .. } => "Export",
            Self::Document { .. } | Self::Setting => "Open in another app",
        }
    }

    /// The dialog's kind: informational to open in another app, so it reads as
    /// information rather than an alarm (017 FR-007); a warning for an export
    /// to another computer, as before (017 FR-010).
    pub fn dialog_kind(&self) -> MessageDialogKind {
        match self {
            Self::Document { .. } | Self::Setting => MessageDialogKind::Info,
            Self::NetworkExport { .. } => MessageDialogKind::Warning,
        }
    }

    /// The dialog's text (017 contracts/ui-document-opening.md §2): 007
    /// FR-009's (a), where the copy goes and who can read it, and (d), that it
    /// goes away with the changes saved to it (017 FR-006, FR-008). The other
    /// app's own copies and its internet access are true of any file opened in
    /// any app, so they aren't said.
    pub fn body(&self) -> String {
        match self {
            Self::Document { kind, first_of_session_with_external, .. } => {
                let mut body = format!(
                    "HoploDex will put a copy of this document on this computer, where other apps \
                     can read it, and open it in the app this computer uses for {} documents.\n\n\
                     HoploDex deletes its copy when this database is closed or locked, so changes \
                     saved to it aren't kept.",
                    kind_in_sentence(kind)
                );
                if *first_of_session_with_external {
                    body.push_str(
                        "\n\nYou won't be asked again until this database is closed or locked.",
                    );
                }
                body
            }
            Self::Setting => "Each document you open will be copied to this computer, where \
                 other apps can read it, and opened in the app this computer uses for its type. \
                 HoploDex deletes its copies when the database is closed or locked, so changes \
                 saved to them aren't kept.\n\nThis applies to every database on this computer. \
                 You'll be asked once each time a database is opened or unlocked."
                .to_owned(),
            Self::NetworkExport { folder, records } => {
                let records = match records {
                    1 => "1 record".to_owned(),
                    n => format!("{n} records"),
                };
                format!(
                    "\u{201C}{}\u{201D} may be on another computer. HoploDex will write {records} \
                     there, unprotected: anyone who can read that folder can open the export, \
                     including whoever runs the computer that shares it.",
                    display_name(folder)
                )
            }
        }
    }
}

/// A kind label inside a sentence, by the page's rule (007
/// contracts/ui-document-preview.md §3, `kindInSentence` in
/// src/features/media/documentKind.ts): "Plain text" and "Spreadsheet" are
/// lower-cased; the acronyms, an extension in capitals, the OpenDocument names
/// and the product name Word keep their case.
fn kind_in_sentence(label: &str) -> String {
    let mut chars = label.chars();
    let starts_as_a_word = matches!(
        (chars.next(), chars.next()),
        (Some(first), Some(second)) if first.is_ascii_uppercase() && second.is_ascii_lowercase()
    );
    let kept = ["OpenDocument", "Word"].iter().any(|name| {
        label.strip_prefix(name).is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
    });
    if starts_as_a_word && !kept {
        let mut chars = label.chars();
        chars.next().map(|first| first.to_ascii_lowercase()).into_iter().chain(chars).collect()
    } else {
        label.to_owned()
    }
}

/// A stored name as the title shows it: control characters (and the
/// characters that reorder text, which can make one name read as another)
/// replaced, and cut to [`NAME_LIMIT`] characters with an ellipsis.
pub(crate) fn display_name(name: &str) -> String {
    let cleaned: String =
        name.chars().map(|c| if c.is_control() || is_bidi_control(c) { '_' } else { c }).collect();
    if cleaned.chars().count() <= NAME_LIMIT {
        return cleaned;
    }
    let mut cut: String = cleaned.chars().take(NAME_LIMIT - 1).collect();
    cut.push('\u{2026}');
    cut
}

fn is_bidi_control(c: char) -> bool {
    matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// Whether an external open must ask (007 research.md §17): always, unless the
/// setting is "Open in another app" and this session has already been
/// answered "Open in another app". Every external open goes through this.
pub fn needs_consent(setting: DocumentOpening, confirmed_this_session: bool) -> bool {
    !(setting == DocumentOpening::External && confirmed_this_session)
}

/// Asks the user. Blocks until they answer, so a caller must not hold the
/// session's lock (007 research.md §16).
pub trait Consent: Send + Sync {
    fn ask(&self, request: ConsentRequest) -> ConsentAnswer;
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

/// The E2E build's stand-in for the dialog, which no WebDriver can click:
/// `HOPLODEX_E2E_CONSENT=open` answers yes, anything else (or nothing)
/// "Cancel", and each request's title and text, on one line, is appended to the file
/// named by `HOPLODEX_E2E_CONSENT_LOG`, for the specs to read. Never in a
/// release build (`scripts/check-no-webdriver.mjs`).
#[cfg(feature = "e2e")]
pub struct E2eConsent;

#[cfg(feature = "e2e")]
impl Consent for E2eConsent {
    fn ask(&self, request: ConsentRequest) -> ConsentAnswer {
        use std::io::Write;

        if let Some(log) = std::env::var_os("HOPLODEX_E2E_CONSENT_LOG") {
            let written = std::fs::OpenOptions::new().create(true).append(true).open(log).and_then(
                |mut file| {
                    writeln!(file, "{} {}", request.title(), request.body().replace('\n', " "))
                },
            );
            if let Err(err) = written {
                log::warn!("could not write the consent log: {err}");
            }
        }
        match std::env::var("HOPLODEX_E2E_CONSENT").as_deref() {
            Ok("open") => ConsentAnswer::Open,
            _ => ConsentAnswer::Cancel,
        }
    }
}

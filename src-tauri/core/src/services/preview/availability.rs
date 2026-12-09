//! Whether PDF preview is available, and why not (007 research.md §7, §17).

use std::sync::{Arc, Mutex};

use crate::services::machine_settings::MachineSettings;

/// Why PDF preview is off on this computer (007 FR-003a).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnavailableReason {
    /// A copy written by the PDF viewer was caught during this version of
    /// HoploDex; PDF preview stays off until a different version starts.
    Held,
    /// The startup check of the web view's PDF switches failed.
    CheckFailed,
    /// The web view has no PDF viewer: a surface turned its PDF into a
    /// download this run.
    NoViewer,
}

impl UnavailableReason {
    /// The reason's sentence, shown after "PDFs can't be previewed on this
    /// computer." (007 contracts/ui-document-preview.md §3).
    pub fn message(self) -> &'static str {
        match self {
            Self::Held => {
                "This computer's PDF viewer saved a copy of a document to disk, so PDF previews \
                 are off until HoploDex is updated."
            }
            Self::CheckFailed => {
                "HoploDex couldn't confirm that this computer's PDF viewer is kept from saving \
                 copies of documents to disk."
            }
            Self::NoViewer => "This computer's web view has no built-in PDF viewer.",
        }
    }
}

/// Whether PDFs are previewed on this computer in this run (007 data-model.md
/// "In memory, per run"). TIFF and text are unaffected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PdfAvailability {
    Available,
    Unavailable { reason: UnavailableReason },
}

impl PdfAvailability {
    pub fn is_available(&self) -> bool {
        matches!(self, Self::Available)
    }

    /// Decides at startup (007 research.md §7, §17): this version's hold keeps
    /// PDF preview off, then the OS check. A hold for another version is
    /// cleared, so this version tries again. `os_check_passed` is the
    /// desktop crate's `os_check`'s answer.
    pub fn at_startup(
        machine: &MachineSettings,
        running_version: &str,
        os_check_passed: bool,
    ) -> Self {
        machine.clear_stale_hold(running_version);
        let held = machine
            .pdf_preview_hold()
            .is_some_and(|hold| hold.version.as_deref() == Some(running_version));
        if held {
            Self::Unavailable { reason: UnavailableReason::Held }
        } else if !os_check_passed {
            Self::Unavailable { reason: UnavailableReason::CheckFailed }
        } else {
            Self::Available
        }
    }
}

/// [`PdfAvailability`] as the app's state: decided at startup and changed at run
/// time (`NoViewer`, and `Held` when the watch catches a copy).
///
/// A handle to shared state: a clone is the same availability, so the
/// preview commands' `PreviewEnv` and the document list read one value.
#[derive(Debug, Clone)]
pub struct PdfAvailabilityState(Arc<Mutex<PdfAvailability>>);

impl PdfAvailabilityState {
    pub fn new(initial: PdfAvailability) -> Self {
        Self(Arc::new(Mutex::new(initial)))
    }

    pub fn get(&self) -> PdfAvailability {
        *self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn set(&self, availability: PdfAvailability) {
        *self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = availability;
    }
}

impl PdfAvailabilityState {
    /// The watch caught a copy the PDF viewer wrote (macOS, 007 research.md §7):
    /// PDF preview stays off until a different version of HoploDex runs. The
    /// hold is written to `machine.json` and takes effect now.
    pub fn hold(&self, machine: &MachineSettings) {
        machine.hold_pdf_preview(env!("CARGO_PKG_VERSION"));
        self.set(PdfAvailability::Unavailable { reason: UnavailableReason::Held });
    }

    /// A surface's web view turned its PDF into a download: it has no
    /// built-in PDF viewer (007 research.md §4).
    pub fn mark_no_viewer(&self) {
        self.set(PdfAvailability::Unavailable { reason: UnavailableReason::NoViewer });
    }
}

impl Default for PdfAvailabilityState {
    fn default() -> Self {
        Self::new(PdfAvailability::Available)
    }
}

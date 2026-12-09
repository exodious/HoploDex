//! The backend's services (`hoplodex_core::services`), with the desktop's
//! parts of the ones that reach the shell.

pub use hoplodex_core::services::*;

pub mod chooser;
pub mod consent;
pub mod crash_reports;
pub mod main_navigation;
pub mod passphrase_dialog;
pub mod preview;

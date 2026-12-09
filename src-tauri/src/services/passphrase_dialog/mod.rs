//! `services::passphrase_dialog` with the OS's own dialog.

pub mod native;

pub use hoplodex_core::services::passphrase_dialog::*;
pub use native::NativeDialog;

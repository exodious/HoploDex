//! `services::preview` with what draws a preview: the PDF surface, its
//! protocol, its sandbox probe and the checks of the web view (007
//! research.md §20).

pub use hoplodex_core::services::preview::*;

pub mod availability;
pub mod protocol_handler;
#[cfg(target_os = "linux")]
pub mod sandbox_probe;
pub mod surface;

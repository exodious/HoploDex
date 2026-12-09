//! The app's passphrase dialog, in each OS's own toolkit: GTK on Linux,
//! AppKit on macOS and Win32 on Windows. What it shows comes from
//! [`Controller`] (the core's), shared by all three, so the rules and words are the same
//! everywhere and only the drawing differs.

#[cfg(target_os = "macos")]
mod appkit;
#[cfg(target_os = "linux")]
mod gtk;
#[cfg(windows)]
mod win32;

use std::sync::mpsc::Sender;

#[cfg(target_os = "macos")]
use appkit as platform;
#[cfg(target_os = "linux")]
use gtk as platform;
#[cfg(windows)]
use win32 as platform;

pub use hoplodex_core::services::passphrase_dialog::native::*;

use super::{DialogWindow, Event, PassphraseDialog, Request};

/// The OS's own dialog, modal to the app's main window.
pub struct NativeDialog<R: tauri::Runtime> {
    app: tauri::AppHandle<R>,
}

impl<R: tauri::Runtime> NativeDialog<R> {
    pub fn new(app: tauri::AppHandle<R>) -> Self {
        Self { app }
    }
}

impl<R: tauri::Runtime> PassphraseDialog for NativeDialog<R> {
    fn open(
        &self,
        request: &Request,
        events: Sender<Event>,
    ) -> Result<Box<dyn DialogWindow>, String> {
        use tauri::Manager;

        let window = self.app.get_window("main").ok_or("the main window is gone")?;
        platform::open(&self.app, window, request.clone(), events)
    }
}

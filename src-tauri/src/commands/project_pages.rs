//! `commands::project_pages`'s Tauri commands. The logic is
//! `hoplodex_core::commands::project_pages`, re-exported here.

use crate::commands::documents::Opener;
use crate::commands::error::CommandError;
use std::sync::Arc;
use tauri::{AppHandle, Manager};

pub use hoplodex_core::commands::project_pages::*;

/// The launcher may take a moment, so not on an async thread.
#[tauri::command]
pub async fn open_project_page(app: AppHandle, page: ProjectPage) -> Result<(), CommandError> {
    tauri::async_runtime::spawn_blocking(move || {
        let opener = app.state::<Arc<dyn Opener>>();
        open(&**opener, page)
    })
    .await
    .map_err(|_| {
        CommandError::new("INTERNAL_ERROR", "The page couldn't be opened in your web browser.")
    })?
}

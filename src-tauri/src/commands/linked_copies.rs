//! `commands::linked_copies`' Tauri commands. The logic is
//! `hoplodex_core::commands::linked_copies`, re-exported here (042
//! contracts/tauri-commands.md). A command that waits for the OS, a native
//! passphrase dialog or the disk runs on a blocking thread.

use std::collections::BTreeMap;
use std::sync::Arc;

use tauri::{AppHandle, Manager, State};

use crate::commands::CommandError;
use crate::ipc::ScopedSession;
use crate::services::chooser::{Chooser, ChosenPath, Pick, choose};
use crate::services::link::{Answer, Choice};
use crate::services::machine_settings::MachineSettings;
use crate::services::passphrase_dialog::PassphraseDialog;
use crate::services::sandbox::Reach;
use crate::session::Session;
use crate::session::grants::PickKind;

pub use hoplodex_core::commands::linked_copies::*;

fn failed(what: &str) -> CommandError {
    // Not the error's text: it can carry a panic's message.
    log::error!("a linked-copies thread failed: {what}");
    CommandError::new("INTERNAL_ERROR", "Something went wrong. Please try again.")
}

#[tauri::command]
pub async fn get_link_state(session: ScopedSession) -> Result<LinkState, CommandError> {
    ops::get_link_state(&session.session, session.id)
}

async fn pick_folder_or_file(
    session: ScopedSession,
    chooser: State<'_, Arc<dyn Chooser>>,
    pick: Pick,
    kind: PickKind,
) -> Result<Option<ChosenPath>, CommandError> {
    let chosen = choose(
        &session.session,
        session.id,
        || session.is_current(),
        chooser.inner().clone(),
        pick,
        kind,
    )
    .await?;
    Ok(chosen.into_iter().next())
}

/// Asks the user, in the OS's chooser Rust opens, for the exchange folder, and
/// holds it for `set_exchange_folder`. `None` when the user cancels.
#[tauri::command]
pub async fn choose_exchange_folder(
    session: ScopedSession,
    chooser: State<'_, Arc<dyn Chooser>>,
) -> Result<Option<ChosenPath>, CommandError> {
    pick_folder_or_file(session, chooser, Pick::ExchangeFolder, PickKind::ExchangeFolder).await
}

/// Asks for the folder a new linked copy goes in, and holds it for
/// `make_linked_copy`.
#[tauri::command]
pub async fn choose_link_destination_folder(
    session: ScopedSession,
    chooser: State<'_, Arc<dyn Chooser>>,
) -> Result<Option<ChosenPath>, CommandError> {
    pick_folder_or_file(session, chooser, Pick::CopyFolder, PickKind::CopyFolder).await
}

/// Asks for another copy's file to compare with, and holds it for
/// `compare_other_copy`.
#[tauri::command]
pub async fn choose_other_copy_file(
    session: ScopedSession,
    chooser: State<'_, Arc<dyn Chooser>>,
) -> Result<Option<ChosenPath>, CommandError> {
    pick_folder_or_file(session, chooser, Pick::OtherCopyFile, PickKind::OtherCopy).await
}

#[tauri::command]
pub async fn set_exchange_folder(
    token: String,
    app: AppHandle,
    session: ScopedSession,
) -> Result<Outcome, CommandError> {
    let id = session.id;
    tauri::async_runtime::spawn_blocking(move || {
        let session = app.state::<Session>();
        let machine = app.state::<MachineSettings>();
        let reach = app.state::<Arc<Reach>>();
        ops::set_exchange_folder_chosen(&session, &machine, &reach, id, &token)
    })
    .await
    .map_err(|_| failed("set_exchange_folder"))?
}

#[tauri::command]
pub async fn make_linked_copy(
    this_name: Option<String>,
    new_name: String,
    destination_token: String,
    app: AppHandle,
    session: ScopedSession,
) -> Result<MadeCopy, CommandError> {
    let id = session.id;
    tauri::async_runtime::spawn_blocking(move || {
        let session = app.state::<Session>();
        let machine = app.state::<MachineSettings>();
        let dialog = app.state::<Arc<dyn PassphraseDialog>>();
        let reach = app.state::<Arc<Reach>>();
        ops::make_linked_copy_asked(
            &session,
            &machine,
            &**dialog,
            &reach,
            id,
            MakeLinkedCopyAsked { this_name, new_name, destination_token },
        )
    })
    .await
    .map_err(|_| failed("make_linked_copy"))?
}

/// One whole cycle, now (042 FR-001).
#[tauri::command]
pub async fn exchange_now(app: AppHandle, session: ScopedSession) -> Result<Outcome, CommandError> {
    let id = session.id;
    tauri::async_runtime::spawn_blocking(move || ops::run(&app.state::<Session>(), id, Why::Now))
        .await
        .map_err(|_| failed("exchange_now"))?
}

#[tauri::command]
pub async fn list_conflicts(session: ScopedSession) -> Result<Vec<Conflict>, CommandError> {
    ops::list_conflicts(&session.session, session.id)
}

#[tauri::command]
pub async fn settle_conflicts(
    choices: BTreeMap<String, Choice>,
    app: AppHandle,
    session: ScopedSession,
) -> Result<Outcome, CommandError> {
    let id = session.id;
    tauri::async_runtime::spawn_blocking(move || {
        ops::settle_conflicts(&app.state::<Session>(), &app.state::<MachineSettings>(), id, choices)
    })
    .await
    .map_err(|_| failed("settle_conflicts"))?
}

#[tauri::command]
pub async fn answer_link_notice(
    id: String,
    answer: Answer,
    app: AppHandle,
    session: ScopedSession,
) -> Result<Answered, CommandError> {
    let session_id = session.id;
    tauri::async_runtime::spawn_blocking(move || {
        let session = app.state::<Session>();
        let answered = ops::answer_link_notice(
            &session,
            &app.state::<MachineSettings>(),
            session_id,
            &id,
            answer,
        )?;
        // What follows needs no decision of the person's (042 FR-012).
        let _ = ops::run(&session, session_id, Why::Now);
        Ok(answered)
    })
    .await
    .map_err(|_| failed("answer_link_notice"))?
}

#[tauri::command]
pub async fn remove_linked_copy(
    copy_id: String,
    app: AppHandle,
    session: ScopedSession,
) -> Result<(), CommandError> {
    let id = session.id;
    tauri::async_runtime::spawn_blocking(move || {
        let session = app.state::<Session>();
        ops::remove_linked_copy(&session, &app.state::<MachineSettings>(), id, &copy_id)?;
        let _ = ops::run(&session, id, Why::Now);
        Ok(())
    })
    .await
    .map_err(|_| failed("remove_linked_copy"))?
}

#[tauri::command]
pub async fn give_up_file(
    copy_id: String,
    number: u64,
    app: AppHandle,
    session: ScopedSession,
) -> Result<(), CommandError> {
    let id = session.id;
    tauri::async_runtime::spawn_blocking(move || {
        let session = app.state::<Session>();
        ops::give_up_file(&session, id, &copy_id, number)?;
        let _ = ops::run(&session, id, Why::Now);
        Ok(())
    })
    .await
    .map_err(|_| failed("give_up_file"))?
}

#[tauri::command]
pub async fn unlink_collection(
    send_first: bool,
    app: AppHandle,
    session: ScopedSession,
) -> Result<(), CommandError> {
    let id = session.id;
    tauri::async_runtime::spawn_blocking(move || {
        ops::unlink_collection(
            &app.state::<Session>(),
            &app.state::<MachineSettings>(),
            id,
            send_first,
        )
    })
    .await
    .map_err(|_| failed("unlink_collection"))?
}

#[tauri::command]
pub async fn take_changes_summary(session: ScopedSession) -> Result<Option<Summary>, CommandError> {
    ops::take_changes_summary(&session.session, session.id)
}

#[tauri::command]
pub async fn dismiss_changes_summary(session: ScopedSession) -> Result<(), CommandError> {
    ops::dismiss_changes_summary(&session.session, session.id)
}

#[tauri::command]
pub async fn set_record_form_open(
    open: bool,
    app: AppHandle,
    session: ScopedSession,
) -> Result<Option<Outcome>, CommandError> {
    let id = session.id;
    tauri::async_runtime::spawn_blocking(move || {
        ops::set_record_form_open(
            &app.state::<Session>(),
            &app.state::<MachineSettings>(),
            id,
            open,
        )
    })
    .await
    .map_err(|_| failed("set_record_form_open"))?
}

/// Opens a linked copy of another computer here. Nothing is open, so no
/// session is named; the passphrase dialog blocks, so not on an async thread.
#[tauri::command]
pub async fn move_linked_copy_here(path: String, app: AppHandle) -> Result<(), CommandError> {
    tauri::async_runtime::spawn_blocking(move || {
        let session = app.state::<Session>();
        let machine = app.state::<MachineSettings>();
        let dialog = app.state::<Arc<dyn PassphraseDialog>>();
        ops::move_linked_copy_here_asked(&session, &machine, &**dialog, &path)
    })
    .await
    .map_err(|_| failed("move_linked_copy_here"))?
}

#[tauri::command]
pub async fn compare_other_copy(
    token: String,
    app: AppHandle,
    session: ScopedSession,
) -> Result<Vec<Conflict>, CommandError> {
    let id = session.id;
    tauri::async_runtime::spawn_blocking(move || {
        let session = app.state::<Session>();
        let dialog = app.state::<Arc<dyn PassphraseDialog>>();
        let reach = app.state::<Arc<Reach>>();
        ops::compare_other_copy_asked(&session, &**dialog, &reach, id, &token)
    })
    .await
    .map_err(|_| failed("compare_other_copy"))?
}

#[tauri::command]
pub async fn apply_other_copy(
    choices: BTreeMap<String, Choice>,
    app: AppHandle,
    session: ScopedSession,
) -> Result<OtherApplied, CommandError> {
    let id = session.id;
    tauri::async_runtime::spawn_blocking(move || {
        ops::apply_other_copy(&app.state::<Session>(), &app.state::<MachineSettings>(), id, choices)
    })
    .await
    .map_err(|_| failed("apply_other_copy"))?
}

#[tauri::command]
pub async fn discard_other_copy(session: ScopedSession) -> Result<(), CommandError> {
    let id = session.id;
    let session = session.session.clone();
    tauri::async_runtime::spawn_blocking(move || ops::discard_other_copy(&session, id))
        .await
        .map_err(|_| failed("discard_other_copy"))?
}

//! What Tauri needs of the backend's types: a command's session taken from the
//! request, and the session's events sent to the page. The types are the
//! core's, so the traits are implemented on wrappers here.

use std::ops::Deref;

use tauri::ipc::{CommandArg, CommandItem, InvokeError};
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::commands::CommandError;
use crate::models::database::ChooserNotice;
use crate::services::machine_settings::MachineSettings;
use crate::session::{CHOOSER_NOTICES, Session, SessionEvents, scoped};

/// The core's [`ScopedSession`](scoped::ScopedSession) as a command parameter.
///
/// A command that reaches the open database takes `session: ScopedSession`
/// where it took `State<'_, Session>`. A request that names no session, or a
/// malformed one, is refused with `DATABASE_CLOSED` before the command runs:
/// it can't be served in any session.
pub struct ScopedSession(pub scoped::ScopedSession);

impl Deref for ScopedSession {
    type Target = scoped::ScopedSession;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<'de, R: Runtime> CommandArg<'de, R> for ScopedSession {
    /// Takes the `Session` state, as `State<Session>` does, and the request's
    /// header. A refusal is the command's error, a `CommandError` the
    /// frontend already handles.
    fn from_command(command: CommandItem<'de, R>) -> Result<Self, InvokeError> {
        let Some(session) = command.message.webview_ref().try_state::<Session>() else {
            log::error!("no Session managed for `{}` on command `{}`", command.key, command.name);
            return Err(InvokeError::from(CommandError::new(
                "INTERNAL_ERROR",
                "Something went wrong. Please try again.",
            )));
        };
        scoped::ScopedSession::from_headers(&session, command.message.headers())
            .map(Self)
            .map_err(InvokeError::from)
    }
}

/// Runs a blocking wait without keeping one of the backend's worker threads.
/// Commands are async tasks, one worker per processor thread, and enough of
/// them waiting for the open database would leave none to run *Lock now*
/// (003 FR-035).
pub fn wait_off_the_workers(wait: &mut dyn FnMut()) {
    tokio::task::block_in_place(wait)
}

/// The session's events in the app: sent to the frontend, and notices kept in
/// `machine.json`.
pub struct AppEvents<R: Runtime>(pub AppHandle<R>);

impl<R: Runtime> SessionEvents for AppEvents<R> {
    fn emit(&self, event: &str, payload: serde_json::Value) {
        if let Err(err) = self.0.emit(event, payload) {
            log::warn!("could not emit {event}: {err}");
        }
    }

    fn emit_to_main(&self, event: &str, payload: serde_json::Value) {
        if let Err(err) = self.0.emit_to("main", event, payload) {
            log::warn!("could not emit {event}: {err}");
        }
    }

    fn notice(&self, notice: ChooserNotice) {
        match self.0.try_state::<MachineSettings>() {
            Some(machine) => machine.push_notice(notice),
            None => return log::warn!("no machine settings to keep a notice in"),
        }
        // A chooser already showing picks up a notice that came after it,
        // such as the operation a sleep stopped (003 FR-037).
        SessionEvents::emit(self, CHOOSER_NOTICES, serde_json::json!({}));
    }

    fn waiting(&self, wait: &mut dyn FnMut()) {
        wait_off_the_workers(wait);
    }
}

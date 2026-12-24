//! 044 FR-008: a passphrase dialog gives the period as its reason only when the
//! period has run out. Run with `--features mock-keyring`.

#![cfg(feature = "mock-keyring")]

use std::sync::Arc;

use hoplodex_lib::commands::databases::ops;
use hoplodex_lib::models::database::CloseReason;
use hoplodex_lib::services::keyring::Keyring;
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::session::lifecycle;
use tempfile::TempDir;

use crate::passphrase_dialog_test::{Scripted, ScriptedDialog};
use crate::support::{self, passphrase};

/// 044 US1-2: the dialog also asks within the period (after Locate…, or a saved
/// passphrase that no longer works), and must not say the period ran out then.
#[test]
fn a_dialog_within_the_period_does_not_say_it_ran_out() {
    let config = TempDir::new().unwrap();
    let folder = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let machine = MachineSettings::load(config.path()).unwrap().with_keyring(Keyring::mock(None));
    let (session, _) = support::test_session(&config.path().join("opened-documents"));
    let path = folder.path().join("Main.hoplodex");

    machine.set_passphrase_period(Some(7));
    lifecycle::create(&session, &machine, &path, &passphrase()).unwrap();
    ops::save_passphrase(&session, session.current_id(), &machine, scratch.path(), &passphrase())
        .unwrap();
    lifecycle::close_normal(&session, session.current_id(), &machine, CloseReason::Closed).unwrap();

    let script = Scripted::answering([None]);
    let opened = ops::open_database_requested(
        &session,
        &machine,
        &ScriptedDialog(Arc::clone(&script)),
        path.to_str().unwrap(),
        false,
        false,
        false,
    );

    assert!(opened.is_err());
    let message = script.asked()[0].message.clone();
    assert!(!message.contains("asks for a saved passphrase again"), "{message}");
}

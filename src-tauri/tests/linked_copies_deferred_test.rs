//! An unsettled conflict stays listed while a cycle is deferred by an open
//! record form (042 FR-005, FR-007, decision 4a). Real encrypted databases and
//! a real exchange folder; each "installation" has its own session and config.

use crate::linked_copies_support::Folder;
use crate::support::{self, ManualClock, passphrase, test_session_at};

use std::path::PathBuf;
use std::sync::Arc;

use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::commands::linked_copies::ops as linked;
use hoplodex_lib::commands::linked_copies::{Cycle, MakeLinkedCopy, Why};
use hoplodex_lib::models::firearm::FirearmInput;
use hoplodex_lib::services::link::Answer;
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::session::{Session, lifecycle};
use tempfile::TempDir;

struct Desk {
    _dir: TempDir,
    _config: TempDir,
    machine: Arc<MachineSettings>,
    session: Arc<Session>,
    path: PathBuf,
}

impl Desk {
    fn empty() -> Self {
        let config = TempDir::new().unwrap();
        let clock = ManualClock::at("2026-12-17T09:00:00+00:00");
        let (session, _) = test_session_at(&config.path().join("opened-documents"), clock);
        let dir = TempDir::new().unwrap();
        Self {
            path: dir.path().join("Mine.hoplodex"),
            machine: Arc::new(MachineSettings::load(config.path()).unwrap()),
            session: Arc::new(session),
            _dir: dir,
            _config: config,
        }
    }

    fn id(&self) -> hoplodex_lib::session::SessionId {
        self.session.current_id()
    }

    fn add(&self, serial: &str) -> i64 {
        self.session
            .write(self.id(), |conn| {
                firearms::create_firearm(
                    conn,
                    &support::firearm("Marigold", "Anvil", serial),
                    false,
                    None,
                )
                .map(|created| created.id)
            })
            .unwrap()
    }

    fn id_of(&self, serial: &str) -> i64 {
        self.session
            .read(self.id(), |conn| {
                conn.query_row("SELECT id FROM firearms WHERE serial_number = ?1", [serial], |r| {
                    r.get(0)
                })
                .map_err(hoplodex_lib::commands::CommandError::from_db)
            })
            .unwrap()
    }

    fn set_notes(&self, id: i64, notes: &str) {
        self.session
            .write(self.id(), |conn| {
                let mut input = firearms::get_firearm(conn, id).map(|f| FirearmInput::from(&f))?;
                input.notes = Some(notes.into());
                firearms::update_firearm(conn, id, &input, false).map(|_| ())
            })
            .unwrap();
    }

    fn exchange(&self, why: Why) -> Cycle {
        linked::exchange(&self.session, &self.machine, why).unwrap().result
    }

    fn accept_all(&self) {
        let state = linked::get_link_state(&self.session, self.id()).unwrap();
        for notice in state.notices.into_iter().filter(|n| n.needs_answer) {
            linked::answer_link_notice(
                &self.session,
                &self.machine,
                self.id(),
                &notice.id,
                Answer::Accept,
            )
            .unwrap();
        }
    }

    fn conflict_count(&self) -> usize {
        linked::get_link_state(&self.session, self.id()).unwrap().conflict_count
    }

    fn listed(&self) -> usize {
        linked::list_conflicts(&self.session, self.id()).unwrap().len()
    }
}

#[test]
fn a_deferred_cycle_keeps_the_unsettled_conflicts() {
    let folder = Folder::new();
    let a = Desk::empty();
    lifecycle::create(&a.session, &a.machine, &a.path, &passphrase()).unwrap();
    a.session
        .write(a.id(), |conn| {
            support::answer_photo_storage(conn);
            Ok(())
        })
        .unwrap();
    linked::set_exchange_folder(&a.session, &a.machine, a.id(), folder.path()).unwrap();
    let b = Desk::empty();
    linked::make_linked_copy(
        &a.session,
        &a.machine,
        a.id(),
        &passphrase(),
        MakeLinkedCopy {
            this_name: Some("Desk A".into()),
            name: "Desk B".into(),
            destination: b.path.clone(),
        },
    )
    .unwrap();
    lifecycle::open(&b.session, &b.machine, &b.path, &passphrase(), false).unwrap();
    linked::set_exchange_folder(&b.session, &b.machine, b.id(), folder.path()).unwrap();
    for _ in 0..6 {
        for desk in [&a, &b] {
            desk.accept_all();
            desk.exchange(Why::Now);
        }
    }

    let shared = b.add("DF-1");
    for _ in 0..3 {
        for desk in [&a, &b] {
            desk.exchange(Why::Now);
        }
    }
    a.set_notes(a.id_of("DF-1"), "from A");
    b.set_notes(shared, "from B");
    b.exchange(Why::Now);
    assert_eq!(a.exchange(Why::Now), Cycle::Conflicts);
    assert_eq!((a.conflict_count(), a.listed()), (1, 1));

    linked::set_record_form_open(&a.session, &a.machine, a.id(), true).unwrap();
    assert_eq!(a.exchange(Why::NewFile), Cycle::Deferred);

    assert_eq!(a.conflict_count(), 1, "the banner stays while a form is open");
    assert_eq!(a.listed(), 1, "the conflict is still there to settle");
}

//! Viewing a rotated PNG and a lock, close or other photo work (issue #449).
//! These tests hold the process-wide decode lock that photo adds use, so they
//! have their own file. Real SQLCipher file in a temp directory; `view_photo`
//! is what the `get_photo_original` command calls.

use crate::support::{self, exif_orientation, letters_png, passphrase, sample_png_bytes};

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::commands::photos::ops::{self as photos, DECODING, ViewStep};
use hoplodex_lib::models::database::CloseReason;
use hoplodex_lib::models::record::RecordRef;
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::session::{Session, lifecycle};
use tempfile::TempDir;

/// How long anything that must happen is given before the test fails.
const DEADLINE: Duration = Duration::from_secs(30);

struct World {
    session: Session,
    machine: Arc<MachineSettings>,
    photo: i64,
    _dirs: (TempDir, TempDir),
}

/// An open database holding one photo, a 3 x 2 PNG tagged to be turned.
fn world() -> World {
    let config = TempDir::new().unwrap();
    let dir = TempDir::new().unwrap();
    let (session, _events) = support::test_session(&config.path().join("opened-documents"));
    let machine = Arc::new(MachineSettings::load(config.path()).unwrap());
    lifecycle::create(&session, &machine, &dir.path().join("view.hoplodex"), &passphrase())
        .unwrap();
    let photo = session
        .write(session.current_id(), |conn| {
            support::answer_photo_storage(conn);
            let firearm = firearms::create_firearm(
                conn,
                &support::firearm("Colt", "Python", "VIEW-1"),
                false,
                None,
            )?;
            let owner = RecordRef::Firearm(firearm.id);
            let photo = photos::add_photo(conn, owner, &sample_png_bytes(), "view.png")?;
            let tagged = letters_png(&["ABC", "DEF"], Some(&exif_orientation(6)));
            conn.execute("UPDATE photos SET original_bytes = ?1", [&tagged]).unwrap();
            Ok(photo.id)
        })
        .unwrap();
    World { session, machine, photo, _dirs: (config, dir) }
}

/// A view running on its own thread, which reports each step it reaches and
/// stays at `hold` until told to go on.
struct View {
    steps: Receiver<ViewStep>,
    go: Sender<()>,
    answer: JoinHandle<Result<Vec<u8>, CommandError>>,
}

fn view(world: &World, hold: Option<ViewStep>) -> View {
    let (reached, steps) = mpsc::channel();
    let (go, gate) = mpsc::channel::<()>();
    let (session, photo) = (world.session.clone(), world.photo);
    let id = session.current_id();
    let answer = thread::spawn(move || {
        // `Receiver` isn't `Sync`, and the step report may be called by `&dyn Fn`.
        let gate = std::sync::Mutex::new(gate);
        photos::view_photo(&session, id, photo, &|step| {
            let _ = reached.send(step);
            if hold == Some(step) {
                let _ = gate.lock().unwrap().recv_timeout(DEADLINE);
            }
        })
    });
    View { steps, go, answer }
}

impl View {
    fn wait_for(&self, wanted: ViewStep) {
        while self.steps.recv_timeout(DEADLINE).expect("the view reached the step") != wanted {}
    }

    fn finish(self) -> Result<Vec<u8>, CommandError> {
        let _ = self.go.send(());
        let (done, answered) = mpsc::channel();
        let answer = self.answer;
        thread::spawn(move || done.send(answer.join()));
        answered.recv_timeout(DEADLINE).expect("the view returned").expect("the view panicked")
    }
}

/// Runs `work` on another thread, failing if it waits for the held view.
fn without_waiting(what: &str, work: impl FnOnce() + Send + 'static) {
    let (done, finished) = mpsc::channel();
    thread::spawn(move || {
        work();
        let _ = done.send(());
    });
    finished.recv_timeout(DEADLINE).unwrap_or_else(|_| panic!("{what} waited for the view"));
}

#[test]
fn a_close_at_any_step_sends_nothing_and_never_waits_for_the_view() {
    for step in [ViewStep::Waiting, ViewStep::Turning, ViewStep::Turned] {
        let world = world();
        let view = view(&world, Some(step));
        view.wait_for(step);
        let (session, machine) = (world.session.clone(), world.machine.clone());
        let id = session.current_id();
        without_waiting("the close", move || {
            lifecycle::close_normal(&session, id, &machine, CloseReason::Quit).unwrap();
        });
        let Err(refused) = view.finish() else {
            panic!("bytes were sent after a close at {step:?}")
        };
        assert_eq!(refused.code, "DATABASE_CLOSED", "closed at {step:?}");
    }
}

#[test]
fn a_view_waits_for_the_decode_lock_before_turning() {
    let world = world();
    let decoding = DECODING.lock().unwrap_or_else(|e| e.into_inner());
    let view = view(&world, None);
    view.wait_for(ViewStep::Waiting);
    // Only the wrong order can show itself in this time: the right one turns
    // nothing while the lock is held, however slow the machine.
    assert!(
        view.steps.recv_timeout(Duration::from_secs(2)).is_err(),
        "the view turned while a photo add held the decode lock"
    );
    drop(decoding);
    view.wait_for(ViewStep::Turning);
    view.finish().unwrap();
}

#[test]
fn a_photo_deleted_while_its_view_waits_is_not_found() {
    let world = world();
    let view = view(&world, Some(ViewStep::Waiting));
    view.wait_for(ViewStep::Waiting);
    let (session, photo) = (world.session.clone(), world.photo);
    without_waiting("the delete", move || {
        session
            .write(session.current_id(), |conn| photos::delete_photo(conn, photo, true))
            .unwrap();
    });
    let Err(refused) = view.finish() else { panic!("the photo was read before the view waited") };
    assert_eq!(refused.code, "NOT_FOUND");
}

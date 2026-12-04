#![cfg(target_os = "linux")]
//! A GNOME log out reaches the app as a shutdown does (#354; 003 FR-039). It ends
//! the session's Xwayland, and GTK with it, with no signal and no logind notice,
//! so the app registers with GNOME's session manager and hears its `EndSession`
//! first. The log out waits for the client's `EndSessionResponse`, which must come
//! only once the close is done (the event's ack). The stand-in session manager
//! here is on a private `dbus-daemon` (never the developer's buses).

use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::support::private_bus::Bus;
use hoplodex_lib::platform::{SystemEvent, spawn_on};
use zbus::object_server::SignalEmitter;
use zbus::zvariant::OwnedObjectPath;

const SESSION_MANAGER: &str = "org.gnome.SessionManager";
const MANAGER_PATH: &str = "/org/gnome/SessionManager";
const CLIENT_PATH: &str = "/org/gnome/SessionManager/Client1";

/// What the app told the stand-in: the app ids it registered and its answers.
#[derive(Default)]
struct Calls {
    registered: Vec<String>,
    answers: Vec<bool>,
}

type Shared = Arc<Mutex<Calls>>;

struct Manager(Shared);

#[zbus::interface(name = "org.gnome.SessionManager")]
impl Manager {
    fn register_client(&self, app_id: String, _ignored: &str) -> OwnedObjectPath {
        self.0.lock().unwrap().registered.push(app_id);
        OwnedObjectPath::try_from(CLIENT_PATH).unwrap()
    }
}

struct Client(Shared);

#[zbus::interface(name = "org.gnome.SessionManager.ClientPrivate")]
impl Client {
    fn end_session_response(&self, is_ok: bool, _reason: &str) {
        self.0.lock().unwrap().answers.push(is_ok);
    }

    #[zbus(signal)]
    async fn query_end_session(emitter: &SignalEmitter<'_>, flags: u32) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn end_session(emitter: &SignalEmitter<'_>, flags: u32) -> zbus::Result<()>;
}

fn serve_session_manager(bus: &Bus, calls: &Shared) -> zbus::Connection {
    zbus::block_on(async {
        zbus::connection::Builder::address(bus.address())?
            .name(SESSION_MANAGER)?
            .serve_at(MANAGER_PATH, Manager(Arc::clone(calls)))?
            .serve_at(CLIENT_PATH, Client(Arc::clone(calls)))?
            .build()
            .await
    })
    .expect("serving the stand-in session manager")
}

fn emit(manager: &zbus::Connection, end: bool) {
    zbus::block_on(async {
        let client = manager.object_server().interface::<_, Client>(CLIENT_PATH).await.unwrap();
        let emitter = client.signal_emitter();
        if end {
            Client::end_session(emitter, 0).await
        } else {
            Client::query_end_session(emitter, 0).await
        }
    })
    .unwrap();
}

fn answers(calls: &Shared) -> Vec<bool> {
    calls.lock().unwrap().answers.clone()
}

/// Waits up to 10 s for `done`.
fn wait_for(what: &str, done: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < deadline, "{what} never happened");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn no_event(events: &Receiver<SystemEvent>) {
    match events.recv_timeout(Duration::from_millis(300)) {
        Err(RecvTimeoutError::Timeout) => {}
        other => panic!("expected no event, got {other:?}"),
    }
}

/// #354, 003 FR-039: the app registers with GNOME's session manager; its
/// `QueryEndSession` is let through at once with no event, and its `EndSession`
/// is a shutdown whose answer waits for the close.
#[test]
fn gnome_log_out_is_a_shutdown_answered_once_closed() {
    let bus = Bus::start();
    let calls = Shared::default();
    let manager = serve_session_manager(&bus, &calls);
    let (sender, events) = channel();
    let session = Ok(zbus::blocking::Connection::from(bus.connect()));
    spawn_on(Err(zbus::Error::Failure("no system bus here".into())), session, sender);

    wait_for("the registration", || !calls.lock().unwrap().registered.is_empty());
    assert_eq!(calls.lock().unwrap().registered, ["io.github.exodious.HoploDex"]);

    // The listener subscribes after registering, so the first may come before it
    // listens; a query is answered each time it is heard.
    wait_for("the answer to QueryEndSession", || {
        emit(&manager, false);
        std::thread::sleep(Duration::from_millis(200));
        !answers(&calls).is_empty()
    });
    assert!(answers(&calls).iter().all(|ok| *ok));
    no_event(&events);

    let before = answers(&calls).len();
    emit(&manager, true);
    let ack = match events.recv_timeout(Duration::from_secs(10)) {
        Ok(SystemEvent::WillShutDown { ack }) => ack,
        other => panic!("expected WillShutDown, got {other:?}"),
    };
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(answers(&calls).len(), before, "answered before the close was done");
    drop(ack);
    wait_for("the answer to EndSession", || answers(&calls).len() == before + 1);
    assert_eq!(answers(&calls).last(), Some(&true));
}

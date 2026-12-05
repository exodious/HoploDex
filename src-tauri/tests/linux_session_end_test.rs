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
    spawn_on(Err(zbus::Error::Failure("no system bus here".into())), session, false, sender);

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

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const MONITOR: &str = "/org/freedesktop/portal/desktop/session/1_1/hoplodex";

/// What the app asked of the stand-in Inhibit portal: the session token each
/// monitor was created with, and the session handles its `QueryEndResponse`s
/// named.
#[derive(Default)]
struct PortalCalls {
    session_tokens: Vec<Option<String>>,
    responses: Vec<String>,
}

type SharedPortal = Arc<Mutex<PortalCalls>>;

struct Inhibit(SharedPortal);

#[zbus::interface(name = "org.freedesktop.portal.Inhibit")]
impl Inhibit {
    fn create_monitor(
        &self,
        _window: &str,
        options: std::collections::HashMap<String, zbus::zvariant::OwnedValue>,
    ) -> OwnedObjectPath {
        let token =
            options.get("session_handle_token").and_then(|v| String::try_from(v.clone()).ok());
        self.0.lock().unwrap().session_tokens.push(token);
        OwnedObjectPath::try_from("/org/freedesktop/portal/desktop/request/1_1/t").unwrap()
    }

    fn query_end_response(&self, session_handle: zbus::zvariant::ObjectPath<'_>) {
        self.0.lock().unwrap().responses.push(session_handle.to_string());
    }

    #[zbus(signal)]
    async fn state_changed(
        emitter: &SignalEmitter<'_>,
        session_handle: zbus::zvariant::ObjectPath<'_>,
        state: std::collections::HashMap<&str, zbus::zvariant::Value<'_>>,
    ) -> zbus::Result<()>;
}

/// Starts the stand-in portal and the listeners, as inside the Flatpak or not.
fn start_portal(in_flatpak: bool) -> (Bus, zbus::Connection, SharedPortal, Receiver<SystemEvent>) {
    let bus = Bus::start();
    let calls = SharedPortal::default();
    let portal = zbus::block_on(async {
        zbus::connection::Builder::address(bus.address())?
            .name(PORTAL)?
            .serve_at(PORTAL_PATH, Inhibit(Arc::clone(&calls)))?
            .build()
            .await
    })
    .expect("serving the stand-in Inhibit portal");
    let (sender, events) = channel();
    let session = Ok(zbus::blocking::Connection::from(bus.connect()));
    spawn_on(Err(zbus::Error::Failure("no system bus here".into())), session, in_flatpak, sender);
    (bus, portal, calls, events)
}

/// Emits the monitor's `StateChanged` with `session-state` (1 running, 2 query
/// end, 3 ending).
fn emit_state(portal: &zbus::Connection, session_state: u32) {
    zbus::block_on(async {
        let inhibit = portal.object_server().interface::<_, Inhibit>(PORTAL_PATH).await.unwrap();
        let handle = zbus::zvariant::ObjectPath::try_from(MONITOR).unwrap();
        let state = std::collections::HashMap::from([
            ("screensaver-active", zbus::zvariant::Value::from(false)),
            ("session-state", zbus::zvariant::Value::from(session_state)),
        ]);
        Inhibit::state_changed(inhibit.signal_emitter(), handle, state).await
    })
    .unwrap();
}

fn responses(calls: &SharedPortal) -> Vec<String> {
    calls.lock().unwrap().responses.clone()
}

/// #355, 003 FR-039: inside the Flatpak the app creates an Inhibit portal session
/// monitor; only its query-end state is a shutdown, answered with
/// `QueryEndResponse` for that session once the close is done, and only once.
#[test]
fn flatpak_log_out_closes_at_query_end_then_answers() {
    let (_bus, portal, calls, events) = start_portal(true);
    // The listener subscribes before it creates the monitor, so nothing after is missed.
    wait_for("the monitor", || calls.lock().unwrap().session_tokens.len() == 1);
    // xdg-desktop-portal aborts on a monitor without one (1.21's assertion in
    // `xdp_session_initable_init`), as the Linux test VM showed.
    let token = calls.lock().unwrap().session_tokens[0].clone();
    assert!(token.is_some_and(|token| !token.is_empty()), "no session_handle_token");

    emit_state(&portal, 1);
    no_event(&events);

    emit_state(&portal, 2);
    let ack = match events.recv_timeout(Duration::from_secs(10)) {
        Ok(SystemEvent::WillShutDown { ack }) => ack,
        other => panic!("expected WillShutDown, got {other:?}"),
    };
    no_event(&events);
    assert!(responses(&calls).is_empty(), "answered before the close was done");
    drop(ack);
    wait_for("the answer to query end", || !responses(&calls).is_empty());
    assert_eq!(responses(&calls), [MONITOR]);

    emit_state(&portal, 3);
    no_event(&events);
    assert_eq!(responses(&calls).len(), 1);
}

/// #355: outside the Flatpak nothing asks the portal for a monitor; GNOME's session
/// manager tells of a log out there (#354).
#[test]
fn no_portal_monitor_outside_the_flatpak() {
    let (_bus, _portal, calls, _events) = start_portal(false);
    std::thread::sleep(Duration::from_millis(500));
    assert!(calls.lock().unwrap().session_tokens.is_empty());
}

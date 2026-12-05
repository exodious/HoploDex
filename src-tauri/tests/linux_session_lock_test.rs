#![cfg(target_os = "linux")]
//! The Linux listener hears the logind session's lock where logind sends it
//! (003 FR-038; 011 research.md §6). logind resolves `session/auto` only for the
//! calls made to it; it sends the session's `Lock`, `Unlock` and the
//! `PropertiesChanged` for `LockedHint` from the session's own path
//! (`/org/freedesktop/login1/session/<id>`, systemd's `session_bus_path`), the path
//! `Manager.GetSession("auto")` answers. The stand-in logind here serves only that
//! path, on a private `dbus-daemon` (never the developer's buses).

use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use crate::support::private_bus::Bus;
use hoplodex_lib::platform::{SystemEvent, spawn_on};
use zbus::object_server::SignalEmitter;
use zbus::zvariant::OwnedObjectPath;

const LOGIND: &str = "org.freedesktop.login1";
const MANAGER_PATH: &str = "/org/freedesktop/login1";
/// A session id of `1`, escaped as logind escapes a leading digit.
const SESSION_PATH: &str = "/org/freedesktop/login1/session/_31";

struct Manager;

#[zbus::interface(name = "org.freedesktop.login1.Manager")]
impl Manager {
    fn get_session(&self, id: &str) -> zbus::fdo::Result<OwnedObjectPath> {
        if id == "auto" {
            Ok(OwnedObjectPath::try_from(SESSION_PATH).unwrap())
        } else {
            Err(zbus::fdo::Error::Failed(format!("no session {id}")))
        }
    }
}

struct Session {
    locked_hint: bool,
}

#[zbus::interface(name = "org.freedesktop.login1.Session")]
impl Session {
    #[zbus(property)]
    fn locked_hint(&self) -> bool {
        self.locked_hint
    }

    #[zbus(signal)]
    async fn lock(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn unlock(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

/// The stand-in logind, owning its name, with the manager and the session.
fn serve_logind(bus: &Bus) -> zbus::Connection {
    zbus::block_on(async {
        zbus::connection::Builder::address(bus.address())?
            .name(LOGIND)?
            .serve_at(MANAGER_PATH, Manager)?
            .serve_at(SESSION_PATH, Session { locked_hint: false })?
            .build()
            .await
    })
    .expect("serving the stand-in logind")
}

fn emit_lock(logind: &zbus::Connection, locked: bool) {
    zbus::block_on(async {
        let session = logind.object_server().interface::<_, Session>(SESSION_PATH).await.unwrap();
        let emitter = session.signal_emitter();
        if locked { Session::lock(emitter).await } else { Session::unlock(emitter).await }
    })
    .unwrap();
}

fn set_locked_hint(logind: &zbus::Connection, locked: bool) {
    zbus::block_on(async {
        let session = logind.object_server().interface::<_, Session>(SESSION_PATH).await.unwrap();
        session.get_mut().await.locked_hint = locked;
        session.get().await.locked_hint_changed(session.signal_emitter()).await
    })
    .unwrap();
}

fn is_locked(event: &SystemEvent) -> Option<bool> {
    match event {
        SystemEvent::ScreenLocked => Some(true),
        SystemEvent::ScreenUnlocked => Some(false),
        _ => None,
    }
}

/// Repeats `stimulus` until the listener reports `locked`: its threads subscribe
/// after `spawn_on` returns, so the first may come before they listen. A repeat
/// of a lock already reported sends nothing.
fn until_reported(events: &Receiver<SystemEvent>, locked: bool, stimulus: impl Fn()) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        stimulus();
        match events.recv_timeout(Duration::from_millis(500)) {
            Ok(event) => {
                assert_eq!(is_locked(&event), Some(locked), "unexpected {event:?}");
                return;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => panic!("the listener stopped"),
        }
    }
    panic!("the listener never reported locked = {locked}");
}

/// 003 FR-038: with a logind session and no screen saver, the screen lock is
/// supported, and the session's `Lock` and `Unlock` signals and its `LockedHint`
/// changes, sent from the session's own path, reach the app.
#[test]
fn session_lock_from_its_own_path_is_reported() {
    let bus = Bus::start();
    let logind = serve_logind(&bus);
    let (sender, events) = channel();
    let connect = || Ok(zbus::blocking::Connection::from(bus.connect()));

    assert!(spawn_on(connect(), connect(), false, sender), "the session's lock is supported");

    until_reported(&events, true, || emit_lock(&logind, true));
    until_reported(&events, false, || emit_lock(&logind, false));
    until_reported(&events, true, || set_locked_hint(&logind, true));
    until_reported(&events, false, || {
        set_locked_hint(&logind, true);
        set_locked_hint(&logind, false);
    });
}

/// 003 FR-038: when logind has no session for the app and no screen saver
/// answers, the screen lock is reported unsupported.
#[test]
fn no_session_and_no_screen_saver_is_unsupported() {
    let bus = Bus::start();
    let _logind = zbus::block_on(async {
        zbus::connection::Builder::address(bus.address())?
            .name(LOGIND)?
            .serve_at(MANAGER_PATH, Manager)?
            .build()
            .await
    })
    .unwrap();
    let (sender, _events) = channel();
    let connect = || Ok(zbus::blocking::Connection::from(bus.connect()));
    assert!(!spawn_on(connect(), connect(), false, sender));
}

//! Linux: logind on the system bus for sleep, shutdown and the session's
//! lock, and on the session bus the ScreenSaver interfaces and GNOME's
//! session manager, which tells its clients of a log out (003 research.md
//! §14, #354), or inside the Flatpak the Inhibit portal's session monitor
//! (#355). Each signal stream is read on its own thread.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::thread;

use zbus::blocking::fdo::DBusProxy;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedFd, OwnedObjectPath, OwnedValue, Value};

use super::{Ack, SystemEvent};

const LOGIND: &str = "org.freedesktop.login1";
const LOGIND_PATH: &str = "/org/freedesktop/login1";
const LOGIND_MANAGER: &str = "org.freedesktop.login1.Manager";
const LOGIND_SESSION: &str = "org.freedesktop.login1.Session";

/// The ScreenSaver interfaces that report `ActiveChanged`, with their
/// object paths.
const SCREENSAVERS: [(&str, &str); 2] = [
    ("org.freedesktop.ScreenSaver", "/org/freedesktop/ScreenSaver"),
    ("org.gnome.ScreenSaver", "/org/gnome/ScreenSaver"),
];

/// GNOME's session manager, which the app registers with as a client to hear
/// of a log out before the session's display goes (#354).
const SESSION_MANAGER: &str = "org.gnome.SessionManager";
const SESSION_MANAGER_PATH: &str = "/org/gnome/SessionManager";
const SESSION_CLIENT: &str = "org.gnome.SessionManager.ClientPrivate";
const APP_ID: &str = "io.github.exodious.HoploDex";

/// The Inhibit portal, whose session monitor reaches the Flatpak (#355).
const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const PORTAL_INHIBIT: &str = "org.freedesktop.portal.Inhibit";
/// The monitor's `session-state` when the session is about to end.
const QUERY_END: u32 = 2;
/// The monitor's request and session tokens.
const MONITOR_TOKEN: &str = "hoplodex_session_monitor";

/// Starts the listeners. Returns whether a screen lock can be reported: the
/// logind session object or a ScreenSaver interface is reachable now.
pub fn spawn(sender: Sender<SystemEvent>) -> bool {
    let in_flatpak = std::path::Path::new(crate::services::sandbox::FLATPAK_INFO).exists();
    spawn_on(Connection::system(), Connection::session(), in_flatpak, sender)
}

/// [`spawn`] on the given system and session buses, as inside the Flatpak or
/// not.
pub fn spawn_on(
    system: zbus::Result<Connection>,
    session: zbus::Result<Connection>,
    in_flatpak: bool,
    sender: Sender<SystemEvent>,
) -> bool {
    // Several sources report the same lock; only a change is sent on.
    let locked = Arc::new(AtomicBool::new(false));
    let mut supported = false;
    match system {
        Ok(system) => {
            listen_for_power(&system, "sleep", "PrepareForSleep", sender.clone());
            listen_for_power(&system, "shutdown", "PrepareForShutdown", sender.clone());
            supported |= listen_to_session(&system, &sender, &locked);
        }
        Err(err) => log::warn!("no system bus, so no sleep or shutdown notices: {err}"),
    }
    match session {
        Ok(session) => {
            for (name, path) in SCREENSAVERS {
                supported |= listen_to_screensaver(&session, name, path, &sender, &locked);
            }
            if in_flatpak {
                listen_to_session_monitor(&session, sender.clone());
            } else {
                listen_to_session_manager(&session, sender.clone());
            }
        }
        Err(err) => log::warn!("no session bus, so no screensaver notices: {err}"),
    }
    supported
}

/// A logind delay inhibitor for `what`: the OS waits, up to its limit, for
/// it to be released before going ahead (003 research.md §14).
fn inhibit(manager: &Proxy<'_>, what: &str) -> Option<OwnedFd> {
    manager
        .call("Inhibit", &(what, "HoploDex", "Locking the open database", "delay"))
        .map_err(|err| log::warn!("could not delay {what}: {err}"))
        .ok()
}

/// Reads logind's `PrepareForSleep` or `PrepareForShutdown`, holding a
/// delay inhibitor for `what` that is released once the lock has finished
/// (the event's ack) and taken again on waking.
fn listen_for_power(
    system: &Connection,
    what: &'static str,
    signal: &'static str,
    sender: Sender<SystemEvent>,
) {
    let system = system.clone();
    let spawned = thread::Builder::new().name(format!("logind-{what}")).spawn(move || {
        let manager = match Proxy::new(&system, LOGIND, LOGIND_PATH, LOGIND_MANAGER) {
            Ok(manager) => manager,
            Err(err) => return log::warn!("no logind, so no {what} notices: {err}"),
        };
        let signals = match manager.receive_signal(signal) {
            Ok(signals) => signals,
            Err(err) => return log::warn!("could not listen for {signal}: {err}"),
        };
        let mut inhibitor = inhibit(&manager, what);
        for message in signals {
            let Ok(starting) = message.body().deserialize::<bool>() else { continue };
            let event = if starting {
                let held = inhibitor.take();
                let ack = Ack::new(move || drop(held));
                if what == "sleep" {
                    SystemEvent::WillSleep { ack }
                } else {
                    SystemEvent::WillShutDown { ack }
                }
            } else {
                // Awake again (a shutdown that was canceled, for the other).
                inhibitor = inhibitor.or_else(|| inhibit(&manager, what));
                if what == "sleep" {
                    SystemEvent::Woke
                } else {
                    continue;
                }
            };
            if sender.send(event).is_err() {
                return;
            }
        }
    });
    if let Err(err) = spawned {
        log::error!("could not start the {what} listener: {err}");
    }
}

/// Sends a lock or unlock when `now_locked` changes what is known.
fn send_lock(sender: &Sender<SystemEvent>, locked: &AtomicBool, now_locked: bool) -> bool {
    if locked.swap(now_locked, Ordering::SeqCst) == now_locked {
        return true;
    }
    let event = if now_locked { SystemEvent::ScreenLocked } else { SystemEvent::ScreenUnlocked };
    sender.send(event).is_ok()
}

/// The object path of the app's own logind session. logind resolves `auto`
/// from the caller's own credentials on the bus, so it is right inside a
/// Flatpak, where the app's PID is its namespace's and a `GetSessionByPID`
/// lookup would name another process (011 research.md §6). The path is the
/// session's own (`session/<id>`), since logind sends the session's `Lock`,
/// `Unlock` and `LockedHint` changes from there, never from `session/auto`.
fn session_path(system: &Connection) -> Option<String> {
    Proxy::new(system, LOGIND, LOGIND_PATH, LOGIND_MANAGER)
        .and_then(|manager| manager.call::<_, _, OwnedObjectPath>("GetSession", &("auto",)))
        .map(|path| path.as_str().to_owned())
        .ok()
}

/// The app's logind session ([`session_path`]): its `Lock` and `Unlock`
/// signals and its `LockedHint` property (003 FR-038). Returns whether the
/// session object is reachable.
fn listen_to_session(
    system: &Connection,
    sender: &Sender<SystemEvent>,
    locked: &Arc<AtomicBool>,
) -> bool {
    let Some(path) = session_path(system) else { return false };
    let reachable = Proxy::new(system, LOGIND, path.as_str(), LOGIND_SESSION)
        .and_then(|session| session.get_property::<bool>("LockedHint"))
        .is_ok();
    if !reachable {
        return false;
    }
    for (signal, now_locked) in [("Lock", true), ("Unlock", false)] {
        let (system, path, sender, locked) =
            (system.clone(), path.clone(), sender.clone(), Arc::clone(locked));
        let spawned = thread::Builder::new().name(format!("logind-{signal}")).spawn(move || {
            let Ok(session) = Proxy::new(&system, LOGIND, path.as_str(), LOGIND_SESSION) else {
                return;
            };
            let Ok(signals) = session.receive_signal(signal) else { return };
            for _ in signals {
                if !send_lock(&sender, &locked, now_locked) {
                    return;
                }
            }
        });
        if let Err(err) = spawned {
            log::error!("could not start the session {signal} listener: {err}");
        }
    }
    let (system, sender, locked) = (system.clone(), sender.clone(), Arc::clone(locked));
    let spawned = thread::Builder::new().name("logind-locked-hint".into()).spawn(move || {
        let Ok(session) = Proxy::new(&system, LOGIND, path.as_str(), LOGIND_SESSION) else {
            return;
        };
        for changed in session.receive_property_changed::<bool>("LockedHint") {
            let Ok(now_locked) = changed.get() else { continue };
            if !send_lock(&sender, &locked, now_locked) {
                return;
            }
        }
    });
    if let Err(err) = spawned {
        log::error!("could not start the LockedHint listener: {err}");
    }
    true
}

/// A ScreenSaver interface's `ActiveChanged`. Returns whether a service
/// owns its name now.
fn listen_to_screensaver(
    session: &Connection,
    name: &'static str,
    path: &'static str,
    sender: &Sender<SystemEvent>,
    locked: &Arc<AtomicBool>,
) -> bool {
    let owned = DBusProxy::new(session)
        .and_then(|bus| Ok(bus.name_has_owner(name.try_into()?)?))
        .unwrap_or(false);
    if !owned {
        return false;
    }
    let (session, sender, locked) = (session.clone(), sender.clone(), Arc::clone(locked));
    let spawned = thread::Builder::new().name(format!("{name}-listener")).spawn(move || {
        let Ok(screensaver) = Proxy::new(&session, name, path, name) else { return };
        let Ok(signals) = screensaver.receive_signal("ActiveChanged") else { return };
        for message in signals {
            let Ok(active) = message.body().deserialize::<bool>() else { continue };
            if !send_lock(&sender, &locked, active) {
                return;
            }
        }
    });
    if let Err(err) = spawned {
        log::error!("could not start the {name} listener: {err}");
    }
    true
}

/// GNOME's session manager, as one of its clients (#354). A log out ends the
/// session's Xwayland, and GTK with it, without a signal or a logind notice, so
/// only the session manager tells the app before. Its `EndSession` closes the
/// database as a shutdown does (003 FR-039), and the log out waits for the
/// answer, sent once the close is done (the event's ack). `QueryEndSession` is
/// let through at once: the log out can still be canceled then. Nothing
/// happens where no session manager owns the name (another desktop). Inside
/// the Flatpak, whose bus doesn't show it, the portal's session monitor is
/// used instead ([`listen_to_session_monitor`]).
fn listen_to_session_manager(session: &Connection, sender: Sender<SystemEvent>) {
    let owned = DBusProxy::new(session)
        .and_then(|bus| Ok(bus.name_has_owner(SESSION_MANAGER.try_into()?)?))
        .unwrap_or(false);
    if !owned {
        return;
    }
    let session = session.clone();
    let spawned = thread::Builder::new().name("session-manager".into()).spawn(move || {
        let client = Proxy::new(&session, SESSION_MANAGER, SESSION_MANAGER_PATH, SESSION_MANAGER)
            .and_then(|manager| {
                manager.call::<_, _, OwnedObjectPath>("RegisterClient", &(APP_ID, ""))
            })
            .and_then(|path| {
                Proxy::new_owned(session.clone(), SESSION_MANAGER, path, SESSION_CLIENT)
            });
        let client = match client {
            Ok(client) => client,
            Err(err) => return log::warn!("could not register with the session manager: {err}"),
        };
        let signals = match client.receive_all_signals() {
            Ok(signals) => signals,
            Err(err) => return log::warn!("could not listen to the session manager: {err}"),
        };
        for message in signals {
            let event = match message.header().member().map(|member| member.as_str()) {
                Some("QueryEndSession") => {
                    respond_to_end_session(&client);
                    continue;
                }
                Some("EndSession") => {
                    let client = client.clone();
                    SystemEvent::WillShutDown {
                        ack: Ack::new(move || respond_to_end_session(&client)),
                    }
                }
                // The session ends now, with no answer awaited.
                Some("Stop") => SystemEvent::WillShutDown { ack: Ack::none() },
                _ => continue,
            };
            if sender.send(event).is_err() {
                return;
            }
        }
    });
    if let Err(err) = spawned {
        log::error!("could not start the session manager listener: {err}");
    }
}

/// Tells the session manager the app is ready for the session to end.
fn respond_to_end_session(client: &Proxy<'_>) {
    if let Err(err) = client.call_method("EndSessionResponse", &(true, "")) {
        log::warn!("could not answer the session manager: {err}");
    }
}

/// The Inhibit portal's session monitor, inside the Flatpak, whose bus doesn't
/// show GNOME's session manager (#355). Its `StateChanged` with the session
/// about to end closes the database as a shutdown does (003 FR-039), then
/// answers `QueryEndResponse` (the event's ack). The portal's backend doesn't
/// wait for that answer, so this is the last notice before the session's
/// display goes; a log out another app then cancels still leaves HoploDex
/// closed, its input kept for the next open.
fn listen_to_session_monitor(session: &Connection, sender: Sender<SystemEvent>) {
    let session = session.clone();
    let spawned = thread::Builder::new().name("session-monitor".into()).spawn(move || {
        let portal = match Proxy::new(&session, PORTAL, PORTAL_PATH, PORTAL_INHIBIT) {
            Ok(portal) => portal,
            Err(err) => return log::warn!("no Inhibit portal, so no log out notice: {err}"),
        };
        // Subscribed first, so no state is missed once the monitor exists.
        let signals = match portal.receive_signal("StateChanged") {
            Ok(signals) => signals,
            Err(err) => return log::warn!("could not listen to the Inhibit portal: {err}"),
        };
        // xdg-desktop-portal aborts on a monitor with no session token (1.21:
        // `xdp_session_initable_init`'s assertion), taking every app's
        // portal requests with it. One monitor per process, so fixed tokens.
        let options: HashMap<&str, Value<'_>> = HashMap::from([
            ("handle_token", Value::from(MONITOR_TOKEN)),
            ("session_handle_token", Value::from(MONITOR_TOKEN)),
        ]);
        if let Err(err) = portal.call::<_, _, OwnedObjectPath>("CreateMonitor", &("", options)) {
            return log::warn!("could not monitor the session through the portal: {err}");
        }
        for message in signals {
            let Ok((handle, state)) =
                message.body().deserialize::<(OwnedObjectPath, HashMap<String, OwnedValue>)>()
            else {
                continue;
            };
            let query_end = state
                .get("session-state")
                .and_then(|value| u32::try_from(value).ok())
                .is_some_and(|state| state == QUERY_END);
            if !query_end {
                continue;
            }
            let portal = portal.clone();
            let ack = Ack::new(move || {
                if let Err(err) = portal.call_method("QueryEndResponse", &(handle,)) {
                    log::warn!("could not answer the Inhibit portal: {err}");
                }
            });
            if sender.send(SystemEvent::WillShutDown { ack }).is_err() {
                return;
            }
        }
    });
    if let Err(err) = spawned {
        log::error!("could not start the session monitor listener: {err}");
    }
}

#[cfg(test)]
mod tests {
    /// 011 research.md §6: no `GetSessionByPID` lookup remains in the
    /// listener (in code; the comments may name it).
    #[test]
    fn no_get_session_by_pid_call_remains() {
        let source = include_str!("linux.rs");
        let code: String = source
            .split("#[cfg(test)]")
            .next()
            .unwrap()
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect();
        assert!(!code.contains(concat!("GetSession", "ByPID")));
        assert!(!code.contains("std::process::id"));
    }
}

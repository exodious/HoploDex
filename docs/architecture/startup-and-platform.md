# Startup and the platform

_Part of the [architecture docs](../architecture.md)._

## `main.rs`

`main.rs` registers plugins and state, and lists every command in
`generate_handler!`.

A shipped build allows one running instance (#231): `tauri-plugin-single-instance`
is the first plugin registered, so a second start finds the first in the
plugin's setup and exits there, before `setup()` wipes the web views' data
folders, and the running instance asks for its main window to come to the
front (`show_main_window`); a Wayland compositor that blocks focus stealing
may show a notice instead, since the plugin doesn't pass on the launcher's
activation token.

A second start can hand off while the first is still starting: `hand_off`
holds it, and `setup()` brings the window forward once it can be (#410). On
Windows the main window is also built hidden and shown at the end of `setup()`,
which then gives its web view the keyboard focus: shown earlier, minimizing it
while WebView2 was being created in it failed that creation, and with it the
start. Linux and macOS show it as it is built.

On Linux it is the session bus name
`io.github.exodious.HoploDex.SingleInstance`, which the Flatpak may own as its
app id's own; on Windows a named mutex. macOS builds leave the plugin out and
have no single-instance channel: macOS reuses the running app when it is
opened again, and the app's `RunEvent::Reopen` calls `show_main_window`, which
restores the window if it was minimized. A second copy started with `open -n`
or by running the binary inside the `.app` is not guarded: it runs `setup()`
and wipes the running copy's web view data folders. E2E and
debug builds (`tauri dev`, human testing) leave it out, since each runs in a
sandbox of its own, beside the others or the user's own HoploDex. So only a
release build can test it: `scripts/single-instance-check.py`, which CI runs on
the Linux, Windows and Flatpak builds (#274,
[Release-only tests](../development/testing.md#release-only-tests)).

A new command must also go in `commands_list.rs`'s `COMMANDS` (which `build.rs`
turns into the app's ACL manifest) and `capabilities/default.json` as
`allow-<command>`, for the main web view only; `tests/acl_manifest_test.rs`
fails when the three differ. Of Tauri's own permissions the capability grants
only what the page uses, `core:event:allow-listen`, `core:event:allow-unlisten`,
`core:window:allow-set-title` and, for the slideshow's full screen (030),
`core:window:allow-set-fullscreen` and `core:window:allow-is-fullscreen`, and no
plugin's default set; the same test
fails when that list changes. An E2E build adds `core:event:allow-emit` at run
time (`e2e-emit` in `setup()`), since the specs send events from the page.

It installs `allocator.rs`'s `Wiping` around `System` as the global allocator of
every process the executable runs, the helpers' included: each freed block (and
a reallocated block's old one) is zeroed first, through a memset the optimizer
can't drop, so no Rust buffer that held the passphrase or a record's text stays
in freed memory (WebKit's, GLib's and WebView2's own allocations are beyond it),
and on Windows a failed allocation ends the process with `TerminateProcess`,
since abort's fail-fast reaches Windows Error Reporting; a fallible allocation
that fails ends it too instead of returning an error (the import helper's
up-front reserve, `std::fs::read`'s `try_reserve_exact`, `read_to_end`'s
`try_reserve`), since a global allocator can't tell the two apart;
`tests/performance_test.rs` installs it too, so the budgets are timed with it.

On Linux it first makes a fatal signal (SIGSEGV, SIGBUS, SIGILL, SIGFPE,
SIGABRT, SIGTRAP) end the process at once with exit status 128 plus the signal
and no core (`platform/core_dumps.rs`), so the helpers and the probe are covered
too: apport, the kernel's core handler on Ubuntu 24.04 and 26.04
(`apport-core-dump-handler`, which their desktop images install rather than
systemd-coredump), reads a crashed process's core whatever its core limit
(#166).

In a release build it first makes a panic print only its location, never its
message (013 FR-027). It handles `--render-helper`, `--import-helper` and
`--webkit-sandbox-probe` before anything else, then starts `logging.rs`'s logger (the `log` macros to
standard error: our crates at `info`, the others at `warn`; nothing installed
one before 011, so the helpers' and probe's lines the docs call "the log" went
nowhere; the helpers log nothing and open no file, the parent logs for them; and
to the troubleshooting log's file, for HoploDex's own lines only, once `setup` has
read `machine.json` and can name the folder, or first in `setup` when
`HOPLODEX_LOG` decides the run, with what came before held in memory until then,
and a failed `setup`'s reason logged before Tauri panics with it: 013 research.md
§1, §2), on Linux and macOS
sets the core limit to 0, soft and hard, which every process it starts inherits,
WebKit's included on Linux (macOS's WebKit processes are launchd's), since a
core holds decrypted records and the passphrase (#166); inside the Flatpak,
where the portal starts the web process and it doesn't inherit that, each page
load of either web view lowers the web process's limit with `prlimit`
(`Builder::on_page_load`); on Windows first turns off Windows Error Reporting's
error box, heap and snapshot and makes a panic end the process with
`TerminateProcess` rather than abort's fail-fast, which Windows Error Reporting
reports to Microsoft (`services/crash_reports.rs`, which the helpers use too;
#166; a failed allocation is `allocator.rs`'s, above), and builds the main
window in `setup()` (so it has its own web view data folder; on Windows with a
WebView2 environment HoploDex builds itself, as the PDF surface's is, with
custom crash reporting on, so WebView2 sends no crash report to Microsoft, wry
having no setting for it; the Crashpad minidumps WebView2 still writes into both
web views' data folders are securely deleted with the decrypted document copies,
at startup, at every close and at exit, #166) rather than from
`tauri.conf.json`. The main window is incognito and refuses every download, so
the page keeps nothing on disk; its data folder is securely deleted before it is
built, with whatever an earlier version kept there (on macOS, WebKit's
persistent store under `~/Library/WebKit/<identifier>` and its caches under
`~/Library/Caches/<identifier>/WebKit` too), and the page's
color mode, layout and slideshow options come from `machine.json` in an initialization script
(`window.__HOPLODEX_APPEARANCE__`) and go back through `set_appearance` (code
scanning alerts `plaintext-lifetime/cwe-922` and `webview-config/cwe-1188`).
The main web view can send nothing over WebRTC, which the CSP and the
navigation allowlist don't govern (001 FR-021): WebKitGTK has it off already;
on macOS the window is built from `main_navigation::web_view_configuration`,
with WebKit's peer-connection switch off (and the non-persistent data store,
which wry takes from the configuration, not from `incognito`; a WebKit
without the switch only logs a warning and the window still opens); WebView2 can't
remove it, so there the browser arguments (`crash_reports::main_browser_args`)
give the window a proxy that answers nothing, a resolver that resolves no
name and no UDP around the proxy. The proxy is a port the app holds for the run
(`crash_reports::main_proxy`, a second `preview::tripwire::Tripwire`, which logs
nothing), so no other program can listen there; if none can be bound, and in an
`e2e` build, it is `127.0.0.1:9`.
Nor can it make a connection with a `<link rel="preconnect">`, which WebKit acts on
despite the CSP: on macOS the same configuration turns WebKit's `LinkPreconnect`
feature off (`webkit_switches::link_preconnect_off`); on Linux
`main_navigation::link_preconnect_off` does it through WebKitGTK's feature list,
by identifier, right after the window is built, with the functions (2.42 and later)
looked up by name so an older WebKitGTK only logs a warning. WebView2 ignores
preconnect. `browser-controls.e2e.ts` listens on loopback and expects no connection.
The main web view's zoom (033), `machine.json`'s `zoom`, is set on it with
`Webview::set_zoom` as soon as it is built; the `zoom` command steps it
(`commands/appearance.rs`). Tauri's own zoom hotkeys stay off. A trackpad
pinch (033 FR-011) is set up by `pinch::install` after the zoom, where the
zoom's reset can return it to 1×: on Linux it is kept where WebKitGTK has
`webkit_web_view_set_magnification` (2.54 and later) and turned off otherwise;
on macOS it is turned on (`allowsMagnification`, which wry leaves off); on
Windows it is turned back on (`IsPinchZoomEnabled`, which wry ties to its
zoom hotkeys). The zoom's reset calls `pinch::reset`, which returns it to 1×:
WebKitGTK's `set_magnification`, WKWebView's `setMagnification`, and on
Windows the DevTools protocol's `Emulation.setPageScaleFactor`, since
WebView2 has no call for it (an experimental method; the E2E suite checks
it). The page's keys and wheel (`zoomKeys.ts`) send only the `zoom` command.

No database is open at startup: it manages `Session` and `MachineSettings` (with
the system keyring), sweeps unfinished backups and, on Windows, the AppContainer
profiles of helpers that have gone (`helper::job::sweep_profiles`), and starts
the system-event listener and the idle clock's 1 s tick.

Closing the window or quitting emits `app:quit-requested` so the frontend can
ask about unsaved changes, except that `request_quit` exits at once while no
database is open and the page hasn't yet said it listens
(`quit_listener_ready`), since nothing would answer the event and the app would
never exit; an OS shutdown or SIGTERM/SIGHUP/SIGINT closes at once, keeping
unsaved input as pending changes.

It clears decrypted document copies on exit, on those signals and at startup
(001 FR-035).

On Linux its exit handler first ends each web view's web process
(`terminate_web_process`, a SIGKILL from WebKit), because a WebKitGTK web
process before 2.54.1 that runs its own exit handlers can corrupt its heap and
crash (#166, WebKit bug 305909); a SIGKILL of the app itself skips that, as in
E2E.

On macOS `setup()` sets `app_menu.rs`'s application menu (Tauri's default with
the predefined About item replaced by one of id `about`, and Zoom In, Zoom Out
and Actual Size, ids `zoom-in`, `zoom-out` and `zoom-reset`, at the top of its
View menu), and `on_menu_event` emits `app:about-requested` (no payload) for
About and steps the zoom in Rust for the zoom items; Linux and Windows set no
menu (010, 033).

## `app_dirs.rs`

`app_dirs.rs` is where the startup and every command get the app's config and
cache directories and the documents and home folders. Don't call `app.path()`
for them directly: an E2E build (and a `test-kdf` one) takes them from the
sandbox's `HOPLODEX_E2E_*` variables instead of the OS, and won't start without
them, because Windows' known folders ignore `APPDATA` and the like.

It also names the web views' data folders (the main window's and the PDF
surface's, under the cache directory), so `WEBVIEW2_USER_DATA_FOLDER` is never
set.

## `platform/`

`platform/` turns the OS's sleep, wake, screen-lock and shutdown notices into
`SystemEvent`s for `session::lifecycle`.

`core_dumps.rs` keeps a crash from writing the app's memory to disk (#166): the
core limit (Linux, macOS), the core dump filter of 0 that the app's children
inherit, the fatal-signal handler and the Flatpak web process's limit (Linux).

The `.deb` also lists `/usr/bin/hoplodex` in apport's ignore list
(`/etc/apport/blacklist.d/hoplodex`, from `src-tauri/packaging/apport-ignore`),
which apport 2.28 and 2.34 read before they take a core; WebKit's own processes
aren't listed, since every WebKitGTK app shares them, so apport still writes a
report of one, but the filter keeps its memory out.

Inside the Flatpak the portal, not the app, starts the sandboxed web process, so
it doesn't inherit the filter and has only the lowered core limit; since the
portal is a user service, that process runs in the user's `user.slice`, where
apport writes no report of it, finding no `/run/apport.socket` in that sandbox
(apport 2.28 and 2.34).

`linux.rs` finds the app's logind session with `Manager.GetSession("auto")`,
which logind resolves from the caller's own credentials, so it is right inside
a Flatpak where a `GetSessionByPID` lookup would name another process (011
research.md §6). The lock listeners read `LockedHint` and listen for `Lock`,
`Unlock` and `LockedHint` changes on the session's own object path
(`session/<id>`) that call returns, since logind sends them from there and
never from `session/auto` (003 FR-038). When the call or the read fails, the
session doesn't count as a way to learn of a screen lock.

A GNOME log out ends the session's Xwayland, and GTK with it, with no signal
and no logind notice (#354), so `linux.rs` also registers the app as a client
of GNOME's session manager (`org.gnome.SessionManager.RegisterClient`) where
that name has an owner on the session bus. Its `EndSession` and `Stop` arrive
as `WillShutDown`, and `EndSessionResponse` answers `EndSession` once the close
is done (the event's ack), which the log out waits for; `QueryEndSession` is
answered at once. Inside the Flatpak the session bus doesn't show the name, so
`linux.rs` (where `/.flatpak-info` exists) creates the Inhibit portal's session
monitor instead (`org.freedesktop.portal.Inhibit.CreateMonitor`, #355), which
needs no permission beyond the portals every Flatpak app can call. Its
`StateChanged` with `session-state` 2 (query end) arrives as `WillShutDown`, and
`QueryEndResponse` answers it once the close is done; other states are ignored.
The portal's backend doesn't wait for that answer, so the app closes at the log
out's confirmation point: a log out another app then cancels still leaves
HoploDex closed, with the unsaved input kept as pending changes for the next
open.

## `window_controls/`

`window_controls/` (one file per OS) takes the browser out of the main window in
release and E2E builds only (`INSTALLED`; `tauri dev` keeps Inspect Element and
reload): a context-menu allowlist (WebKitGTK on Linux; WebView2's
`ContextMenuRequested` on Windows, which also turns off its browser accelerator
keys and swipe navigation; on macOS `willOpenMenu:` and `quickLookWithEvent:`
hooks that keep the system's AutoFill, an owner decision, and cancel a menu the
filter emptied).

`main.rs` applies it to `main` in `setup()`. Windows' navigation filter
(`services/main_navigation.rs`) acts only on document requests so the IPC custom
protocol still works.

`scripts/window-controls-check.sh` and its per-OS siblings check it with real
input (`docs/development/surface-checks.md`).

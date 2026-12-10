#!/usr/bin/env python3
"""The single-instance check (#274): a regression test for #231's guard.

A shipped Linux or Windows build allows one running instance
(`tauri_plugin_single_instance` in src-tauri/src/main.rs). A second start must
hand off to the running copy and exit in the plugin's setup, before the app's
`setup()` clears the web views' data folders and the opened documents' cache,
and the running copy must bring its window to the front. The guard is compiled
out of debug and E2E builds, so only a release build can show it.

The script starts the release binary, waits for its window and then for
start-up to finish, plants a file in each folder start-up clears
(`main-webview`, `preview-webview2` and `opened-documents` in the app's cache
directory), moves the window out of the way (Linux: X focus to the root
window; Windows: minimized), and starts the binary again. It passes when the
second copy exits with 0 within 30 s, the first is still running with one
window, every planted file is still there, and the first window comes forward
(Linux: it holds the X input focus; Windows: it is restored; whether Windows
let it take the foreground isn't checked, since that depends on the session's
foreground rights). A build without the guard fails every one of those: its
second copy runs `setup()`, which deletes the files, opens a window of its own
and keeps running.

On Windows the window must also have its web view when it is first seen (#410):
the app shows it only once it is built, so a visible window is a started one.
Shown earlier, a second launch finds no window to bring forward, and minimizing
it stops the app from starting.

Linux, on a virtual display (Xvfb, libX11, dbus-daemon and python3). The app
gets a private session bus and throwaway HOME and XDG_* folders, never the
real ones:

    xvfb-run -a python3 scripts/single-instance-check.py

It checks src-tauri/target/release/hoplodex. `--flatpak` checks the
installed Flatpak instead, through `flatpak run` (its folders are under the
throwaway HOME's .var/app); run it as scripts/flatpak/single-instance-check.sh,
which applies the Flatpak scripts' host guard.

Windows, in a desktop session (over SSH, through scripts\\windows\\gui.ps1):

    python scripts\\single-instance-check.py

A release build takes its folders from the account's known folders, which no
variable moves, so on Windows the script refuses to run when HoploDex's
settings or cache folder exists for the account (it would be a real user's)
or HoploDex is running, and deletes the two folders when it ends.

Exit codes: 0 passed, 1 a check failed, 2 couldn't run.
"""

import argparse
import ctypes
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time

LINUX = sys.platform.startswith("linux")
WINDOWS = sys.platform == "win32"

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
IDENTIFIER = "io.github.exodious.HoploDex"
TITLE = "HoploDex"
# What start-up clears, under the app's cache directory (src-tauri/src/main.rs
# `setup()`, app_dirs.rs, commands/documents.rs), each with a file planted in
# it the way the app lays it out.
PLANTED = [
    ("main-webview", "single-instance-check"),
    ("preview-webview2", "single-instance-check"),
    ("opened-documents", "1", "single-instance-check.pdf"),
]
READY_SECONDS = 90
# Linux: GTK maps the window before start-up is done, and nothing outside the
# app shows when it is, so the check gives it this long. Windows needs no wait:
# the app shows its window only once it is built (#410).
SETTLE_SECONDS = 5
HAND_OFF_SECONDS = 30
FRONT_SECONDS = 10


def refuse(message):
    print(message, file=sys.stderr)
    sys.exit(2)


def wait_for(condition, seconds, step=0.1):
    deadline = time.monotonic() + seconds
    while True:
        value = condition()
        if value or time.monotonic() > deadline:
            return value
        time.sleep(step)


class X11:
    """The app's top-level window on $DISPLAY, and the X input focus. With no
    window manager, GTK's present on the running copy sets the focus itself
    (gdk_x11_window_focus), so the focus moving to its window is what coming
    to the front is here."""

    POINTER_ROOT = 1
    IS_VIEWABLE = 2

    def __init__(self):
        from ctypes import POINTER, Structure, byref, c_char_p, c_int, c_long, c_uint, c_ulong, c_void_p
        import ctypes.util

        class Attributes(Structure):
            _fields_ = [("x", c_int), ("y", c_int), ("width", c_int), ("height", c_int),
                        ("border_width", c_int), ("depth", c_int), ("visual", c_void_p), ("root", c_ulong),
                        ("class_", c_int), ("bit_gravity", c_int), ("win_gravity", c_int),
                        ("backing_store", c_int), ("backing_planes", c_ulong), ("backing_pixel", c_ulong),
                        ("save_under", c_int), ("colormap", c_ulong), ("map_installed", c_int),
                        ("map_state", c_int), ("all_event_masks", c_long), ("your_event_mask", c_long),
                        ("do_not_propagate_mask", c_long), ("override_redirect", c_int), ("screen", c_void_p)]

        self.Attributes = Attributes

        self.byref, self.c_char_p, self.c_int, self.c_uint, self.c_ulong = byref, c_char_p, c_int, c_uint, c_ulong
        self.POINTER = POINTER
        x11 = ctypes.cdll.LoadLibrary(ctypes.util.find_library("X11"))
        x11.XOpenDisplay.restype = c_void_p
        x11.XOpenDisplay.argtypes = [c_char_p]
        x11.XDefaultRootWindow.restype = c_ulong
        x11.XDefaultRootWindow.argtypes = [c_void_p]
        x11.XQueryTree.argtypes = [c_void_p, c_ulong, POINTER(c_ulong), POINTER(c_ulong),
                                   POINTER(POINTER(c_ulong)), POINTER(c_uint)]
        x11.XFetchName.argtypes = [c_void_p, c_ulong, POINTER(c_char_p)]
        x11.XGetWindowAttributes.argtypes = [c_void_p, c_ulong, POINTER(Attributes)]
        x11.XFree.argtypes = [c_void_p]
        x11.XGetInputFocus.argtypes = [c_void_p, POINTER(c_ulong), POINTER(c_int)]
        x11.XSetInputFocus.argtypes = [c_void_p, c_ulong, c_int, c_ulong]
        x11.XSync.argtypes = [c_void_p, c_int]
        self.x11 = x11
        # A window can vanish mid-walk; the call then fails instead of Xlib's
        # default handler ending the process.
        self.ignore = ctypes.CFUNCTYPE(c_int, c_void_p, c_void_p)(lambda _dpy, _error: 0)
        x11.XSetErrorHandler(self.ignore)
        self.dpy = x11.XOpenDisplay(None)
        if not self.dpy:
            refuse("no X display: run under xvfb-run -a")
        self.root = x11.XDefaultRootWindow(self.dpy)

    def children(self, window):
        root, parent = self.c_ulong(), self.c_ulong()
        kids, count = self.POINTER(self.c_ulong)(), self.c_uint()
        if not self.x11.XQueryTree(self.dpy, window, self.byref(root), self.byref(parent),
                                   self.byref(kids), self.byref(count)):
            return [], None
        found = [kids[i] for i in range(count.value)]
        if kids:
            self.x11.XFree(kids)
        return found, parent.value

    def windows(self):
        """The top-level windows titled HoploDex (no window manager reparents
        them) that are mapped: GTK names a window before it maps it, and focus
        can't go to one that isn't."""
        found = []
        for window in self.children(self.root)[0]:
            name, attributes = self.c_char_p(), self.Attributes()
            if self.x11.XFetchName(self.dpy, window, self.byref(name)) and name.value:
                if (name.value.decode(errors="ignore") == TITLE
                        and self.x11.XGetWindowAttributes(self.dpy, window, self.byref(attributes))
                        and attributes.map_state == self.IS_VIEWABLE):
                    found.append(window)
                self.x11.XFree(name)
        return found

    def move_away(self, window):
        self.x11.XSetInputFocus(self.dpy, self.POINTER_ROOT, self.POINTER_ROOT, 0)
        self.x11.XSync(self.dpy, False)
        return not self.in_front(window)

    def started(self, window):
        time.sleep(SETTLE_SECONDS)
        return None

    def in_front(self, window):
        focus, revert = self.c_ulong(), self.c_int()
        self.x11.XGetInputFocus(self.dpy, self.byref(focus), self.byref(revert))
        current = focus.value
        while current and current not in (self.POINTER_ROOT, self.root):
            if current == window:
                return True
            current = self.children(current)[1]
        return False

    AWAY = "the X input focus moved to the root window"
    FRONT = "it took the X input focus"


class Win32:
    """The app's visible windows, and their minimized state."""

    SW_MINIMIZE = 6

    def __init__(self):
        from ctypes import wintypes

        user32 = ctypes.WinDLL("user32", use_last_error=True)
        self.proc = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
        user32.EnumWindows.argtypes = [self.proc, wintypes.LPARAM]
        user32.GetWindowTextW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
        user32.IsWindowVisible.argtypes = [wintypes.HWND]
        user32.IsIconic.argtypes = [wintypes.HWND]
        user32.ShowWindow.argtypes = [wintypes.HWND, ctypes.c_int]
        user32.FindWindowW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR]
        user32.FindWindowW.restype = wintypes.HWND
        user32.EnumChildWindows.argtypes = [wintypes.HWND, self.proc, wintypes.LPARAM]
        user32.GetClassNameW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
        self.user32 = user32

    def windows(self):
        found = []

        def each(hwnd, _):
            text = ctypes.create_unicode_buffer(256)
            self.user32.GetWindowTextW(hwnd, text, 256)
            if text.value == TITLE and self.user32.IsWindowVisible(hwnd):
                found.append(hwnd)
            return True

        self.user32.EnumWindows(self.proc(each), 0)
        return found

    def running(self):
        """The plugin's hidden window: a HoploDex is running in this session."""
        return bool(self.user32.FindWindowW(f"{IDENTIFIER}-sic", f"{IDENTIFIER}-siw"))

    def has_web_view(self, window):
        """Whether WebView2's window is inside it: the controller exists."""
        classes = []

        def each(hwnd, _):
            text = ctypes.create_unicode_buffer(256)
            self.user32.GetClassNameW(hwnd, text, 256)
            classes.append(text.value)
            return True

        self.user32.EnumChildWindows(window, self.proc(each), 0)
        return any(name.startswith("Chrome_WidgetWin") for name in classes)

    def started(self, window):
        if self.has_web_view(window):
            return None
        return "the first copy's window was visible before its web view existed"

    def move_away(self, window):
        self.user32.ShowWindow(window, self.SW_MINIMIZE)
        return wait_for(lambda: self.user32.IsIconic(window), 5)

    def in_front(self, window):
        return not self.user32.IsIconic(window)

    AWAY = "minimized"
    FRONT = "it was restored"


def linux_env(scratch, bus):
    """The app's environment: a throwaway home and XDG folders, the private bus,
    and only what the display and the Flatpak need from this one."""
    env = {name: os.environ[name] for name in
           ("PATH", "DISPLAY", "XAUTHORITY", "LANG", "FLATPAK_USER_DIR", "DBUS_SYSTEM_BUS_ADDRESS")
           if name in os.environ}
    folders = {name: os.path.join(scratch, name) for name in ("home", "data", "cache", "config", "state", "runtime")}
    for path in folders.values():
        os.makedirs(path)
    os.chmod(folders["runtime"], 0o700)
    env.update(HOME=folders["home"], XDG_DATA_HOME=folders["data"], XDG_CACHE_HOME=folders["cache"],
               XDG_CONFIG_HOME=folders["config"], XDG_STATE_HOME=folders["state"],
               XDG_RUNTIME_DIR=folders["runtime"], DBUS_SESSION_BUS_ADDRESS=bus, GDK_BACKEND="x11")
    return env


def start_bus(scratch):
    """A private session bus, so the check's copies never meet a HoploDex
    running in this desktop session. It starts no service on request (no
    service folders), so no keyring daemon is started outside the throwaway
    folders."""
    config = os.path.join(scratch, "session.conf")
    with open(config, "w") as f:
        f.write(f"""<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
  "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <listen>unix:path={scratch}/session_bus_socket</listen>
  <auth>EXTERNAL</auth>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
""")
    bus = subprocess.Popen(["dbus-daemon", f"--config-file={config}", "--nofork", "--print-address=1"],
                           stdout=subprocess.PIPE, text=True, cwd=scratch)
    address = bus.stdout.readline().strip()
    if not address:
        bus.kill()
        refuse("the private session bus didn't start")
    return bus, address


def start(command, env, log):
    kwargs = {"start_new_session": True} if LINUX else {}
    app = subprocess.Popen(command, env=env, stdout=log, stderr=subprocess.STDOUT, **kwargs)
    app.hoplodex_env = env
    return app


def stop(app):
    if app.poll() is not None:
        return
    if LINUX:
        # A Flatpak's app runs in a session of bwrap's, which only `flatpak kill` reaches.
        if app.args[:2] == ["flatpak", "run"]:
            subprocess.run(["flatpak", "kill", IDENTIFIER], env=app.hoplodex_env,
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=30)
        os.killpg(app.pid, signal.SIGTERM)
        try:
            app.wait(timeout=20)
        except subprocess.TimeoutExpired:
            pass
        try:
            os.killpg(app.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
    else:
        app.kill()
    app.wait()


def remove(path):
    """On Windows, WebView2's processes hold the folder for a moment after the app ends."""
    wait_for(lambda: (shutil.rmtree(path, ignore_errors=True), not os.path.exists(path))[1], 30, 0.5)
    if os.path.exists(path):
        print(f"could not remove {path}; delete it by hand", file=sys.stderr)


def check(desktop, command, env, cache, logs):
    """Runs both copies; returns the failures, an empty list when the guard held."""
    first_log = open(os.path.join(logs, "first.log"), "w")
    second_log = open(os.path.join(logs, "second.log"), "w")
    first = start(command, env, first_log)
    second = None
    try:
        # Polled fast: a window shown before it is built must be seen unbuilt.
        windows = wait_for(lambda: first.poll() is not None or desktop.windows(), READY_SECONDS, 0.01)
        if first.poll() is not None:
            return [f"the first copy exited at start ({first.returncode}); see first.log"]
        if not windows:
            return [f"the first copy's window didn't appear in {READY_SECONDS} s"]
        window = windows[0]
        unready = desktop.started(window)
        if unready:
            return [unready]
        # Start-up has cleared the folders before it builds the window.
        planted = []
        for parts in PLANTED:
            path = os.path.join(cache, *parts)
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "w") as f:
                f.write("planted by the single-instance check\n")
            planted.append(path)
        if not desktop.move_away(window):
            return [f"the first copy's window couldn't be put out of the way ({desktop.AWAY})"]
        print(f"first copy running, files planted, window put out of the way ({desktop.AWAY})", flush=True)

        began = time.monotonic()
        second = start(command, env, second_log)
        failures = []
        try:
            second.wait(timeout=HAND_OFF_SECONDS)
            if second.returncode == 0:
                print(f"second copy handed off and exited 0 in {time.monotonic() - began:.1f} s", flush=True)
            else:
                failures.append(f"the second copy exited with {second.returncode}, not 0; see second.log")
        except subprocess.TimeoutExpired:
            failures.append(f"the second copy was still running after {HAND_OFF_SECONDS} s")
        if first.poll() is not None:
            failures.append(f"the first copy exited ({first.returncode}); see first.log")
        gone = [path for path in planted if not os.path.exists(path)]
        if gone:
            failures.append("start-up cleared " + ", ".join(os.path.relpath(p, cache) for p in gone))
        if first.poll() is None and not wait_for(lambda: desktop.in_front(window), FRONT_SECONDS):
            failures.append(f"the first copy's window didn't come forward in {FRONT_SECONDS} s")
        count = len(desktop.windows())
        if count != 1:
            failures.append(f"{count} HoploDex windows are open, not 1")
        if not failures:
            print(f"first copy still running, every planted file there, and {desktop.FRONT}", flush=True)
        return failures
    finally:
        for app in (second, first):
            if app:
                stop(app)
        first_log.close()
        second_log.close()


def main():
    parser = argparse.ArgumentParser(description="The single-instance check (#274).")
    parser.add_argument("--flatpak", action="store_true", help="check the installed Flatpak (Linux)")
    args = parser.parse_args()
    if not (LINUX or WINDOWS):
        refuse("Linux and Windows only: macOS builds have no single-instance guard")
    if args.flatpak:
        if not LINUX:
            refuse("--flatpak is Linux's")
        if not os.environ.get("FLATPAK_USER_DIR"):
            refuse("--flatpak runs from scripts/flatpak/single-instance-check.sh, which names the installation")
        command = ["flatpak", "run", "--user", IDENTIFIER]
    else:
        binary = os.path.join(ROOT, "src-tauri", "target", "release", "hoplodex.exe" if WINDOWS else "hoplodex")
        if not os.path.isfile(binary):
            refuse(f"build the release binary first: {binary} not found")
        command = [os.path.abspath(binary)]

    scratch = tempfile.mkdtemp(prefix="hoplodex-single-instance-")
    logs = os.path.join(scratch, "logs")
    os.mkdir(logs)
    bus = None
    made = []
    failures = []
    try:
        if LINUX:
            desktop = X11()
            bus, address = start_bus(scratch)
            env = linux_env(scratch, address)
            cache = (os.path.join(env["HOME"], ".var", "app", IDENTIFIER, "cache", IDENTIFIER) if args.flatpak
                     else os.path.join(env["XDG_CACHE_HOME"], IDENTIFIER))
        else:
            desktop = Win32()
            config = os.path.join(os.environ["APPDATA"], IDENTIFIER)
            cache = os.path.join(os.environ["LOCALAPPDATA"], IDENTIFIER)
            if desktop.running():
                refuse("HoploDex is running in this session: quit it first")
            if [p for p in (config, cache) if os.path.exists(p)]:
                refuse(f"HoploDex's folders exist for this account ({config}, {cache}): this check "
                         "runs only where they don't, since it deletes them when it ends")
            made = [config, cache]
            env = dict(os.environ)
        failures = check(desktop, command, env, cache, logs)
    finally:
        if bus:
            bus.kill()
            bus.wait()
        for path in made:
            remove(path)
        if failures:
            for name in ("first.log", "second.log"):
                with open(os.path.join(logs, name), errors="replace") as f:
                    print(f"--- {name}\n{f.read()}", end="", flush=True)
        shutil.rmtree(scratch, ignore_errors=True)

    for failure in failures:
        print(f"FAIL  {failure}", flush=True)
    print("PASS  the second copy handed off and exited before start-up cleared anything"
          if not failures else f"single-instance check failed ({len(failures)})", flush=True)
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    main()

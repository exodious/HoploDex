# macOS

_Part of the [development docs](../../DEVELOPMENT.md)._

## What runs on macOS

**macOS (partly ported, #28):** the harness gives the app a `HOME` inside
the sandbox (only the app; cargo keeps the real one), since macOS builds
Application Support, Caches and Documents from `HOME` and ignores `XDG_*`.
It runs on the host, with the app's window on the real desktop. It needs an
unlocked, logged-in session: while the screen is locked, WKWebView reports
every page as hidden and gives it no animation frames, so every step times
out with "The app never settled". The tests that use real input
(`e2e/support/realInput.ts`, X11 only: `databases`' owl beak, `backups`' restore-dialog
regressions, one test each in `browse-search`, `browser-controls`,
`document-preview` and `locking`, all of `cartridges-actions`, `regulated-items` and the
`accessories-*` files) are skipped, and reported as
pending. `quit-cleanup.py` runs there too (see [Quit cleanup](e2e.md#quit-cleanup)), and so does the
screenshot walk, but macOS keeps a window within the screen, so the
full-page shots are cut off at the screen's height unless the display is
taller than the page (`scripts/tart-vm.sh start --tall` gives its VM
1920×4200, as Linux's Xvfb screen).

## macOS in a VM

**macOS in a VM:** to test macOS without your own account's data nearby,
use a [tart](https://tart.run) VM made from a Cirrus Labs image with Xcode
(`ghcr.io/cirruslabs/macos-tahoe-xcode`). `scripts/tart-vm.sh` sets one up
and runs the tests in it as a standard (non-admin) user:

```bash
scripts/tart-vm.sh setup                   # clone, create hoplotest, install the toolchain, log it in at boot
scripts/tart-vm.sh start                   # start it with a 1920×1080 screen, for the tests and manual testing
scripts/tart-vm.sh test                    # copy the checkout in, lint and test over SSH, E2E in its desktop
scripts/tart-vm.sh ssh npx vitest run src/features/firearms/FirearmForm.fields.test.tsx   # one command
scripts/tart-vm.sh gui npm run test:e2e -- --spec e2e/specs/record-firearm.e2e.ts
scripts/tart-vm.sh start --tall            # restart it with a 1920×4200 screen, for the screenshot walk
scripts/tart-vm.sh gui bash -c 'npm run build && npm run screenshots'
scripts/tart-vm.sh fetch e2e/screenshots-out   # copy results back
scripts/tart-vm.sh start                   # back to 1920×1080
```

The VM's screen is 1920×1080 unless you ask for the tall one. The screenshot
walk needs 1920×4200, since macOS keeps a window within the screen and the
full-page shots grow to 4000, but tart's window shrinks a screen that tall
until the desktop is too small to use by hand. tart changes the screen only
while the VM is stopped, so `start` shuts a running VM down and starts it
again when it has the other size, or when it was started with `--vnc` and
this `start` doesn't ask for it, or the other way round (`setup` keeps a
running VM's). It also turns off tart's display refit
(`--no-display-refit`), which otherwise reshapes the VM's screen to fit tart's
window (one that remembered an earlier size gave a 1920×2012 screen for
1080), so the screen is the size asked for and tart scales it into the
window. Set `HOPLODEX_VM_DISPLAY` (such as
`1440x900px`) for a usual screen that suits your own; keep it at least
1200×800 for the E2E window.

The VM's disk is 200 GB; set `HOPLODEX_VM_DISK` (in GB) for another size.
The default image's disk is 140 GB and tart only grows one, so `setup`
refuses a smaller size, and one below what an existing VM has. Run against an
existing, stopped VM with a smaller disk, `setup` grows it. Left unset, a
bigger VM keeps its disk. `setup` fails if the guest's APFS container ends
up more than 10 GB smaller than the VM's disk. The disk image takes host
space only as the guest fills it.

`setup` uses the image's `admin` only to grow the guest's APFS container over
that disk, create the user, turn off sleep,
skip the user's Setup Assistant, log it in automatically at boot and give
Terminal and SSH sessions Accessibility and Screen Recording (and Terminal
Automation of loginwindow, for the [session check](#a-real-screen-lock-and-log-out-before-a-release)'s
log out), and turn off
the "bypass the private window picker" question macOS otherwise asks each of
them at the first screenshot and every 30 days (`forceBypassScreenCaptureAlert`,
as a managed preference that a small LaunchDaemon puts back after each boot).
The toolchain (rustup, cargo-nextest, Node and npm at the `Dockerfile`'s
versions) goes in the user's home. Running it again finishes what's left.
Shut the VM down with `scripts/tart-vm.sh stop`, not `tart stop`, which cuts a macOS guest's power
and loses whatever it hasn't written to disk yet. The script's header lists
its settings (`HOPLODEX_VM` and friends, for a VM you already have). The rest
of this paragraph is what it does for you. To set a VM up by hand, install the
prerequisites in it and leave it logged in at its desktop. Copy the checkout in with
`rsync -a --exclude .git --exclude src-tauri/target --exclude node_modules
--exclude dist --exclude e2e/screenshots-out ./ <user>@$(tart ip <vm>):HoploDex/`
(with `--delete`, exclude those by name even if `.gitignore` is a filter too:
macOS's rsync deletes files a dir-merge filter alone matches).
Over SSH, mind where a GUI app starts. A program started from an SSH session
runs in launchd's `Background` session (`launchctl managername` says so) and
never gets a window: the app starts, logs, and waits forever. Run the E2E
suite from a Terminal in the VM, or from SSH start the app through Terminal
(`open -a Terminal run.command`) and drive it from SSH, as
`scripts/macos/pdf-surface-check.sh` does. Whatever posts mouse input or
takes screenshots (`sshd-keygen-wrapper` over SSH, or Terminal) needs Accessibility
and Screen Recording in the VM's Privacy & Security settings. Until someone
answers it, the first request's prompt sits over the middle of the screen
and catches the clicks. The tart VM and podman's VM together can need more
memory than a host has; if so, run the dev container's checks on another
computer.

## The VM's network

The VM runs only on [softnet](https://github.com/cirruslabs/softnet)'s
isolated network (`tart run --net-softnet`), never tart's default shared
one. From the guest, the internet is reachable (`setup`'s downloads, the
builds, `npm run audit`), but the local network is not, over IPv4 or IPv6:
not the router, other machines, or the Mac's own addresses there and on its
other networks.

The script also starts it with
`--net-softnet-block=out @host,out 224.0.0.0/4`, so nothing the VM starts
reaches the Mac: nothing it runs has a reason to connect there. Without it
softnet lets the guest reach the Mac's address on the VM's private bridge,
where the Mac's services that listen on every interface would answer. `out`
blocks only the connections the VM starts, so SSH and VNC from the Mac, and
`sync`, `gui`, `fetch` and the rest, work as before (a bare `@host` also drops
the guest's SSH replies). The second rule blocks multicast, Bonjour included,
which `@host` alone lets through. Blocking needs no admin step beyond the
softnet sudoers rule below.

So a connection made by hand from the VM to the Mac (to a server there, say)
fails too. softnet also forgets a connection after 5 idle minutes, so an SSH
session without keepalives can hang on a long quiet command; the script sends
them.

The Mac is the DNS server the guest is offered, so `setup` sets the guest's
to [Quad9](https://quad9.net) (`9.9.9.9`, `149.112.112.112`) instead. Quad9
sees every name the VM looks up, sent unencrypted from the Mac's internet
connection, and refuses names it lists as malicious. Names only the Mac can
resolve don't resolve in the VM. A VM set up before this needs `setup` run
once; until then its name lookups fail.

softnet gives the VM a new private subnet at every start, so the guest's
address changes each time; the script asks tart for it again whenever it
needs it, since until the new lease comes, `tart ip` answers with the last
run's.

softnet needs root to start, so the Mac needs, once, a sudoers rule that lets
the account running the script start it without a password. `start` (and
`setup`) checks for it and refuses to start the VM without it, printing the
installed softnet version, its resolved path in Homebrew's Cellar and the
line to put in `/etc/sudoers.d/tart-softnet`, which an admin writes with
`sudo visudo -f /etc/sudoers.d/tart-softnet`:

```text
<user> ALL=(root) NOPASSWD: SETENV: /opt/homebrew/bin/softnet, /opt/homebrew/Cellar/softnet/<version>/bin/softnet
```

The rule runs softnet as root without a password, so it is safe only while the
account that runs `tart-vm.sh` can't write to softnet's Homebrew install:
anyone who can replace that binary gets passwordless root.

The rule names the version, so a Homebrew upgrade of softnet, which moves it
to a new Cellar path, makes `start` refuse again: check whether softnet's
version changed and edit the rule to name the new path. (softnet re-runs
itself through `sudo` with its own path and environment, hence `SETENV` and
both paths.) A root-owned softnet with the SUID bit, tart's other way, also
passes the check.

## A real screen lock and log out, before a release

The E2E suite sends the app the screen lock's notices, and a log out's quit
event, without the VM locking or logging out (#36, [E2E
tests](e2e.md#the-oss-notices-on-windows-and-macos)). Before each release,
check the real thing too, in the VM:

```bash
scripts/tart-vm.sh start --vnc     # tart's VNC server instead of its window
scripts/tart-vm.sh session-check   # a few minutes
scripts/tart-vm.sh stop
```

It copies the checkout in, builds, and runs `e2e/vm/session-check.e2e.ts`
three times in the test user's desktop, each with unsaved input left in the
app's edit form and the lock at a screen lock on:

- **A real screen lock.** The run locks the screen with a real
  Control-Command-Q and checks the app locked. The script then types the test
  user's password at the lock screen, and the run checks the unlock opened
  nothing (the chooser still says the app locked), then opens the database
  again and resumes the input the lock kept.
- **A real log out.** The run ends with the app left running and a real log
  out on its way (loginwindow's `kAEReallyLogOut`, sent by
  `real_input.swift`'s `logout`). The script checks the user was logged out and
  the app quit, types the password at the login window, and the run after
  checks the app's log (`app.log` in the sandbox) has no crash line and macOS
  wrote no crash report for it since (`~/Library/Logs/DiagnosticReports`), then
  opens the database again and resumes the input the log out kept.

The password is typed over tart's VNC server (`--vnc-experimental`,
Virtualization.framework's own), whose keys arrive as the VM's keyboard: the
lock screen and the login window take no synthetic input from inside the VM.
The client is `scripts/macos/vnc-keys.swift`, which the script builds on the
Mac host with `swiftc` (Xcode's command line tools) and gives both passwords on
stdin: tart's, from `run.log` in the state directory, and the test user's,
from the file there. It connects before each lock or log out and types on
that connection: tart calls its VNC server experimental, and twice in five
tries the VM stopped when a new connection was made to its locked screen. A
VM started with `--vnc` has no window; to watch it, open the `vnc://` address
in `run.log` with Screen Sharing, which makes a connection of its own.

The sandbox is `~/.hoplodex-session-check` in the VM, kept from the log out run
to the run after it, and deleted at the end, even when the check fails. A
check that fails also stops a log out still waiting, and types the password
again if it left the screen locked or the user logged out. A real sleep can't
be checked in any VM, so it stays a check on a real Mac.

The log out needs Terminal to have Automation of loginwindow, which `setup`
grants where SIP is off (in the user's own TCC database, once the user has
logged in; run `setup` again on a VM made before it did). Without it the log
out is refused without asking, and the check fails saying the user is still
logged in. A VM shut down while its screen is locked locks it again at the next
boot, since loginwindow remembers that the automatically logged-in user's
screen was locked; `session-check` unlocks it before it starts.

Never run the spec anywhere but the VM: it locks the screen of whoever runs
it, and its log out ends every app of theirs. It runs only with
`HOPLODEX_E2E_SESSION_CHECK`, which only `session-check` sets, and isn't in
the suite's `specs/`.

## Driving the Mac from Linux, over SSH

**Driving the Mac from Linux, over SSH.** Agents run on Linux and reach
macOS through the Mac host, the Mac that runs the tart VM, over SSH;
`scripts/tart-vm.sh` there does the rest. A non-interactive SSH session
doesn't read the login profile, so Homebrew's tart isn't on its `PATH`:
start every command with `export PATH=/opt/homebrew/bin:$PATH`.

```bash
mac() { ssh -n <user>@<mac-host> "export PATH=/opt/homebrew/bin:\$PATH; cd ~/hoplodex-<task> && $1"; }
ssh -n <user>@<mac-host> 'git clone -q -b <branch> <repository> ~/hoplodex-<task>'   # once per task, after pushing <branch>
mac 'git pull -q --ff-only'                     # after each push
mac 'scripts/tart-vm.sh start'
mac 'scripts/tart-vm.sh test'                   # or sync, then gui for one command:
mac 'scripts/tart-vm.sh sync && scripts/tart-vm.sh gui npm run test:e2e -- --spec e2e/specs/record-firearm.e2e.ts'
mac 'scripts/tart-vm.sh fetch e2e/screenshots-out'
mac 'scripts/tart-vm.sh stop'                   # always, even after a failure
scp -r '<user>@<mac-host>:hoplodex-<task>/e2e/screenshots-out' e2e/   # results back to Linux
```

- **The checkout** is a clone of its own for each task, in the host
  account's home, never someone's existing checkout, which may hold work
  in progress. Code goes over through GitHub: push the branch, then pull it
  there. `sync` (and `test`, which syncs first) copies it into the VM.
- **The order** is `start`, then `test` (or `sync` and `gui`), then `fetch`,
  then `stop`. Stop the VM even when a step fails, so the next run finds the
  host free.
- **One VM at a time** on the host, with at most 8 GB
  (`HOPLODEX_VM_MEMORY`, 8192 by default): if `tart list` shows one
  running, wait for it rather than starting another.
- **One GUI or E2E run at a time** in the VM, as on Windows.

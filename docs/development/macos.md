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
again when it has the other size. It also turns off tart's display refit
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

## A real screen lock and log out, before a release

The E2E suite sends the app the screen lock's notices, and a log out's quit
event, without the VM locking or logging out (#36, [E2E
tests](e2e.md#the-oss-notices-on-windows-and-macos)). Before each release,
check the real thing too, in the VM:

```bash
scripts/tart-vm.sh start
scripts/tart-vm.sh session-check   # a few minutes, with two restarts of the VM
scripts/tart-vm.sh stop
```

It copies the checkout in, builds, and runs `e2e/vm/session-check.e2e.ts` four
times in the test user's desktop. A run that leaves unsaved input in the app's
edit form, with the lock at a screen lock on, then either locks the screen
with a real Control-Command-Q, and checks the app locked, or ends with the app
left running and a real log out (loginwindow's `kAEReallyLogOut`, sent by
`real_input.swift`'s `logout`), which must quit it. The script restarts the
VM to get the desktop back (unlocking would need the password at the lock
screen), and checks the app had quit before that restart. The run after
opens the database again and resumes the input the lock or the log out kept.
Its sandbox is `~/.hoplodex-session-check` in the VM, kept from one run to
the next, since the restart empties the temp folder, and deleted at the end,
even when the check fails. A real sleep can't be checked in any VM, so it
stays a check on a real Mac.

The log out needs Terminal to have Automation of loginwindow, which `setup`
grants where SIP is off (in the user's own TCC database, once the user has
logged in; run `setup` again on a VM made before it did). Without it the log
out is refused without asking, and the check fails saying the user is still
logged in. The restart needs the image's `admin`: loginwindow remembers that
the automatically logged-in user's screen was locked and would lock it again
at boot (`autoLoginUserScreenLocked`), so the script clears that first. A VM
that boots to a locked screen after a lock of your own needs the same:
`sudo defaults delete /Library/Preferences/com.apple.loginwindow
autoLoginUserScreenLocked` as `admin`, then a restart.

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

# Real session events on the Proxmox test VMs, before a release

_Part of the [development docs](../../DEVELOPMENT.md)._

The E2E suite sends the app the OS's sleep, screen-lock and session-end
notices on every pull request: through D-Bus stand-ins on Linux, and to the
running app's own listener on Windows and macOS ([E2E](e2e.md), "The OS's
notices"). Before a release, `scripts/proxmox-vm.sh session-check` checks what
those stand in for, on two test VMs on Proxmox: a Windows one and a Linux
(Ubuntu, GNOME) one. The macOS VM has its own check
([macOS](macos.md#a-real-screen-lock-and-log-out-before-a-release)). It runs on
a Linux host, which reaches each VM's test user over SSH and Proxmox's API with
a token.

```bash
HOPLODEX_WINDOWS_SSH=<windows test user> HOPLODEX_WINDOWS_PASSWORD_FILE=<file> scripts/proxmox-vm.sh session-check windows   # --ref <pushed ref>, default origin/main
HOPLODEX_LINUX_SSH=<linux test user> HOPLODEX_LINUX_PASSWORD_FILE=<file> scripts/proxmox-vm.sh session-check linux   # builds and copies this checkout
```

Each takes about ten minutes and the VM's desktop away for all of it, so run
it with the VM to yourself. Each runs `e2e/vm/session-check.e2e.ts` once per
step, `HOPLODEX_E2E_SESSION_CHECK` naming it: a run leaves unsaved notes in a
record's edit form and the real event happens. After a screen lock or sleep,
the same run checks, once the screen is unlocked, that the app opened nothing
and that the notes are offered and resume; after a shutdown or sign-out, the
next run opens the database again in the same sandbox
(`~/.hoplodex-session-check` in the VM) and checks the notes the same way,
and that the app logged no crash (003 US6-4a, US6-4d, US6-6, US6-6a, FR-033,
FR-037, FR-038, FR-039). The sleep run turns the lock at a screen lock off,
since GNOME locks the screen before the VM sleeps: only the lock at sleep can
lock the app.

A Linux log out keeps the unsaved input both ways the app is installed: the
native build registers with GNOME's session manager
([#354](https://github.com/exodious/HoploDex/issues/354)), and the Flatpak,
which can't reach it, uses the Inhibit portal's session monitor
([#355](https://github.com/exodious/HoploDex/issues/355)). Without them the app
ends when GNOME's Xwayland does, with no signal, before it keeps the input.
E2E's logind stand-ins can't show it; only a real log out does.

| VM | Event | How it is made | How the desktop comes back |
|---|---|---|---|
| Windows | shutdown | `shutdown /s /t 0` in the test user's desktop session (`gui.ps1`): every app gets `WM_QUERYENDSESSION`, then `WM_ENDSESSION` | Proxmox starts the VM; auto-logon |
| Windows | sign-out | `shutdown /l` in the desktop session: the same messages, with `ENDSESSION_LOGOFF` | the password typed at the sign-in screen through Proxmox's `sendkey`, after Ctrl+Alt+Del |
| Linux | screen lock | `loginctl lock-session`: logind's `Lock`, GNOME's lock screen, `LockedHint` | `loginctl unlock-session`, by the run |
| Linux | sleep | `systemctl suspend` in the user's systemd manager: logind's `PrepareForSleep`, then S3 | Proxmox's `status/resume` once it reports the guest suspended; `loginctl unlock-session` |
| Linux | shutdown | `systemctl poweroff` in the user's systemd manager: logind's `PrepareForShutdown`, then every process is stopped | Proxmox starts the VM; GDM's auto-login |
| Linux | log out | `gnome-session-quit --logout --no-prompt`; the script then leaves the VM alone for a minute, so the user's last session ends as it does for a user | the password typed at GDM's login screen through Proxmox's `sendkey` |

**The shutdown and the sign-out are made inside the guest**, as a user makes
them, never by Proxmox: its shutdown goes through the QEMU guest agent, which
on Windows forces it and skips `WM_QUERYENDSESSION`. The Windows ones are asked
for from the desktop session, since over SSH `shutdown.exe` counts as a remote
shutdown and is refused ("Access is denied"). Auto-logon on Windows and GDM's
automatic login on Linux sign the user in only at boot, so after the sign-out
or log out the script signs them in at the sign-in screen as a user does,
typing at the VM's screen through Proxmox; the restarts after a shutdown are
Proxmox's `status/start`. If the Linux VM
isn't back five minutes after the resume, the script resets it through
Proxmox and the check fails.

## What each VM needs

- **Proxmox:** an API token, privilege-separated, for a user of its own, with a
  role of `VM.Audit`, `VM.PowerMgmt` and `VM.Console` (for `sendkey`) on the
  two VMs only (`/vms/<id>`), nothing on the node, storage or pools. It is read from
  `HOPLODEX_PROXMOX_ENV` (default `~/.config/hoplodex-proxmox/token.env`, mode
  600), which sets `PVE_URL`, `PVE_TOKEN_ID`, `PVE_TOKEN_SECRET`,
  `PVE_WINDOWS_VMID` and `PVE_LINUX_VMID`. The script reads the secret in a
  subshell and passes it to `curl` on its standard input, never on a command
  line, and it never goes into a VM. The host must trust Proxmox's TLS
  certificate.
- **Windows:** set up as a test machine ([Windows](windows.md): auto-logon, a
  checkout at `C:\HoploDex`, or `HOPLODEX_WINDOWS_CHECKOUT`), with "Shut down
  the system" granted to the test user, and the test user's password in a
  file of the host's named by `HOPLODEX_WINDOWS_PASSWORD_FILE`, as for Linux
  (below). Auto-logon keeps a copy of the password of its own, so after a
  change of the test user's password run its setup again
  ([Windows](windows.md)), or the VM comes back from the shutdown to the
  sign-in screen and the check fails. The `--ref` the checkout is switched to
  must be pushed.
- **Linux:** GNOME with GDM's automatic login for the test user, S3 on for the
  VM (`args: -global PIIX4_PM.disable_s3=0`, then a full stop and start, by an
  administrator of the host; `/sys/power/mem_sleep` then shows `[deep]`), and
  the test user's password in a file of the host's (mode 600, the password
  alone, typed with a US layout) named by `HOPLODEX_LINUX_PASSWORD_FILE`: the
  script passes it to `curl` a key at a time on its standard input, never on
  a command line, in a log or into the VM. The test user needs no
  administrator and gets no build tools: this checkout is built in the dev
  container (`HOPLODEX_E2E_PREBUILT=1` then runs E2E against those binaries)
  and copied into `~/HoploDex`, Node at the `Dockerfile`'s version goes into
  `~/.local/node` (the official build, checksum-checked on the host,
  `scripts/node-in-home.sh`), and both are removed at the end, as is the
  sandbox. The VM needs only `tar`, `xz`, `systemd-run`,
  `loginctl` and `gnome-session-quit`. The app runs on the user's desktop
  (its Xwayland, `GDK_BACKEND=x11` as everywhere in E2E), in a scope of its
  own, as GNOME starts an app. A blank or locked screen gives the page no
  frames, so each run first wakes the screen with a Shift key through Proxmox,
  unlocks it if GNOME locked it as it blanked the idle VM (`loginctl
  unlock-session`, as the run's own unlock does), and holds off GNOME's idle
  blanking while it runs (`gnome-session-inhibit --inhibit idle`), as a user
  at the VM would.

Each run leaves the VM running, with the test user signed in, the screen
unlocked, and no app, sandbox, checkout or Node of its own, also when it fails
(a trap cleans up, starting the VM if it is stopped and signing the user in
if the VM answers over SSH with no session of theirs and the run hasn't tried
a sign-in yet; a VM that doesn't answer is left as it is for the maintainer).

## A real sleep on Windows and macOS

The Linux VM sleeps for real (above); the others don't:

- **Windows:** every S3 resume of the Windows test VM crashes the guest, so a
  real sleep isn't part of the check until that's fixed. In December 2026,
  three suspends from inside the guest (`SetSuspendState`) reached S3 and
  Proxmox's `status/resume` woke QEMU, but each time Windows bugchecked on
  resume: twice it rebooted itself, and once it hung until a hard reset. Its
  event log shows each as an unexpected shutdown (Kernel-Power 41, EventLog
  6008), with `volmgr` 161 "Dump file creation failed" (BugCheckProgress
  0x120A0A20), so there is no bugcheck code, and nothing from the display or
  network drivers. Windows' sleep is covered by the notices E2E sends the
  running app (`locking.e2e.ts`).
- **macOS:** no VM can sleep ([macOS](macos.md)).

On both, a real sleep stays a check on real hardware.

#!/usr/bin/env bash
# Before a release: real session events against the running app in the test
# VMs on Proxmox (#36), driven from a Linux host. See
# docs/development/proxmox-vms.md.
#
#   scripts/proxmox-vm.sh session-check windows [--ref REF]
#       In the Windows test VM: leaves unsaved input in the running app, shuts
#       the VM down from inside and has Proxmox start it again, then checks the
#       next open offers the input; then the same with a sign-out. REF (default
#       origin/main) is what the VM's checkout is switched to first; push it
#       before.
#   scripts/proxmox-vm.sh session-check linux
#       In the Linux test VM (GNOME, auto-login): a real screen lock, sleep,
#       shutdown and log out, each leaving unsaved input that the next open
#       must offer. Nothing is built in the VM: this checkout is built in
#       the dev container and copied in with its binaries, and Node goes into
#       the test user's home; all of it is removed at the end.
#
# The spec (e2e/vm/session-check.e2e.ts) runs in the VM's desktop session
# through scripts/windows/gui.ps1, as HOPLODEX_E2E_SESSION_CHECK names the
# run. The shutdown and the sign-out are started from inside the guest's
# desktop session, as a user starts them, by the test user (who needs "Shut
# down the system"):
# Proxmox starts the VM again, reads its state and types the password at the
# sign-in screen after a sign-out; it never shuts the VM down. A shutdown through
# Proxmox would go through the QEMU guest agent, which on Windows forces it and
# skips WM_QUERYENDSESSION, the message the app answers.
#
# Environment:
#   HOPLODEX_WINDOWS_SSH   the Windows VM's test user over SSH, such as an
#                          alias in ~/.ssh/config (required)
#   HOPLODEX_WINDOWS_CHECKOUT
#                          its checkout (default C:\HoploDex)
#   HOPLODEX_WINDOWS_PASSWORD_FILE
#                          a file (mode 600) holding that user's password alone,
#                          typed at the sign-in screen through Proxmox to sign
#                          them in again after the sign-out (required for
#                          windows; as for Linux's, below)
#   HOPLODEX_LINUX_SSH     the Linux VM's test user over SSH (required for linux)
#   HOPLODEX_LINUX_PASSWORD_FILE
#                          a file (mode 600) holding that user's password alone,
#                          typed at GDM's login screen through Proxmox to log
#                          them in again after the log out (required for linux;
#                          it goes to curl on standard input, never into a
#                          command line, a log or the VM's disk)
#   HOPLODEX_PROXMOX_ENV   a file (mode 600) setting PVE_URL (https://host:8006),
#                          PVE_TOKEN_ID (user@realm!name), PVE_TOKEN_SECRET,
#                          PVE_WINDOWS_VMID and PVE_LINUX_VMID (default
#                          ~/.config/hoplodex-proxmox/token.env). The token
#                          needs VM.Audit, VM.PowerMgmt and VM.Console (for
#                          the passwords) on those VMs only.
#                          The secret is read here and passed to curl on its
#                          standard input, never on a command line.
#
# Run it with the VM to yourself: it takes the desktop away for minutes.
set -euo pipefail

die() {
  echo "proxmox-vm: $*" >&2
  exit 1
}
say() { echo "==> $*" >&2; }

proxmox_env="${HOPLODEX_PROXMOX_ENV:-$HOME/.config/hoplodex-proxmox/token.env}"
repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

# The Proxmox API: pve METHOD PATH [NAME=VALUE...]. Prints the response's
# `data` as JSON; fails on any other status than 200. The token is read in this
# subshell only.
pve() (
  local method=$1 path=$2
  shift 2
  [[ -r $proxmox_env ]] || die "can't read $proxmox_env (HOPLODEX_PROXMOX_ENV)"
  # shellcheck disable=SC1090
  . "$proxmox_env"
  [[ -n ${PVE_URL:-} && -n ${PVE_TOKEN_ID:-} && -n ${PVE_TOKEN_SECRET:-} ]] ||
    die "$proxmox_env must set PVE_URL, PVE_TOKEN_ID and PVE_TOKEN_SECRET"
  local data=() pair body status
  # A GET's parameters go in the query string.
  [[ $method == GET && $# -gt 0 ]] && data+=(-G)
  for pair in "$@"; do data+=(--data-urlencode "$pair"); done
  # printf is a builtin, so the secret is in no process's arguments.
  body="$(printf 'header = "Authorization: PVEAPIToken=%s=%s"\n' "$PVE_TOKEN_ID" "$PVE_TOKEN_SECRET" |
    curl -sS --config - -X "$method" ${data[@]+"${data[@]}"} -w '\n%{http_code}' "$PVE_URL/api2/json$path")" ||
    die "the Proxmox API didn't answer $method $path"
  status="${body##*$'\n'}"
  [[ $status == 200 ]] || die "Proxmox refused $method $path: HTTP $status ${body%$'\n'*}"
  printf '%s\n' "${body%$'\n'*}" | python3 -c 'import json,sys; print(json.dumps(json.load(sys.stdin)["data"]))'
)

# A variable from the Proxmox env file, other than the secret.
pve_setting() (
  # shellcheck disable=SC1090
  . "$proxmox_env"
  printf '%s' "${!1:-}"
)

# The node the VM runs on, which every per-VM path names.
vm_node() {
  pve GET /cluster/resources type=vm | python3 -c '
import json, sys
vm = [v for v in json.load(sys.stdin) if str(v.get("vmid")) == sys.argv[1]]
if not vm: sys.exit("no VM " + sys.argv[1] + " that this token can see")
print(vm[0]["node"])' "$vmid"
}

# The VM's state: stopped, running, or (for a guest in S3) suspended.
vm_state() {
  pve GET "/nodes/$node/qemu/$vmid/status/current" | python3 -c '
import json, sys
d = json.load(sys.stdin)
print("stopped" if d["status"] == "stopped" else d.get("qmpstatus", d["status"]))'
}

# Waits until the VM is in `state`, for up to `seconds`.
wait_for_state() {
  local state=$1 seconds=$2 waited=0
  until [[ "$(vm_state)" == "$state" ]]; do
    ((waited < seconds)) || die "the VM isn't $state after ${seconds}s"
    sleep 5
    waited=$((waited + 5))
  done
}

# Types keys at the VM's screen, as Proxmox's sendkey names them (a, shift-a,
# ret), one a line on standard input. The token and each key go to curl on
# its standard input only.
pve_keys() (
  # shellcheck disable=SC1090
  . "$proxmox_env"
  local key
  while IFS= read -r key; do
    printf 'header = "Authorization: PVEAPIToken=%s=%s"\ndata-urlencode = "key=%s"\n' \
      "$PVE_TOKEN_ID" "$PVE_TOKEN_SECRET" "$key" |
      curl -sSf -o /dev/null --config - -X PUT "$PVE_URL/api2/json/nodes/$node/qemu/$vmid/sendkey" ||
      die "Proxmox refused a key (sendkey needs VM.Console)"
    sleep 0.1
  done
)

# The test user's password in file $1 as sendkey's keys, one a line (a US
# keyboard layout).
password_keys() (
  local password char i
  IFS= read -r password <"$1" || [[ -n $password ]] || die "the password file is empty"
  for ((i = 0; i < ${#password}; i++)); do
    char="${password:i:1}"
    case "$char" in
      [a-z0-9]) echo "$char" ;;
      [A-Z]) echo "shift-${char,,}" ;;
      ' ') echo spc ;;
      -) echo minus ;; =) echo equal ;; '[') echo bracket_left ;; ']') echo bracket_right ;;
      '\') echo backslash ;; ';') echo semicolon ;; "'") echo apostrophe ;; '`') echo grave_accent ;;
      ,) echo comma ;; .) echo dot ;; /) echo slash ;;
      '!') echo shift-1 ;; @) echo shift-2 ;; '#') echo shift-3 ;; '$') echo shift-4 ;; %) echo shift-5 ;;
      ^) echo shift-6 ;; '&') echo shift-7 ;; '*') echo shift-8 ;; '(') echo shift-9 ;; ')') echo shift-0 ;;
      _) echo shift-minus ;; +) echo shift-equal ;; '{') echo shift-bracket_left ;; '}') echo shift-bracket_right ;;
      '|') echo shift-backslash ;; :) echo shift-semicolon ;; '"') echo shift-apostrophe ;; '~') echo shift-grave_accent ;;
      '<') echo shift-comma ;; '>') echo shift-dot ;; '?') echo shift-slash ;;
      *) die "the password has a character sendkey can't type" ;;
    esac
  done
)

start_vm() {
  say "starting the VM through Proxmox"
  pve POST "/nodes/$node/qemu/$vmid/status/start" >/dev/null
  wait_for_state running 120
}

# ---- Windows ---------------------------------------------------------------

# PowerShell over SSH, encoded, since the account's shell is cmd
# (docs/development/windows.md).
winps() {
  ssh -n -o ConnectTimeout=10 -o BatchMode=yes "$win" \
    "powershell -NoProfile -ExecutionPolicy Bypass -EncodedCommand $(printf '$ProgressPreference="SilentlyContinue"\n%s' "$1" | iconv -t UTF-16LE | base64 -w0)"
}

# Runs PowerShell in the test user's desktop session, in the checkout
# (scripts/windows/gui.ps1), printing its output; fails as it does.
wingui() {
  winps "& '$checkout\\scripts\\windows\\gui.ps1' -WorkingDirectory '$checkout' '$1'; exit \$LASTEXITCODE"
}

# The id of the test user's active console session, or nothing.
win_session() {
  winps '$ErrorActionPreference = "Continue"; quser $env:USERNAME 2>$null | Select-Object -Skip 1 | ForEach-Object { if ($_ -match "\s(\d+)\s+Active\b") { $Matches[1] } }' 2>/dev/null |
    tr -d '\r' | grep -E '^[0-9]+$' || true
}

# Waits up to 10 minutes for SSH and the test user's desktop (auto-logon).
wait_for_desktop() {
  local waited=0
  until [[ -n "$(win_session)" ]]; do
    ((waited < 600)) || die "the test user's desktop isn't back 10 minutes after the start"
    sleep 10
    waited=$((waited + 10))
  done
}

win_app_running() {
  winps 'if (Get-Process hoplodex -ErrorAction SilentlyContinue) { "yes" }' 2>/dev/null | grep -q yes
}

# Shuts the VM down from inside, as Start > Power > Shut down does: every app
# gets WM_QUERYENDSESSION, then WM_ENDSESSION. Asked from the desktop session:
# over SSH, shutdown.exe counts as a remote shutdown and is refused ("Access is
# denied", which needs SeRemoteShutdownPrivilege). gui.ps1 may lose the
# connection as the VM goes down, so only the VM's state counts.
win_shut_down() {
  say "shutting the VM down from inside"
  wingui 'shutdown /s /t 0; exit $LASTEXITCODE' || true
  wait_for_state stopped 300
}

# Signs the test user out of the desktop, as Start > Sign out does: every app
# gets WM_QUERYENDSESSION and WM_ENDSESSION with ENDSESSION_LOGOFF. Asked from
# the desktop session, which it ends, with gui.ps1's run in it.
win_sign_out() {
  [[ -n "$(win_session)" ]] || die "the test user has no desktop session to sign out of"
  say "signing the test user out"
  wingui 'shutdown /l; exit $LASTEXITCODE' || true
  local waited=0
  until winps 'exit 0' >/dev/null 2>&1 && [[ -z "$(win_session)" ]]; do
    ((waited < 120)) || die "the test user is still signed in, or the VM doesn't answer over SSH, 2 minutes after the sign-out"
    sleep 5
    waited=$((waited + 5))
  done
}

# Gets the desktop back after the sign-out: auto-logon signs the user in only
# at boot, so they are signed in at the sign-in screen as a user is, by typing
# at the VM's screen through Proxmox: Ctrl+Alt+Del (which Windows Server asks
# for) and the password, for the last user signed in.
win_sign_in() {
  say "signing the test user in at the sign-in screen"
  signed_in_once=1
  echo ctrl-alt-delete | pve_keys
  sleep 3
  password_keys "$HOPLODEX_WINDOWS_PASSWORD_FILE" | pve_keys
  echo ret | pve_keys
  wait_for_desktop
}

# The session check's run `$1` in the desktop session.
win_run() {
  wingui "\$env:HOPLODEX_E2E_SESSION_CHECK = \"$1\"; npm run test:e2e -- --spec e2e/vm/session-check.e2e.ts"
}

# Leaves no app and no sandbox behind, even after a failure; and the VM
# running, with the user signed in.
win_cleanup() {
  [[ "$(vm_state 2>/dev/null)" == stopped ]] && ( start_vm && wait_for_desktop ) || true
  winps 'Stop-Process -Name hoplodex -Force -ErrorAction SilentlyContinue; Remove-Item -Recurse -Force "$HOME\.hoplodex-session-check" -ErrorAction SilentlyContinue' >/dev/null 2>&1 || true
  # One sign-in a run: a password that was refused once would be refused again.
  # Only at a VM that answers and has no session: never typed at a desktop.
  if [[ -z ${signed_in_once:-} ]]; then
    if ! winps 'exit 0' >/dev/null 2>&1; then
      say "the VM doesn't answer over SSH: not signing in at its screen"
    elif [[ -z "$(win_session)" ]]; then
      (win_sign_in) || true
    fi
  fi
}

session_check_windows() {
  win="${HOPLODEX_WINDOWS_SSH:-}"
  [[ -n $win ]] || die "set HOPLODEX_WINDOWS_SSH to the Windows VM's test user over SSH"
  [[ -r ${HOPLODEX_WINDOWS_PASSWORD_FILE:-} ]] ||
    die "set HOPLODEX_WINDOWS_PASSWORD_FILE to a file holding the test user's password"
  checkout="${HOPLODEX_WINDOWS_CHECKOUT:-C:\\HoploDex}"
  vmid="$(pve_setting PVE_WINDOWS_VMID)"
  [[ -n $vmid ]] || die "$proxmox_env must set PVE_WINDOWS_VMID"
  node="$(vm_node)"
  [[ "$(vm_state)" == running ]] || die "VM $vmid isn't running"
  [[ -n "$(win_session)" ]] || die "the test user isn't signed in at the VM's console"
  ! win_app_running || die "HoploDex is running in the VM; quit it first"
  trap win_cleanup EXIT

  say "switching the VM's checkout to $ref"
  winps "cd '$checkout'; if (git status --porcelain) { 'the checkout has changes'; exit 1 }; git fetch -q origin; if (\$LASTEXITCODE) { exit 1 }; git switch -q --detach '$ref'; exit \$LASTEXITCODE" ||
    die "couldn't switch the VM's checkout to $ref"
  say "node_modules and the frontend's build"
  wingui '$lock = (Get-FileHash package-lock.json).Hash; if ((Get-Content node_modules\.hoplodex-lock -ErrorAction SilentlyContinue) -ne $lock) { npm ci --no-fund --no-audit; if ($LASTEXITCODE) { exit 1 }; Set-Content node_modules\.hoplodex-lock $lock }; npm run build' ||
    die "the build failed"

  local event
  for event in shutdown logout; do
    say "a real ${event/logout/sign-out}: leaving unsaved input in the app"
    win_run "$event" || die "the $event run failed"
    win_app_running || die "the app didn't outlive the $event run"
    if [[ $event == shutdown ]]; then
      win_shut_down
      start_vm
      wait_for_desktop
    else
      win_sign_out
      ! win_app_running || die "the app is still running after the sign-out"
      win_sign_in
    fi
    say "what the app kept at the ${event/logout/sign-out}"
    win_run "after-$event" || die "the after-$event run failed"
  done
  say "the session check passed"
}

# ---- Linux -----------------------------------------------------------------

linssh() {
  ssh -o ConnectTimeout=10 -o BatchMode=yes -o ControlPath=none "$lin" "$@"
}

# The test user's local desktop session (GNOME, auto-login), or nothing.
lin_session() {
  linssh -n 'for s in $(loginctl list-sessions --no-legend | awk "{print \$1}"); do
    p="$(loginctl show-session "$s" --property=Name --property=Type --property=Remote)"
    case "$p" in *"Name=$(id -un)"*) ;; *) continue ;; esac
    case "$p" in *Type=wayland* | *Type=x11*) ;; *) continue ;; esac
    case "$p" in *Remote=no*) echo "$s" ;; esac
  done' 2>/dev/null | head -1 || true
}

# Waits up to `seconds` (default 10 minutes) for the test user's desktop: a
# graphical session and, in their systemd manager, GNOME's session target and
# the DISPLAY the app opens (logind lists the session before GTK can start).
wait_for_linux_desktop() {
  local seconds=${1:-600} waited=0
  until [[ -n "$(lin_session)" ]] && linssh -n 'systemctl --user is-active -q graphical-session.target &&
    systemctl --user show-environment | grep -q "^DISPLAY="' 2>/dev/null; do
    ((waited < seconds)) || die "the test user's desktop isn't back ${seconds}s after the start or sign-in"
    sleep 5
    waited=$((waited + 5))
  done
}

lin_app_running() {
  linssh -n 'pgrep -u "$(id -u)" -x hoplodex' >/dev/null 2>&1
}

# Runs a command in the test user's systemd manager, which has the desktop's
# environment and which logind lets power the VM off while the desktop is up
# (a plain SSH session isn't).
lin_user_run() {
  linssh -n "systemd-run --user --wait --pipe --quiet $1"
}

# The session check's run `$1`, with the app on the user's desktop (its
# Xwayland) and in a scope of its own, as an app GNOME starts is, so it can
# outlive the run. A blank or locked screen gives the page no frames, so a key
# (Shift) wakes it first, the screen GNOME locked as it blanked an idle VM is
# unlocked as at the run's own unlock, and the run holds off GNOME's idle
# blanking, as a user at the VM would.
lin_run() {
  local session waited=0
  echo shift | pve_keys
  session="$(lin_session)"
  [[ -n $session ]] || die "the test user has no desktop session to run in"
  until [[ "$(linssh -n "loginctl show-session $session --property=LockedHint --value")" == no ]]; do
    ((waited < 30)) || die "the screen is still locked 30 seconds before the $1 run"
    linssh -n "loginctl unlock-session $session" >/dev/null 2>&1 || true
    sleep 2
    waited=$((waited + 2))
  done
  linssh -n "set -e
cd ~/HoploDex
eval \"\$(systemctl --user show-environment | grep -E '^(DISPLAY|XAUTHORITY|WAYLAND_DISPLAY|XDG_SESSION_TYPE|XDG_CURRENT_DESKTOP)=' | sed 's/^/export /')\"
export PATH=\"\$HOME/.local/node/bin:\$PATH\" npm_config_cache=\"\$HOME/HoploDex/.npm-cache\" HOPLODEX_E2E_PREBUILT=1 HOPLODEX_E2E_SESSION_CHECK=$1
systemd-run --user --scope --quiet --unit=app-hoplodex-session-check-$1-\$\$ \\
  gnome-session-inhibit --inhibit idle --reason 'HoploDex session check' npm run test:e2e -- --spec e2e/vm/session-check.e2e.ts"
}

# This checkout, built in the dev container (the E2E binary, the seed and the
# frontend), copied into ~/HoploDex in the VM, with Node in the user's home
# and node_modules installed there.
lin_install() {
  say "building this checkout in the dev container"
  local in=() build tmp tarball
  command -v podman >/dev/null && in=("$repo/scripts/dev-container.sh")
  # A first run builds the image, whose output must not reach the copy below.
  [[ ${#in[@]} -eq 0 ]] || "${in[@]}" true >&2
  build='npm ci --no-fund --no-audit >&2 && npm run build >&2 &&
    cargo build --profile e2e --features custom-protocol,e2e --manifest-path src-tauri/Cargo.toml --bin hoplodex --example human_seed >&2 &&
    tar -c --exclude=./node_modules --exclude=./.git --exclude=./src-tauri/target . \
      src-tauri/target/e2e/hoplodex src-tauri/target/e2e/examples/human_seed'
  say "copying it into ~/HoploDex in the VM"
  (cd "$repo" && "${in[@]}" bash -c "$build") | linssh 'mkdir ~/HoploDex && tar -x -C ~/HoploDex' ||
    die "building or copying the checkout failed"
  say "Node in the test user's home"
  tmp="$(mktemp -d)"
  # shellcheck source=scripts/node-in-home.sh
  . "$repo/scripts/node-in-home.sh"
  tarball="$(download_node "$(sed -n 's/^ARG NODE_VERSION=//p' "$repo/Dockerfile")" linux-x64 "$tmp")" || {
    rm -rf "$tmp"
    die "downloading Node failed"
  }
  linssh "$(cat "$repo/scripts/node-in-home.sh"); unpack_node_in_home" <"$tarball" || die "unpacking Node failed"
  rm -rf "$tmp"
  linssh -n 'cd ~/HoploDex && PATH="$HOME/.local/node/bin:$PATH" npm_config_cache="$HOME/HoploDex/.npm-cache" npm ci --no-fund --no-audit' >&2 ||
    die "npm ci in the VM failed"
}

# Powers the VM off from inside, as the desktop's Power Off does: logind's
# PrepareForShutdown, then every process is stopped.
lin_power_off() {
  say "powering the VM off from inside"
  lin_user_run 'systemctl poweroff' || true
  wait_for_state stopped 300
}

# Sleeps the VM for real (the run asks logind to suspend once it is editing),
# wakes it through Proxmox once the guest is in S3, and unlocks the screen
# GNOME locked as it slept, which the run waits for before it checks the app. If it isn't back 5 minutes after the resume, it is
# reset, as the owner allows, and the check fails with what was seen.
lin_sleep() {
  local run waited=0
  lin_run sleep &
  run=$!
  until [[ "$(vm_state)" == suspended ]]; do
    if ((waited >= 300)) || ! kill -0 "$run" 2>/dev/null; then
      wait "$run" || true
      die "the VM didn't go to sleep (Proxmox says $(vm_state))"
    fi
    sleep 5
    waited=$((waited + 5))
  done
  say "the VM is asleep; waking it through Proxmox"
  sleep 10
  pve POST "/nodes/$node/qemu/$vmid/status/resume" >/dev/null
  waited=0
  until linssh -n true 2>/dev/null; do
    if ((waited >= 300)); then
      say "the VM is $(vm_state) and unreachable 5 minutes after the resume; resetting it"
      [[ "$(vm_state)" != suspended ]] || pve POST "/nodes/$node/qemu/$vmid/status/resume" >/dev/null || true
      pve POST "/nodes/$node/qemu/$vmid/status/reset" >/dev/null
      wait_for_linux_desktop
      die "the VM hung after a real resume and was reset"
    fi
    sleep 10
    waited=$((waited + 10))
  done
  lin_unlock
  wait "$run" || die "the sleep run failed"
}

# Unlocks the screen GNOME locked, as its lock screen does with the password:
# logind's Unlock, once GNOME says it is locked (up to a minute after the
# resume).
lin_unlock() {
  local session waited=0
  session="$(lin_session)"
  [[ -n $session ]] || die "the test user has no desktop session to unlock"
  until [[ "$(linssh -n "loginctl show-session $session --property=LockedHint --value")" == yes ]]; do
    ((waited < 60)) || break
    sleep 2
    waited=$((waited + 2))
  done
  linssh -n "loginctl unlock-session $session" || die "couldn't unlock the screen"
}

# Logs the test user out, as the desktop's Log Out does, then leaves the VM
# alone for a minute, with no SSH session of this script's in it, so that the
# user's last session ends as it does for a user and their systemd manager
# stops.
lin_log_out() {
  say "logging the test user out"
  lin_user_run 'gnome-session-quit --logout --no-prompt' || true
  sleep 60
  linssh -n true >/dev/null 2>&1 || die "the VM doesn't answer over SSH a minute after the log out"
  [[ -z "$(lin_session)" ]] || die "the test user is still logged in a minute after the log out"
}

# Gets the desktop back after the log out: GDM logs the user in automatically
# only at boot, so they are logged in at its login screen as a user is, by
# typing at the VM's screen through Proxmox.
lin_log_in_at_gdm() {
  say "logging the test user in at GDM's login screen"
  signed_in_once=1
  # A key wakes the screen GDM may have blanked; then the user list's first
  # row (the test user) and, once its password box is up, the password.
  echo shift | pve_keys
  sleep 2
  echo ret | pve_keys
  sleep 5
  password_keys "$HOPLODEX_LINUX_PASSWORD_FILE" | pve_keys
  echo ret | pve_keys
  wait_for_linux_desktop 120
}

# Leaves no app, sandbox, checkout or Node behind, even after a failure; the
# screen unlocked; and the VM running, with the user logged in.
lin_cleanup() {
  [[ "$(vm_state 2>/dev/null)" == stopped ]] && ( start_vm && wait_for_linux_desktop ) || true
  # One sign-in a run: a password that was refused once would be refused again.
  # Only at a VM that answers and has no session: never typed at a desktop.
  if [[ -z ${signed_in_once:-} ]]; then
    if ! linssh -n true >/dev/null 2>&1; then
      say "the VM doesn't answer over SSH: not logging in at its screen"
    elif [[ -z "$(lin_session)" ]]; then
      (lin_log_in_at_gdm) || true
    fi
  fi
  local session
  session="$(lin_session)"
  [[ -z $session ]] || linssh -n "loginctl unlock-session $session" >/dev/null 2>&1 || true
  linssh -n 'pkill -u "$(id -u)" -x hoplodex; rm -rf ~/HoploDex ~/.hoplodex-session-check ~/.local/node; rmdir ~/.local 2>/dev/null; true' >/dev/null 2>&1 || true
}

session_check_linux() {
  lin="${HOPLODEX_LINUX_SSH:-}"
  [[ -n $lin ]] || die "set HOPLODEX_LINUX_SSH to the Linux VM's test user over SSH"
  [[ -r ${HOPLODEX_LINUX_PASSWORD_FILE:-} ]] ||
    die "set HOPLODEX_LINUX_PASSWORD_FILE to a file holding the test user's password"
  vmid="$(pve_setting PVE_LINUX_VMID)"
  [[ -n $vmid ]] || die "$proxmox_env must set PVE_LINUX_VMID"
  node="$(vm_node)"
  [[ "$(vm_state)" == running ]] || die "VM $vmid isn't running"
  [[ -n "$(lin_session)" ]] || die "the test user isn't logged in at the VM's desktop"
  ! lin_app_running || die "HoploDex is running in the VM; quit it first"
  linssh -n '[ ! -e ~/HoploDex ] && [ ! -e ~/.local/node ]' ||
    die "~/HoploDex or ~/.local/node is already in the VM; this check puts its own there and removes it"
  trap lin_cleanup EXIT
  lin_install

  local event
  for event in lock sleep shutdown logout; do
    say "a real ${event/logout/log out}: leaving unsaved input in the app"
    case $event in
      # The run unlocks the screen itself, through logind, and checks the app.
      lock) lin_run lock || die "the lock run failed" ;;
      sleep) lin_sleep ;;
      shutdown)
        lin_run shutdown || die "the shutdown run failed"
        lin_app_running || die "the app didn't outlive the shutdown run"
        lin_power_off
        start_vm
        wait_for_linux_desktop
        ;;
      logout)
        lin_run logout || die "the logout run failed"
        lin_app_running || die "the app didn't outlive the log out run"
        lin_log_out
        ! lin_app_running || die "the app is still running after the log out"
        lin_log_in_at_gdm
        ;;
    esac
    if [[ $event == shutdown || $event == logout ]]; then
      say "what the app kept at the ${event/logout/log out}"
      lin_run "after-$event" || die "the after-$event run failed"
    fi
  done
  say "the session check passed"
}

[[ $# -ge 2 && $1 == session-check ]] || { sed -n '2,19p' "$0" >&2; exit 2; }
target=$2
shift 2
ref=origin/main
while [[ $# -gt 0 ]]; do
  case "$1" in
    --ref) ref="${2:?--ref needs a ref}"; shift 2 ;;
    *) die "unknown option $1" ;;
  esac
done
case "$target" in
  windows) session_check_windows ;;
  linux)
    [[ $ref == origin/main ]] || die "--ref is for windows; linux copies this checkout"
    session_check_linux
    ;;
  *) die "session-check takes windows or linux" ;;
esac

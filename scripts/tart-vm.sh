#!/usr/bin/env bash
# Sets up a macOS VM with tart (https://tart.run) for running HoploDex's tests
# as a standard (non-admin) user, and runs them there. See "macOS in a VM" in
# docs/development/macos.md; the first run's findings are on #28.
#
#   scripts/tart-vm.sh setup        clone the VM, create the test user, install
#                                   the toolchain in its home, log it in
#   scripts/tart-vm.sh start [--tall] [--vnc]
#                                   start the VM (with its window) and wait for
#                                   SSH; --tall gives it the 1920x4200 screen
#                                   the screenshot walk needs (see below);
#                                   --vnc runs it with tart's VNC server
#                                   instead of its window, as session-check
#                                   needs (see below)
#   scripts/tart-vm.sh stop         shut it down (from inside, as admin)
#   scripts/tart-vm.sh sync         copy this checkout in (~/HoploDex, no .git)
#   scripts/tart-vm.sh test         sync, then lint, unit and Rust tests over SSH,
#                                   and the E2E suite in the user's desktop
#   scripts/tart-vm.sh ssh [CMD]    a shell, or CMD, as the test user in ~/HoploDex
#   scripts/tart-vm.sh gui CMD      run CMD in the test user's desktop session
#                                   (through Terminal), print its output, and
#                                   exit with its status
#   scripts/tart-vm.sh fetch PATH   copy PATH (relative to the checkout) back
#                                   from the VM, e.g. e2e/screenshots-out
#   scripts/tart-vm.sh session-check
#                                   before a release, in a VM started with
#                                   --vnc: sync, then a real screen lock and a
#                                   real log out against the running app,
#                                   typing the test user's password over VNC to
#                                   unlock and log back in after each
#                                   (docs/development/macos.md)
#
# The VM comes from a Cirrus Labs image with Xcode, whose `admin` user (password
# `admin`, passwordless sudo) is used only to shut the VM down and, during
# setup, to grow the guest's APFS container over the disk, create the test
# user, set its DNS servers, turn off sleep, skip the user's Setup Assistant,
# log it in automatically at boot, turn off macOS's "bypass the private window picker"
# question and, where SIP is off, give Terminal and SSH sessions Accessibility
# and Screen Recording, and Terminal Automation of loginwindow, for
# session-check's log out. Everything else runs as the test user, with the
# toolchain (rustup, cargo-nextest, cargo-deny, Node and npm at the
# Dockerfile's versions) in its home, not Homebrew, which belongs to `admin` on
# the image.
#
# A GUI app started over SSH lands in launchd's Background session and never
# gets a window, so `gui` and the E2E step of `test` start their command
# through Terminal in the logged-in desktop and follow its log over SSH.
# Interrupting them here leaves the command running in the VM.
#
# setup is safe to run again: each step checks what is already done.
#
# Environment:
#   HOPLODEX_VM            VM name (default hoplodex-macos)
#   HOPLODEX_VM_IMAGE      image to clone (default
#                          ghcr.io/cirruslabs/macos-tahoe-xcode:latest)
#   HOPLODEX_VM_USER       the test user (default hoplotest)
#   HOPLODEX_VM_KEY        SSH private key for it (default
#                          ~/.ssh/hoplodex_tart, created if missing)
#   HOPLODEX_VM_CPUS       CPUs (default 4)
#   HOPLODEX_VM_MEMORY     memory in MB (default 8192)
#   HOPLODEX_VM_DISK       disk size in GB (default 200). tart only grows a
#                          disk, so setup refuses a size below the one the VM
#                          has, which for a new clone is the image's (140 GB
#                          for the default image); left unset, a VM with a
#                          bigger disk keeps it. A running VM isn't resized
#   HOPLODEX_VM_DISPLAY    the VM's screen, for manual testing and the tests
#                          (default 1920x1080px)
#   HOPLODEX_VM_PASSWORD   the test user's password, for a user that already
#                          exists (default: generated for a new one)
#   HOPLODEX_VM_ADMIN_PASSWORD
#                          the image's admin password (default admin)
#
# The screen: tart sets it only while the VM is stopped, so start shuts a
# running VM down and starts it again when it has the other size. The usual
# one is a desktop to use by hand; the screenshot walk's full-page shots need
# --tall, since macOS keeps a window within the screen and they grow to 4000
# px, as Linux's Xvfb screen is (e2e/support/display.ts). That one is too tall
# for tart's window to show at a usable scale, so start without --tall again
# when the walk is done.
#
# VNC: start --vnc runs the VM with Virtualization.framework's own VNC server
# (tart's --vnc-experimental) and no window; its address, with a password
# tart makes up for each run, is in run.log in the state directory, for
# Screen Sharing by hand. Its keys arrive as the VM's keyboard, so
# session-check types the test user's password at the lock screen and the
# login window with it (scripts/macos/vnc-keys.swift, built here with
# swiftc from Xcode's command line tools).
#
# The network: the VM runs only on softnet's (tart's --net-softnet), which
# lets it reach the internet but not the local network, and nothing it starts,
# multicast included, reaches the Mac (--net-softnet-block); SSH and VNC from
# the Mac still work. So setup points its DNS at Quad9 instead of the Mac.
# start refuses when softnet can't start as root without a password. The Mac
# needs, once, a sudoers rule for its account naming softnet's Cellar path
# (start's refusal prints it), which every Homebrew upgrade of softnet
# changes; see "The VM's network" in docs/development/macos.md.
#
# The test user's password is kept, with the VM's SSH host keys and the logs,
# in ${XDG_STATE_HOME:-~/.local/state}/hoplodex-tart/<vm>/.
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
vm="${HOPLODEX_VM:-hoplodex-macos}"
image="${HOPLODEX_VM_IMAGE:-ghcr.io/cirruslabs/macos-tahoe-xcode:latest}"
user="${HOPLODEX_VM_USER:-hoplotest}"
key="${HOPLODEX_VM_KEY:-$HOME/.ssh/hoplodex_tart}"
cpus="${HOPLODEX_VM_CPUS:-4}"
memory="${HOPLODEX_VM_MEMORY:-8192}"
disk="${HOPLODEX_VM_DISK:-200}"
# px, not pt: on a Retina host pt gives the VM a 2x framebuffer. Either needs
# room for the E2E window (1200x800): with tart's default 1024x768 the
# screenshot walk's resizeWindow times out.
display="${HOPLODEX_VM_DISPLAY:-1920x1080px}"
tall_display=1920x4200px
admin_password="${HOPLODEX_VM_ADMIN_PASSWORD:-admin}"
state="${XDG_STATE_HOME:-$HOME/.local/state}/hoplodex-tart/$vm"
checkout=HoploDex # in the test user's home

die() { echo "tart-vm: $*" >&2; exit 1; }
say() { echo "==> $*" >&2; }

usage() { sed -n '2,/^set -euo/p' "$0" | sed '$d' | sed 's/^# \{0,1\}//' >&2; exit "${1:-0}"; }

command -v tart >/dev/null || die "tart isn't installed (brew install cirruslabs/cli/tart)"
[[ "$(uname -s)" == Darwin ]] || die "tart runs macOS VMs on a Mac only"

# The Dockerfile's versions, so the VM builds with what the container does.
dockerfile_arg() {
  sed -n "s/^ARG $1=//p" "$repo/Dockerfile" | head -1
}

vm_state() {
  tart list --format json 2>/dev/null |
    python3 -c 'import json,sys; vm=sys.argv[1]; print(next((v["State"] for v in json.load(sys.stdin) if v["Source"]=="local" and v["Name"]==vm), "missing"))' "$vm"
}

vm_ip() { tart ip "$vm" --wait 180; }

ssh_opts() {
  echo -o UserKnownHostsFile="$state/known_hosts" -o StrictHostKeyChecking=accept-new \
    -o ConnectTimeout=5 -o ServerAliveInterval=30 -o LogLevel=ERROR
}

# SSH as the test user, by key.
user_ssh() {
  # shellcheck disable=SC2046
  ssh $(ssh_opts) -i "$key" -o IdentitiesOnly=yes -o BatchMode=yes "$@"
}

# SSH as the image's admin, by password, which ssh reads from SSH_ASKPASS.
admin_ssh() {
  local askpass="$state/askpass"
  printf '#!/bin/sh\nprintf "%%s\\n" %q\n' "$admin_password" > "$askpass"
  chmod 700 "$askpass"
  # shellcheck disable=SC2046
  SSH_ASKPASS="$askpass" SSH_ASKPASS_REQUIRE=force \
    ssh $(ssh_opts) -o PubkeyAuthentication=no \
    -o PreferredAuthentications=password,keyboard-interactive "$@"
}

wait_for_ssh() { # $1: user_ssh or admin_ssh, $2: login
  local ip i
  for i in $(seq 1 60); do
    # Asked each time: softnet gives the VM a new subnet at every start, and
    # until its lease comes tart ip answers with the last run's address.
    ip="$(vm_ip)"
    if "$1" "$2@$ip" true 2>/dev/null; then return 0; fi
    sleep 5
  done
  die "no SSH answer from $2@$ip after 5 minutes"
}

# How the running VM shows its screen: vnc if tart gave a VNC address when it
# started it, else its window. From run.log, which every start rewrites, so a
# VM started by another copy of this script (one without --vnc) isn't taken
# for one with VNC.
vm_mode() {
  if grep -q 'VNC server is running at' "$state/run.log" 2>/dev/null; then echo vnc; else echo window; fi
}

# softnet, which tart's --net-softnet runs, needs root to start; the setup
# chosen for it is a sudoers rule naming its Cellar path, which every Homebrew
# upgrade of softnet changes. Refuse to start rather than run the VM on the
# shared network, where it can reach the host and the local network.
need_softnet() {
  local bin real
  bin="$(command -v softnet)" || die "softnet isn't installed (brew install cirruslabs/cli/softnet); $vm runs only isolated (--net-softnet)"
  real="$(realpath "$bin")"
  # A root-owned SUID binary needs no sudo.
  [[ -u "$real" && "$(stat -f %u "$real")" == 0 ]] && return 0
  sudo -n -l "$bin" --help >/dev/null 2>&1 && return 0
  die "$vm runs only isolated from the local network (tart --net-softnet), and softnet can't start as root without a password.
  Installed: $(softnet --version 2>/dev/null | head -1) at $real
  A Homebrew upgrade of softnet changes that path: check whether softnet's version changed
  and, if so, edit the sudoers file to name the new one. As an admin, run
    sudo visudo -f /etc/sudoers.d/tart-softnet
  and make its one line:
    $(id -un) ALL=(root) NOPASSWD: SETENV: $bin, $real"
}

# Starts the VM with the screen $1 (default $display), with tart's VNC
# server instead of its window if $2 is vnc, always on softnet's isolated
# network with the Mac blocked. A running VM with a different screen or way to
# see it, or one this script didn't record, or didn't start that way, is shut
# down first.
start_vm() {
  local want="${1:-$display}" mode="${2:-window}"
  mkdir -p "$state"
  case "$(vm_state)" in
    missing) die "no VM named $vm; run: $0 setup" ;;
    running)
      [[ "$(cat "$state/display" 2>/dev/null)" == "$want" &&
        "$(vm_mode)" == "$mode" &&
        "$(cat "$state/network" 2>/dev/null)" == softnet-host-blocked ]] && return 0
      ;;
  esac
  need_softnet
  if [[ "$(vm_state)" == running ]]; then
    say "restarting $vm with a $want screen, its $mode and softnet"
    stop_vm
  fi
  # Refit off, or tart reshapes the screen to its window, whose frame it
  # remembers from earlier runs. In the same call: tart set clears a refit
  # setting it isn't given.
  tart set "$vm" --display "$want" --no-display-refit
  echo "$want" > "$state/display"
  echo softnet-host-blocked > "$state/network"
  say "starting $vm (log: $state/run.log)"
  # "out" blocks only what the VM starts (a bare @host would drop its SSH
  # replies too). @host alone lets multicast (Bonjour) through.
  local net=(--net-softnet '--net-softnet-block=out @host,out 224.0.0.0/4')
  if [[ $mode == vnc ]]; then
    nohup tart run "$vm" "${net[@]}" --vnc-experimental --no-graphics > "$state/run.log" 2>&1 &
  else
    nohup tart run "$vm" "${net[@]}" > "$state/run.log" 2>&1 &
  fi
}

# tart stop cuts a macOS guest's power at once, so whatever the guest hasn't
# written to disk yet is lost, such as the files setup writes just before it
# restarts the VM. So shut the guest down from inside, as admin, and fall back
# to tart stop only if that doesn't finish.
stop_vm() {
  [[ "$(vm_state)" == running ]] || return 0
  say "shutting $vm down"
  mkdir -p "$state"
  local ip i
  if ip="$(tart ip "$vm" 2>/dev/null)"; then
    # The connection may drop before ssh sees the command's status.
    admin_ssh "admin@$ip" 'sudo -n shutdown -h now' >/dev/null 2>&1 || true
    for i in $(seq 1 60); do
      [[ "$(vm_state)" == running ]] || return 0
      sleep 2
    done
  fi
  say "$vm didn't shut down; stopping it"
  tart stop "$vm" --timeout 30
}

# Whether the test user has a desktop session (logged in at the VM's screen).
has_desktop() {
  user_ssh "$user@$(vm_ip)" 'launchctl print "gui/$(id -u)" >/dev/null 2>&1'
}

need_desktop() {
  has_desktop || die "$user isn't logged in at the VM's desktop; log in as $user in the VM's window and leave it there"
}

# Whether the test user's screen is locked.
screen_locked() {
  user_ssh "$user@$(vm_ip)" 'ioreg -n Root -d1 | grep -q "\"CGSSessionScreenIsLocked\"=Yes"'
}

# Connects vnc-keys to tart's VNC server on fd 3, for type_password to type
# into: before a screen lock, since a new connection to a locked screen
# sometimes stops the VM. tart's password goes to it on stdin.
vnc_connected=0
connect_vnc() {
  [[ "$(vm_state)" == running && "$(vm_mode)" == vnc ]] ||
    die "$vm isn't running with VNC; start it with: $0 start --vnc"
  local url port vnc_password client="$state/vnc-keys"
  url="$(grep -o 'vnc://[^ ]*' "$state/run.log" | tail -1)" || die "no VNC address in $state/run.log"
  port="${url##*:}"
  vnc_password="${url#vnc://:}"
  vnc_password="${vnc_password%@*}"
  if [[ ! -x "$client" || "$repo/scripts/macos/vnc-keys.swift" -nt "$client" ]]; then
    swiftc -O -o "$client" "$repo/scripts/macos/vnc-keys.swift" ||
      die "can't build the VNC client (it needs Xcode's command line tools: xcode-select --install)"
  fi
  exec 3> >("$client" "$port")
  printf '%s\n' "$vnc_password" >&3
  vnc_connected=1
}

# Types the test user's password and Return into the VM over VNC, at the lock
# screen or the login window, on the connection connect_vnc made (or a new
# one). The password goes from its file to vnc-keys's stdin, never on a
# command line.
type_password() {
  [[ $vnc_connected -eq 1 ]] || connect_vnc
  { tr -d '\n' < "$state/password"; printf '\n'; } >&3
}

# Ends vnc-keys's connection.
close_vnc() {
  [[ $vnc_connected -eq 1 ]] || return 0
  exec 3>&-
  vnc_connected=0
}

# Gets the test user's desktop back after a real screen lock or log out by
# typing its password at the lock screen or the login window over VNC, unless
# it is there and unlocked. Typed just as the screen locks, the password is
# sometimes lost, so it waits a moment first and tries three times.
recover_desktop() {
  if has_desktop && ! screen_locked; then
    close_vnc
    return 0
  fi
  sleep 3
  local attempt i
  for attempt in 1 2 3; do
    say "typing $user's password into $vm over VNC"
    type_password
    for i in $(seq 1 7); do
      if has_desktop && ! screen_locked; then
        close_vnc
        # Terminal, which gui starts through, comes back a moment after.
        sleep 5
        return 0
      fi
      sleep 3
    done
  done
  close_vnc
  die "$user's desktop didn't come back after its password was typed over VNC"
}

# Automation (Apple Events) for Terminal, to loginwindow alone, so that
# session-check can log the test user out for real (real_input.swift's
# logout). Unlike Accessibility it lives in the user's own TCC.db, which
# exists from the user's first login, and it too can only be written with SIP
# off. tccd keeps what it read, so it is restarted.
grant_logout_automation() {
  {
    printf 'user=%q\n' "$user"
    cat <<'ADMIN'
set -euo pipefail
if ! csrutil status | grep -q disabled; then
  echo "SIP is on: Terminal can't be given Automation of loginwindow, so session-check can't log $user out" >&2
  exit 0
fi
db="/Users/$user/Library/Application Support/com.apple.TCC/TCC.db"
[ -f "$db" ] || { echo "$user has no TCC.db yet; run setup again once it has logged in" >&2; exit 0; }
sqlite3 "$db" "INSERT OR REPLACE INTO access
  (service, client, client_type, auth_value, auth_reason, auth_version,
   indirect_object_identifier_type, indirect_object_identifier, flags, last_modified)
  VALUES ('kTCCServiceAppleEvents', 'com.apple.Terminal', 0, 2, 4, 1,
   0, 'com.apple.loginwindow', 0, $(date +%s));"
killall tccd 2>/dev/null || true
ADMIN
  } | admin_ssh "admin@$(vm_ip)" 'sudo -n bash -s' >&2 || die "granting Terminal Automation of loginwindow failed"
}

# The VM's disk size in GB, as tart reports it.
vm_disk() {
  tart get "$vm" --format json | python3 -c 'import json,sys; print(json.load(sys.stdin)["Disk"])'
}

# tart can only grow a disk (GB). A VM already bigger than the default keeps
# its size.
grow_disk() {
  [[ "$disk" =~ ^[1-9][0-9]*$ ]] || die "HOPLODEX_VM_DISK must be a whole number of GB, not '$disk'"
  local have
  have="$(vm_disk)"
  if ((disk > have)); then
    tart set "$vm" --disk-size "$disk"
  elif ((disk < have)) && [[ -n "${HOPLODEX_VM_DISK:-}" ]]; then
    die "HOPLODEX_VM_DISK=$disk is below $vm's $have GB disk (for a new clone, the base image's size);" \
      "tart can only grow a disk, so use $have or more"
  fi
}

cmd_setup() {
  mkdir -p "$state"
  chmod 700 "$state"

  if [[ "$(vm_state)" == missing ]]; then
    say "cloning $image as $vm"
    tart clone "$image" "$vm"
    rm -f "$state/known_hosts"
  fi
  if [[ "$(vm_state)" != running ]]; then
    tart set "$vm" --cpu "$cpus" --memory "$memory"
    grow_disk
  fi

  if [[ ! -f "$key" ]]; then
    say "creating SSH key $key"
    mkdir -p "$(dirname "$key")"
    ssh-keygen -q -t ed25519 -N '' -C "hoplodex-tart" -f "$key"
  fi
  if [[ -n "${HOPLODEX_VM_PASSWORD:-}" ]]; then
    (umask 077; printf '%s' "$HOPLODEX_VM_PASSWORD" > "$state/password")
  elif [[ ! -f "$state/password" ]]; then
    (umask 077; openssl rand -hex 12 > "$state/password")
  fi

  # A running VM keeps its window or VNC: setup needs neither.
  local mode=window
  [[ "$(vm_state)" == running ]] && mode="$(vm_mode)"
  start_vm "" "$mode"
  local ip disk_gb
  disk_gb="$(vm_disk)"
  say "waiting for SSH"
  wait_for_ssh admin_ssh admin
  ip="$(vm_ip)"

  say "configuring the VM as admin: user $user, DNS, sleep, Setup Assistant, auto-login"
  {
    printf 'user=%q password=%q pubkey=%q disk_gb=%q\n' \
      "$user" "$(cat "$state/password")" "$(cat "$key.pub")" "$disk_gb"
    cat <<'ADMIN'
set -euo pipefail
home="/Users/$user"

# tart set --disk-size only grows the disk: move the partition map's end out to
# it, then grow the boot volume's APFS container into the new space.
store="$(diskutil info -plist / | plutil -extract APFSPhysicalStores.0.APFSPhysicalStore raw -)"
echo y | diskutil repairDisk "${store%s*}" >/dev/null
if ! out="$(diskutil apfs resizeContainer "$store" 0 </dev/null 2>&1)"; then
  # -69743: the container already fills the disk, as when setup runs again.
  [[ "$out" == *-69743* ]] || { printf '%s\n' "$out" >&2; exit 1; }
fi
# Up to 10 GB of the disk may lie outside the container, for the other
# partitions (ISC, about 0.5 GB, and Recovery, about 5 GB).
size="$(diskutil info -plist / </dev/null | plutil -extract APFSContainerSize raw -)"
if ((size < (disk_gb - 10) * 1000000000)); then
  echo "the guest's APFS container is only $((size / 1000000000)) GB of the VM's $disk_gb GB disk;" \
    "it didn't grow into the rest" >&2
  exit 1
fi

if ! id "$user" >/dev/null 2>&1; then
  # A standard user: no -admin.
  sysadminctl -addUser "$user" -fullName "HoploDex tests" -password "$password" \
    -home "$home" -shell /bin/zsh 2>&1 | grep -v '^$' || true
  id "$user" >/dev/null 2>&1 || { echo "creating $user failed" >&2; exit 1; }
  createhomedir -c -u "$user" >/dev/null
fi
if dseditgroup -o checkmember -m "$user" admin >/dev/null 2>&1; then
  echo "$user is an administrator; the tests are meant to run as a standard user" >&2
  exit 1
fi

# Remote Login, if it's limited to a list of users.
if dscl . -read /Groups/com.apple.access_ssh >/dev/null 2>&1; then
  dseditgroup -o edit -a "$user" -t user com.apple.access_ssh
fi
install -d -m 700 -o "$user" -g staff "$home/.ssh"
touch "$home/.ssh/authorized_keys"
grep -qxF "$pubkey" "$home/.ssh/authorized_keys" || printf '%s\n' "$pubkey" >> "$home/.ssh/authorized_keys"
chown "$user":staff "$home/.ssh/authorized_keys"
chmod 600 "$home/.ssh/authorized_keys"

# Quad9 for DNS: DHCP names the Mac, which the VM can't reach.
networksetup -setdnsservers Ethernet 9.9.9.9 149.112.112.112

# No sleep: a sleeping or locked screen gives WKWebView no animation frames,
# and every E2E step times out.
pmset -a sleep 0 displaysleep 0 disksleep 0 >/dev/null

# The user's Setup Assistant, which would otherwise greet its first login.
version="$(sw_vers -productVersion)"
build="$(sw_vers -buildVersion)"
sa() { sudo -u "$user" defaults write com.apple.SetupAssistant "$@"; }
for pane in DidSeeAccessibility DidSeeActivationLock DidSeeAppearanceSetup \
  DidSeeApplePaySetup DidSeeAvatarSetup DidSeeCloudSetup DidSeeiCloudLoginForStorageServices \
  DidSeeIntelligence DidSeeLockdownMode DidSeePrivacy DidSeeScreenTime DidSeeSiriSetup \
  DidSeeSyncSetup DidSeeSyncSetup2 DidSeeTermsOfService DidSeeTouchIDSetup \
  DidSeeTrueTonePrivacy DidSeeWalletSetup SkipFirstLoginOptimization; do
  sa "$pane" -bool true
done
for seen in LastSeenCloudProductVersion LastSeenDiagnosticsProductVersion \
  LastSeenSiriProductVersion LastSeenIntelligenceProductVersion \
  LastSeenAgeRangeSelectionProductVersion LastPreLoginTasksPerformedVersion; do
  sa "$seen" -string "$version"
done
sa LastSeenBuddyBuildVersion -string "$build"
sa LastPreLoginTasksPerformedBuild -string "$build"
sa LastPrivacyBundleVersion -string 9999

# Log the user in at boot, so the VM comes up at its desktop. That needs the
# user's password, which for a user made before is the one it was given then.
if ! dscl /Local/Default -authonly "$user" "$password" >/dev/null 2>&1; then
  echo "$user's password isn't the one in the state directory, so it isn't logged in at boot;" \
    "put its password there (or in HOPLODEX_VM_PASSWORD) and run setup again" >&2
else
  # sysadminctl -autologin set names the user but fails to store the password
  # here (SACSetAutoLoginPassword error:22), so write /etc/kcpassword as it
  # would: the password and a NUL, padded to 12 bytes, XORed with Apple's key.
  perl -e 'my @k = (0x7D, 0x89, 0x52, 0x23, 0xD2, 0xBC, 0xDD, 0xEA, 0xA3, 0xB9, 0x1F);
    my $p = shift . "\0"; $p .= "\0" while length($p) % 12;
    print join "", map { chr(ord(substr($p, $_, 1)) ^ $k[$_ % @k]) } 0 .. length($p) - 1' \
    "$password" > /etc/kcpassword
  chmod 600 /etc/kcpassword
  defaults write /Library/Preferences/com.apple.loginwindow autoLoginUser "$user"
fi
if [ "$(defaults read /Library/Preferences/com.apple.loginwindow autoLoginUser 2>/dev/null)" = "$user" ]; then
  echo "AUTOLOGIN $user"
fi

# Accessibility and Screen Recording for Terminal, which runs the desktop
# commands (`gui`), and for SSH sessions (sshd-keygen-wrapper is the process
# TCC holds responsible for them), so real input and screenshots work from
# either without a prompt over the middle of the screen. TCC.db can only be
# written with SIP off, as it is on the Cirrus images; otherwise grant them by
# hand.
if csrutil status | grep -q disabled; then
  tcc="/Library/Application Support/com.apple.TCC/TCC.db"
  now="$(date +%s)"
  for client in 'com.apple.Terminal 0' '/usr/libexec/sshd-keygen-wrapper 1'; do
    set -- $client # the bundle ID or path, and its client_type
    for service in kTCCServiceAccessibility kTCCServiceScreenCapture kTCCServicePostEvent; do
      sqlite3 "$tcc" "INSERT OR REPLACE INTO access
        (service, client, client_type, auth_value, auth_reason, auth_version, flags, last_modified)
        VALUES ('$service', '$1', $2, 2, 4, 1, 0, $now);"
    done
  done
else
  echo "SIP is on: grant Terminal and sshd-keygen-wrapper Accessibility and Screen Recording in the VM's Privacy & Security settings" >&2
fi

# Screen Recording granted, macOS still asks each app that captures the screen
# directly (screencapture, from Terminal or over SSH) whether it may go on
# "bypassing the private window picker", at its first capture and every 30
# days, over the middle of the screen. forceBypassScreenCaptureAlert is the
# restriction an MDM profile sets to stop that (macOS 15.1+); replayd ignores
# it as a user preference, so it goes in as a managed one. On a Mac with no
# MDM, macOS empties /Library/Managed Preferences at boot, so a daemon puts
# the file back whenever that folder changes (and at boot), written as a file
# (defaults won't write there) and read once cfprefsd starts again.
daemon=io.github.exodious.hoplodex-tart.screen-capture-alert
cat > "/Library/LaunchDaemons/$daemon.plist" <<'DAEMON'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>io.github.exodious.hoplodex-tart.screen-capture-alert</string>
<key>ProgramArguments</key><array><string>/bin/sh</string><string>-c</string><string>
f="/Library/Managed Preferences/com.apple.applicationaccess.plist"
[ "$(/usr/libexec/PlistBuddy -c "Print :forceBypassScreenCaptureAlert" "$f" 2>/dev/null)" = true ] &amp;&amp; exit 0
mkdir -p "/Library/Managed Preferences"
[ -f "$f" ] || plutil -create xml1 "$f"
plutil -replace forceBypassScreenCaptureAlert -bool YES "$f"
chmod 644 "$f"
killall cfprefsd
</string></array>
<key>RunAtLoad</key><true/>
<key>WatchPaths</key><array><string>/Library/Managed Preferences</string></array>
</dict></plist>
DAEMON
chmod 644 "/Library/LaunchDaemons/$daemon.plist"
launchctl bootout "system/$daemon" 2>/dev/null || true
launchctl bootstrap system "/Library/LaunchDaemons/$daemon.plist"
ADMIN
  } | admin_ssh "admin@$ip" 'sudo -n bash -s' > "$state/admin.log" 2>&1 || {
    cat "$state/admin.log" >&2
    die "admin setup failed"
  }
  grep -v '^AUTOLOGIN ' "$state/admin.log" >&2 || true
  wait_for_ssh user_ssh "$user"

  say "installing the toolchain in $user's home"
  {
    printf 'node_version=%q npm_version=%q nextest_version=%q deny_version=%q rust_toolchain=%q\n' \
      "$(dockerfile_arg NODE_VERSION)" "$(dockerfile_arg NPM_VERSION)" \
      "$(dockerfile_arg CARGO_NEXTEST_VERSION)" "$(dockerfile_arg CARGO_DENY_VERSION)" \
      "$(dockerfile_arg RUST_TOOLCHAIN)"
    cat "$repo/scripts/node-in-home.sh"
    cat <<'USER'
set -euo pipefail
export PATH="$HOME/.cargo/bin:$HOME/.local/node/bin:$PATH"

if [ ! -x "$HOME/.cargo/bin/rustup" ]; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs |
    sh -s -- -y --no-modify-path --profile minimal \
      --default-toolchain "$rust_toolchain" --component rustfmt,clippy
fi
rustup update "$rust_toolchain" --no-self-update >/dev/null 2>&1 || true

# Node, the official build, checksum-verified (scripts/node-in-home.sh).
if [ "$(node --version 2>/dev/null)" != "v$node_version" ]; then
  tmp="$(mktemp -d)"
  unpack_node_in_home < "$(download_node "$node_version" darwin-arm64 "$tmp")"
  rm -rf "$tmp"
fi
case "$(npm --version)" in
  "$npm_version") ;;
  *) npm install -g --no-fund --no-audit "npm@${npm_version}" ;;
esac

case "$(cargo nextest --version 2>/dev/null | head -1)" in
  *" $nextest_version"*) ;;
  *) cargo install --locked cargo-nextest --version "$nextest_version" ;;
esac
case "$(cargo deny --version 2>/dev/null | head -1)" in
  *" $deny_version"*) ;;
  *) cargo install --locked cargo-deny --version "$deny_version" ;;
esac

# For non-interactive SSH commands and Terminal's .command files alike.
if ! grep -q 'hoplodex-tart' "$HOME/.zshenv" 2>/dev/null; then
  cat >> "$HOME/.zshenv" <<'ENV'
# hoplodex-tart: the toolchain installed by scripts/tart-vm.sh
export PATH="$HOME/.cargo/bin:$HOME/.local/node/bin:$PATH"
export NPM_CONFIG_UPDATE_NOTIFIER=false
ENV
fi

# No screen saver, and so no lock behind it.
defaults -currentHost write com.apple.screensaver idleTime -int 0

# Terminal starts with no windows: it doesn't reopen the last session's, which
# after a `gui` run cut short would come back as a pile of shells.
defaults write com.apple.Terminal ApplePersistenceIgnoreState -bool true
defaults write com.apple.Terminal NSQuitAlwaysKeepsWindows -bool false

echo "rust $(rustc --version | cut -d' ' -f2), $(cargo nextest --version | head -1), node $(node --version), npm $(npm --version)"
USER
  } | user_ssh "$user@$ip" 'bash -s'

  if ! has_desktop && grep -qxF "AUTOLOGIN $user" "$state/admin.log"; then
    say "restarting $vm so $user logs in automatically"
    stop_vm
    start_vm "" "$mode"
    wait_for_ssh user_ssh "$user"
    local i
    for i in $(seq 1 24); do
      has_desktop && break
      sleep 5
    done
  fi
  if has_desktop; then
    say "$user is logged in at the VM's desktop"
    grant_logout_automation
  else
    say "$user isn't logged in at the desktop; log in as $user in the VM's window and leave it there"
  fi
  say "done. Next: $0 test"
  echo "Leave the VM's window open; check it for any Setup Assistant pane still waiting for a click." >&2
}

cmd_sync() {
  local ip
  ip="$(vm_ip)"
  say "copying the checkout to $user@$ip:$checkout/"
  # The ignored build outputs are excluded by name as well as through
  # .gitignore: macOS's rsync (openrsync) doesn't protect files matched only
  # by a dir-merge filter from --delete, and would delete the VM's own builds.
  # shellcheck disable=SC2046
  rsync -a --delete \
    -e "ssh $(ssh_opts) -i $key -o IdentitiesOnly=yes -o BatchMode=yes" \
    --exclude=/.git/ --exclude=/node_modules/ --exclude=/src-tauri/target/ \
    --exclude=/dist/ --exclude=/dist-tuner/ --exclude=/e2e/screenshots-out/ \
    --exclude=/e2e/wdio-logs/ --exclude=/.human-testing/ \
    --filter=':- .gitignore' \
    "$repo/" "$user@$ip:$checkout/"
}

cmd_fetch() {
  [[ $# -eq 1 ]] || die "usage: $0 fetch PATH"
  local path="${1%/}" ip
  ip="$(vm_ip)"
  mkdir -p "$repo/$(dirname "$path")"
  rsync -a -e "ssh $(ssh_opts) -i $key -o IdentitiesOnly=yes -o BatchMode=yes" \
    "$user@$ip:$checkout/$path" "$repo/$(dirname "$path")/"
  say "copied to $repo/$path"
}

cmd_ssh() {
  local ip
  ip="$(vm_ip)"
  if [[ $# -eq 0 ]]; then
    user_ssh -t "$user@$ip" "cd $checkout 2>/dev/null; exec zsh -l"
  else
    user_ssh "$user@$ip" "cd $checkout && $(printf '%q ' "$@")"
  fi
}

# Runs a shell command line in the test user's desktop session through
# Terminal, in a window that closes when it's done, follows its output, and
# exits with its status.
cmd_gui() {
  [[ $# -gt 0 ]] || die "usage: $0 gui CMD [ARG...]"
  need_desktop
  local line
  line="$(printf '%q ' "$@")"
  user_ssh "$user@$(vm_ip)" "bash -s -- $(printf '%q' "$line")" <<REMOTE
set -u
dir="\$(mktemp -d /tmp/hoplodex-gui.XXXXXX)"
: > "\$dir/log"
{
  echo '#!/bin/zsh'
  # The cd inside, so a missing checkout still writes a status to wait for.
  printf '{ cd ~/$checkout && %s; } >> %q 2>&1\n' "\$1" "\$dir/log"
  printf 'echo \$? > %q\n' "\$dir/status"
} > "\$dir/run.command"
chmod +x "\$dir/run.command"
# Opened through a settings file, not as a .command: Terminal's profiles keep
# a window open after its shell exits, so every run left a dead window
# behind. This one closes its window (shellExitAction 0) once the command and
# then the shell exit, and Terminal doesn't keep it among its profiles.
cat > "\$dir/run.terminal" <<TERMINAL
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>type</key><string>Window Settings</string>
<key>CommandString</key><string>\$dir/run.command; exit</string>
<key>RunCommandAsShell</key><false/>
<key>shellExitAction</key><integer>0</integer>
</dict></plist>
TERMINAL
open -a Terminal "\$dir/run.terminal"
tail -n +1 -f "\$dir/log" &
tail=\$!
until [ -s "\$dir/status" ]; do sleep 1; done
sleep 1
kill \$tail 2>/dev/null
wait \$tail 2>/dev/null
status=\$(cat "\$dir/status")
rm -rf "\$dir"
exit "\$status"
REMOTE
}

# In the VM's checkout: node_modules, reinstalled when the lockfile changes.
node_modules_step='
lock="$(shasum -a 256 package-lock.json | cut -d" " -f1)"
if [ "$(cat node_modules/.hoplodex-lock 2>/dev/null)" != "$lock" ]; then
  npm ci --no-fund --no-audit && echo "$lock" > node_modules/.hoplodex-lock || { echo "npm ci failed"; exit 1; }
fi
'

cmd_test() {
  cmd_sync
  local ip failed=0
  ip="$(vm_ip)"
  say "lint, unit and Rust tests over SSH"
  {
    echo "$node_modules_step"
    cat <<'REMOTE'
set -u
failures=()
step() {
  echo "==> $*"
  "$@" || failures+=("$*")
}
step npm run lint
step npm run format:check
step cargo fmt --check --manifest-path src-tauri/Cargo.toml
step cargo clippy --all-targets --manifest-path src-tauri/Cargo.toml --features test-kdf -- -D warnings
step npm test
step cargo nextest run --manifest-path src-tauri/Cargo.toml --features test-kdf
step cargo nextest run --manifest-path src-tauri/Cargo.toml --features test-kdf,mock-keyring -E 'test(/^keyring_test::/) | test(/^passphrase_protection_test::.*::create_and_open_write_nothing_to_the_keyring$/) | test(/^upgrade_test::remembering::/) | test(/^upgrade_lock_test::/) | test(/^import_db_sources_test::/) | test(/^restore_sources_test::/) | test(/^passphrase_period_/) | binary(portability_test)'
step npm run build
step npm run audit
if [ ${#failures[@]} -gt 0 ]; then
  printf 'FAILED: %s\n' "${failures[@]}"
  exit 1
fi
REMOTE
  } | user_ssh "$user@$ip" "cd $checkout && bash -s" || failed=1
  say "E2E in $user's desktop"
  # The VM runs no other HoploDex, so the screen lock's real notices may be
  # posted (e2e/support/systemNotices.ts).
  cmd_gui env HOPLODEX_E2E_SYSTEM_NOTICES=1 npm run test:e2e || failed=1
  if [[ $failed -ne 0 ]]; then
    say "some checks failed (see above)"
    exit 1
  fi
  say "all checks passed"
}

# Runs e2e/vm/session-check.e2e.ts in the desktop as HOPLODEX_E2E_SESSION_CHECK=$1.
session_run() {
  cmd_gui env HOPLODEX_E2E_SESSION_CHECK="$1" npm run test:e2e -- --spec e2e/vm/session-check.e2e.ts
}

# Stops the log out that macInput.ts's logOutAfter has waiting for the run's end.
disarm_logout() {
  user_ssh "$user@$(vm_ip)" "pkill -f 'exec \"[\$]0\" logout'" || true
}

# The lock run and the after-logout run remove the session check's sandbox; a
# run that failed or stopped leaves it, perhaps the app the log out run left
# running, and perhaps the log out it still has waiting.
clear_session_check() {
  disarm_logout
  user_ssh "$user@$(vm_ip)" \
    "pkill -f '/target/[a-z0-9]+/hoplodex\$'; rm -rf ~/.hoplodex-session-check" || true
}

# A failed or stopped run may also leave the screen locked or the user logged out.
end_session_check() {
  clear_session_check
  (recover_desktop) || true
}

# The pre-release check of a real screen lock and a real log out (#36). The
# lock run leaves unsaved input in the app to a real screen lock and says when
# the app has locked (a file in its sandbox); the password is typed at the
# lock screen over VNC, and the run checks the unlock opened nothing and
# resumes the input. The log out run leaves the app running with unsaved input
# to a real log out once the run has ended; once the app has quit, the
# password is typed at the login window, and the run after opens the database
# again and resumes the input the app kept.
cmd_session_check() {
  [[ "$(vm_state)" == running && "$(vm_mode)" == vnc ]] ||
    die "session-check types into the VM over VNC; start it with: $0 start --vnc"
  # A VM shut down with its screen locked locks it again at boot.
  recover_desktop
  # An earlier check whose end couldn't reach the VM left its sandbox, whose
  # locked file would end the wait for the lock at once.
  clear_session_check
  trap end_session_check EXIT
  cmd_sync
  say "node_modules and the frontend's build"
  { echo "$node_modules_step"; echo "npm run build"; } |
    user_ssh "$user@$(vm_ip)" "cd $checkout && bash -s" || die "the build failed"
  local failed=0 run i

  say "a real screen lock"
  connect_vnc
  session_run lock &
  run=$!
  while kill -0 "$run" 2>/dev/null; do
    if user_ssh "$user@$(vm_ip)" 'test -e ~/.hoplodex-session-check/locked'; then
      recover_desktop
      break
    fi
    sleep 2
  done
  wait "$run" || failed=1

  if [[ $failed -eq 0 ]]; then
    say "a real log out"
    connect_vnc
    if session_run logout; then
      # The run asked for the log out once it has ended (macInput.ts's logOutAfter).
      for i in $(seq 1 30); do
        has_desktop || break
        sleep 3
      done
      if has_desktop; then
        echo "tart-vm: $user is still logged in; the log out said:" >&2
        user_ssh "$user@$(vm_ip)" 'cat ~/.hoplodex-session-check/logout.log' >&2 || true
        failed=1
      elif user_ssh "$user@$(vm_ip)" "pgrep -f '/target/[a-z0-9]+/hoplodex\$'" >/dev/null; then
        echo "tart-vm: the app is still running after the log out" >&2
        failed=1
      fi
    else
      failed=1
      disarm_logout
      # Past the window in which a log out that got through would come.
      sleep 8
    fi
    recover_desktop
    if [[ $failed -eq 0 ]]; then
      say "what the app kept at the log out"
      session_run after-logout || failed=1
    fi
  fi
  if [[ $failed -ne 0 ]]; then
    say "the session check failed (see above)"
    exit 1
  fi
  say "the session check passed"
}

[[ $# -gt 0 ]] || usage 1
sub="$1"
shift
case "$sub" in
  setup) cmd_setup ;;
  start)
    screen="$display" mode=window
    for arg in "$@"; do
      case "$arg" in
        --tall) screen="$tall_display" ;;
        --vnc) mode=vnc ;;
        *) usage 1 ;;
      esac
    done
    start_vm "$screen" "$mode"
    wait_for_ssh user_ssh "$user"
    say "$vm is up at $(vm_ip)"
    ;;
  stop) stop_vm ;;
  sync) cmd_sync ;;
  test) cmd_test ;;
  ssh) cmd_ssh "$@" ;;
  gui) cmd_gui "$@" ;;
  fetch) cmd_fetch "$@" ;;
  session-check) cmd_session_check ;;
  -h | --help | help) usage 0 ;;
  *) usage 1 ;;
esac

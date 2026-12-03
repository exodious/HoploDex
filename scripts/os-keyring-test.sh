#!/usr/bin/env bash
# The OS keyring test (src-tauri/tests/os_keyring_test.rs, #36): the app's real
# keyring store on this OS, never the in-memory stand-in. CI runs it on Linux,
# macOS and Windows; anywhere else it is opt-in, because on macOS and Windows it
# writes to the signed-in user's real store (docs/development/testing.md, "The
# OS keyring").
#
#   scripts/os-keyring-test.sh [NEXTEST ARGS...]
#   scripts/os-keyring-test.sh --e2e [WDIO ARGS...]
#
# --e2e runs the real-keychain journey instead (e2e/specs/keychain.e2e.ts),
# before a release on the test VMs: the frontend's build, then the E2E suite in
# its keychain mode (HOPLODEX_E2E_KEYCHAIN=1), which builds the `keychain-check`
# variant, the E2E build with the OS keyring, and runs that one spec against it
# (docs/development/testing.md, "The real-keychain journey"). On Linux its
# Secret Service is a gnome-keyring-daemon on the run's private session bus.
#
# - Linux: each test starts its own dbus-daemon and gnome-keyring-daemon on a
#   private bus; nothing else is needed (run it in the dev container).
# - macOS: makes a throwaway keychain with a random password, puts it first in
#   the user's search list and makes it the default, and puts both back and
#   deletes it when the run ends, failed or not. The tests refuse any other
#   default keychain. Run it in a desktop session (over SSH the keychain is
#   locked); the terminal needs Accessibility, to answer the unlock prompt.
# - Windows (Git Bash): the Credential Manager, which needs an interactive
#   logon: in a desktop session, or on the test VM through scripts/windows/gui.ps1.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
export HOPLODEX_OS_KEYRING_TEST=1
e2e=0
if [ "${1:-}" = --e2e ]; then
  e2e=1
  shift
  export HOPLODEX_E2E_KEYCHAIN=1
fi

if [ "$(uname)" = Darwin ]; then
  unquote() { sed -e 's/^[[:space:]]*"//' -e 's/"[[:space:]]*$//'; }
  old_default=$(security default-keychain -d user | unquote)
  old_list=()
  while IFS= read -r line; do old_list+=("$line"); done < <(security list-keychains -d user | unquote)
  scratch=$(mktemp -d "${TMPDIR:-/tmp}/hoplodex-os-keyring-test.XXXXXX")
  keychain="$scratch/hoplodex-os-keyring-test.keychain"
  password=$(uuidgen)
  restore() {
    security default-keychain -d user -s "$old_default" || echo "could not restore the default keychain: $old_default" >&2
    security list-keychains -d user -s "${old_list[@]}" || echo "could not restore the keychain search list" >&2
    security delete-keychain "$keychain" 2>/dev/null || true
    rm -rf "$scratch"
  }
  trap restore EXIT
  security create-keychain -p "$password" "$keychain"
  # No lock after a time or on sleep: the test locks it itself.
  security set-keychain-settings "$keychain"
  security unlock-keychain -p "$password" "$keychain"
  security list-keychains -d user -s "$keychain" "${old_list[@]}"
  security default-keychain -d user -s "$keychain"
  HOPLODEX_OS_KEYRING_TEST_KEYCHAIN=$(security default-keychain -d user | unquote)
  export HOPLODEX_OS_KEYRING_TEST_KEYCHAIN
  export HOPLODEX_OS_KEYRING_TEST_KEYCHAIN_PASSWORD="$password"
fi

if [ "$e2e" = 1 ]; then
  cd "$ROOT"
  # Not exec: the trap above restores the keychains when the run ends.
  # HOPLODEX_E2E_PREBUILT=1: the app was built elsewhere and copied in (the Linux VM).
  [ "${HOPLODEX_E2E_PREBUILT:-}" = 1 ] || npm run build
  npm run test:e2e -- "$@"
  exit
fi

# One test at a time: on macOS they share the keychain, and one locks it.
cargo nextest run --manifest-path "$ROOT/src-tauri/Cargo.toml" --features test-kdf \
  --run-ignored only --test-threads 1 --no-fail-fast -E 'test(/^os_keyring_test::/)' "$@"

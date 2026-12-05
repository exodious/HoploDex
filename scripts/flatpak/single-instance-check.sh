#!/usr/bin/env bash
# The single-instance check (#274) on the Flatpak `npm run bundle:flatpak`
# installed: scripts/single-instance-check.py --flatpak, under a virtual
# display, through `flatpak run` with a throwaway home and a private session bus.
#
# Runs in `scripts/dev-container.sh --flatpak`, or on a GitHub-hosted runner that
# opted in (the Flatpak job): the guard is asked for the container alone first,
# as check.sh does, and env.sh then names the installation (FLATPAK_USER_DIR).
#
#   scripts/dev-container.sh --flatpak scripts/flatpak/single-instance-check.sh
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
node "$here/guard.mjs" --container-only >/dev/null
# shellcheck source=scripts/flatpak/env.sh
source "$here/env.sh"

flatpak info --user io.github.exodious.HoploDex >/dev/null ||
  { echo "single-instance-check.sh: install the Flatpak first (npm run bundle:flatpak)." >&2; exit 2; }
xvfb-run -a python3 "$here/../single-instance-check.py" --flatpak

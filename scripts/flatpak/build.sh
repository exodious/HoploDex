#!/usr/bin/env bash
# Builds the Flatpak offline, checks it and installs it (npm run bundle:flatpak).
# 011 research.md §2, §13, §15; 011 contracts/flatpak-bundle.md "Project commands".
#
# Runs in `scripts/dev-container.sh --flatpak`, or on a host without podman (env.sh's
# host guard refuses unless FLATPAK_USER_DIR names a throwaway installation and
# --i-know-this-is-a-host is passed; the state folder then defaults to a folder
# beside it, 011 T104), or on a GitHub-hosted runner that opted in (HOPLODEX_CI_FLATPAK=1,
# with both FLATPAK_USER_DIR and HOPLODEX_FLATPAK_STATE named; docs/development/flatpak.md,
# "The Flatpak check"). Each step is printed as it starts, and the
# script stops at the first step that fails, naming it.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo="$(cd "$here/../.." && pwd)"
cd "$repo"

# An ERR trap, not an EXIT one: env.sh adds its bus clean-up to the EXIT trap, ahead
# of any trap set before it, and that would hide the failing status.
current_step=""
set -E
trap 'printf "\nbuild.sh: FAILED at step: %s\n" "$current_step" >&2' ERR
trap 'rm -f "$repo/flatpak/commit.json"' EXIT

# shellcheck source=scripts/flatpak/env.sh
source "$here/env.sh" "$@"

app_id=io.github.exodious.HoploDex
manifest="$repo/flatpak/$app_id.yml"
arch=x86_64
# env.sh set it: the container's state volume, or on a host the folder beside the
# throwaway FLATPAK_USER_DIR (011 T104).
state="${HOPLODEX_FLATPAK_STATE:?env.sh did not set HOPLODEX_FLATPAK_STATE}"
build_dir="$state/build-dir"
local_repo="$state/repo"
# GNOME 51 is built on Freedesktop SDK 26.08, and so are both SDK extensions
# (011 research.md §1, 011 T012).
runtime_ref="org.gnome.Platform//51"
required_refs=(
  "$runtime_ref"
  "org.gnome.Sdk//51"
  "org.freedesktop.Sdk.Extension.rust-stable//26.08"
  "org.freedesktop.Sdk.Extension.node24//26.08"
)

step() {
  current_step="$1"
  printf '\n==> %s\n' "$current_step"
}

install_missing_refs() {
  local ref missing=()
  for ref in "${required_refs[@]}"; do
    if flatpak info --user "$ref" >/dev/null 2>&1; then
      echo "$ref: installed"
    else
      missing+=("$ref")
    fi
  done
  if [ "${#missing[@]}" -gt 0 ]; then
    echo "fetching ${missing[*]} from Flathub"
    flatpak install --user --noninteractive --assumeyes ${flathub_deltas[@]+"${flathub_deltas[@]}"} --arch="$arch" flathub "${missing[@]}"
  fi
}

# --disable-rofiles-fuse: the container has no /dev/fuse (rofiles-fuse only speeds up
# flatpak-builder's cache by hard-linking; the build is the same without it).
builder() {
  flatpak-builder --user --arch="$arch" --state-dir="$state/state" --disable-rofiles-fuse "$@"
}

# The notices the Flatpak ships equal the other Linux builds' (011 FR-019,
# 011 research.md §13): the generator run here, outside the Flatpak, with the
# same lockfiles. The one line that may differ is the copyright years, because
# git is not in the build and 010 then uses the build's own year.
compare_notices() {
  local other shipped
  # The generator reads the npm packages' license files from node_modules. A clean
  # clone has none; the dev container's checkout has them from its first run.
  if [ ! -d node_modules ]; then
    echo "node_modules is missing; npm ci (network) so the generator can read the packages' licenses"
    npm ci
  fi
  other="$(mktemp -d "${TMPDIR:-/tmp}/hoplodex-notices.XXXXXX")"
  node scripts/licenses/notices.mjs --out "$other" --target x86_64-unknown-linux-gnu
  shipped="$build_dir/files/share/licenses/$app_id/NOTICES.txt"
  local years='^Copyright \(C\) .* exodious and the HoploDex contributors$'
  if diff -u <(grep -v -E "$years" "$other/NOTICES.txt") <(grep -v -E "$years" "$shipped"); then
    rm -rf "$other"
    echo "notices: same as the other Linux builds"
  else
    rm -rf "$other"
    echo "notices: DIFFER from the other Linux builds (diff above)" >&2
    return 1
  fi
}

mkdir -p "$state/state" "$repo/flatpak/out"

step "install the runtime, SDK and extensions (network, only if missing)"
# Each try asks again what is missing, so one that failed partway fetches only the rest.
flathub_retry install_missing_refs

# The build has no .git, so the commit it shows in About comes from this file (#210).
step "record the checkout's commit in flatpak/commit.json"
node --input-type=module -e '
  import { commitOf } from "./scripts/licenses/notices.mjs";
  process.stdout.write(JSON.stringify(commitOf()));
' >flatpak/commit.json
cat flatpak/commit.json; echo

step "flatpak-builder --download-only (fetches every source; network)"
builder --download-only --force-clean "$build_dir" "$manifest"

step "flatpak-builder --disable-download (the build; no network)"
builder --disable-download --force-clean --repo="$local_repo" "$build_dir" "$manifest"

step "contents check (011 research.md §13)"
node scripts/flatpak/contents.mjs "$build_dir/files"

step "desktop-file-validate"
desktop-file-validate "$build_dir/files/share/applications/$app_id.desktop"
echo "desktop-file-validate: ok"

step "appstreamcli validate --no-net"
appstreamcli validate --no-net "$build_dir/files/share/metainfo/$app_id.metainfo.xml"
echo "appstreamcli validate: ok"

step "notices comparison (011 FR-019)"
compare_notices

step "install the build from the local repository"
flatpak remote-add --user --if-not-exists --no-gpg-verify hoplodex-local "$local_repo"
flatpak install --user --reinstall --noninteractive --assumeyes hoplodex-local "$app_id"
echo "installed: $app_id (from $local_repo)"

# ---------------------------------------------------------------------------
# 011 T066 (011 US4): Flathub's linter on the manifest and the repository, then the
# .flatpak file (011 research.md §4, §14, §15; 011 FR-020, 011 FR-025, 011 FR-026).
# ---------------------------------------------------------------------------

linter=(flatpak run --command=flatpak-builder-lint org.flatpak.Builder)
exceptions="$repo/flatpak/linter-exceptions.json"

# The linter is pinned to one Flathub commit, so a PR's run, a release candidate's and
# a final release's lint with the same rules. RELEASING.md step 5 moves it by hand
# (`flatpak remote-info --log flathub app/org.flatpak.Builder/x86_64/stable` lists the
# commits). If Flathub ever prunes it, the update below fails and the pin is moved.
# The linter's runtime (org.freedesktop.Sdk) still follows its branch.
linter_commit=7b518edee43560cac0f8c1ed1695a1e226eb83a48706a7f3deef222e5e8f446c

step "install Flathub's linter, org.flatpak.Builder, at its pinned commit (network, only if missing or not at it)"
if ! flatpak info --user org.flatpak.Builder >/dev/null 2>&1; then
  flathub_retry flatpak install --user --noninteractive --assumeyes flathub org.flatpak.Builder
fi
if [[ "$(flatpak info --user --show-commit org.flatpak.Builder)" != "$linter_commit" ]]; then
  flathub_retry flatpak update --user --noninteractive --assumeyes --commit="$linter_commit" org.flatpak.Builder
fi
installed_commit="$(flatpak info --user --show-commit org.flatpak.Builder)"
if [[ "$installed_commit" != "$linter_commit" ]]; then
  echo "org.flatpak.Builder is at $installed_commit, not the pinned $linter_commit" >&2
  exit 1
fi
echo "org.flatpak.Builder: $linter_commit"

# The linter reads only the exceptions its --exceptions flag turns on, from the file
# --user-exceptions names: {"<app id>": {"<rule>": "<reason>"}} (the linter uses the
# rule names, which are the object's keys; a list of rule names is read the same way).
step "flatpak-builder-lint: the manifest, with flatpak/linter-exceptions.json (011 FR-026)"
"${linter[@]}" --exceptions --user-exceptions "$exceptions" manifest "$manifest"
echo "flatpak-builder-lint manifest: ok"

# The repository is linted as Flathub's pipeline would lint it, except for three
# screenshot rules. Flathub's pipeline mirrors the metainfo's screenshots into the
# repository (it builds with --mirror-screenshots-url, which downloads each address),
# and a local build does not: appstream-screenshots-not-mirrored-in-ostree, and
# appstream-external-screenshot-url for the raw.githubusercontent.com addresses (at
# the commit on main that last changed flatpak/screenshots/), or
# appstream-missing-screenshots when they can't be fetched (offline).
# These three are added here, for the repository only, and the recorded exceptions in
# the committed file stay at two.
screenshot_rules='["appstream-missing-screenshots","appstream-screenshots-not-mirrored-in-ostree","appstream-external-screenshot-url"]'
repo_exceptions="$state/linter-exceptions-repo.json"
node -e '
  const fs = require("node:fs");
  const [source, target, extra] = process.argv.slice(1);
  const all = JSON.parse(fs.readFileSync(source, "utf-8"));
  for (const [id, rules] of Object.entries(all)) {
    all[id] = { ...rules, ...Object.fromEntries(JSON.parse(extra).map((rule) => [rule, "not mirrored by a local build"])) };
  }
  fs.writeFileSync(target, JSON.stringify(all, null, 2));
' "$exceptions" "$repo_exceptions" "$screenshot_rules"

# The linter runs in its own sandbox, which does not see the state volume.
step "flatpak-builder-lint: the repository, with those exceptions and the screenshot mirror's three"
flatpak run --filesystem="$state:ro" --command=flatpak-builder-lint org.flatpak.Builder \
  --exceptions --user-exceptions "$repo_exceptions" repo "$local_repo"
echo "flatpak-builder-lint repo: ok"

step "flatpak build-bundle (011 research.md §14)"
version="$(node -p "require('./package.json').version")"
bundle="$repo/flatpak/out/HoploDex-$version-$arch.flatpak"
rm -f "$bundle"
flatpak build-bundle --arch="$arch" \
  --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo \
  "$local_repo" "$bundle" "$app_id"
[ -s "$bundle" ] || { echo "build-bundle wrote no file" >&2; false; }
echo "bundle: $bundle ($(du -h "$bundle" | cut -f1))"

echo
echo "build.sh: ok"
echo "$bundle"

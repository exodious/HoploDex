# Shell functions, not a script: the test VMs' scripts (scripts/tart-vm.sh,
# scripts/proxmox-vm.sh) source this file, or send it to a VM ahead of their
# own commands, so every VM gets Node one way: the official build, in the test
# user's home, no administrator needed.

# download_node VERSION PLATFORM DIR
#   Downloads the official Node VERSION for PLATFORM (darwin-arm64,
#   linux-x64) into DIR and checks it against nodejs.org's SHASUMS256.txt, as
#   the Dockerfile does. Prints the tarball's path. Needs curl.
download_node() {
  local version=$1 platform=$2 dir=$3 tarball
  tarball="node-v${version}-${platform}.tar.xz"
  (
    cd "$dir" &&
      curl -fsSLO "https://nodejs.org/dist/v${version}/${tarball}" &&
      curl -fsSL "https://nodejs.org/dist/v${version}/SHASUMS256.txt" |
      grep " ${tarball}\$" | shasum -a 256 -c - >&2
  ) || {
    echo "Node $version didn't download or its checksum didn't match" >&2
    return 1
  }
  printf '%s\n' "$dir/$tarball"
}

# unpack_node_in_home
#   Replaces ~/.local/node with the Node tarball read from standard input.
unpack_node_in_home() {
  rm -rf "$HOME/.local/node"
  mkdir -p "$HOME/.local/node"
  tar -xJf - -C "$HOME/.local/node" --strip-components=1
}

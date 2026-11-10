#!/usr/bin/env bash
# dcli developer build via distrobox
#
# Builds the dcli release binary inside a distrobox container (Fedora by
# default; Fedora, Debian/Ubuntu, and Arch hosts are supported) so no host
# Rust toolchain is needed. Installs to ~/.local/bin, which takes precedence
# over /usr/bin (so a system/COPR dcli is shadowed cleanly).
#
# Usage:
#   ./build.sh              # build, then prompt to install to ~/.local/bin
#   ./build.sh --yes        # build and install without prompting
#   ./build.sh --system     # install to /usr/local/bin with sudo instead
#   ./build.sh --help
#
# Environment:
#   DCLI_BUILD_IMAGE      container image   (default: quay.io/fedora/fedora:44)
#                         Fedora and Debian/Ubuntu images are supported
#   DCLI_BUILD_CONTAINER  container name    (default: dcli-builder)
#
# Removing the builder container (e.g. after changing DCLI_BUILD_IMAGE):
#   distrobox rm dcli-builder

set -euo pipefail

CONTAINER="${DCLI_BUILD_CONTAINER:-dcli-builder}"
IMAGE="${DCLI_BUILD_IMAGE:-quay.io/fedora/fedora:44}"
PROJECT="$(cd "$(dirname "$0")" && pwd -P)"

INSTALL_DIR="${HOME}/.local/bin"
USE_SUDO=0
ASSUME_YES=0

for arg in "$@"; do
  case "$arg" in
    --system) INSTALL_DIR="/usr/local/bin"; USE_SUDO=1 ;;
    -y|--yes) ASSUME_YES=1 ;;
    -h|--help)
      sed -n '2,21p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *)
      echo "Unknown option: $arg (try --help)" >&2
      exit 1
      ;;
  esac
done

GREEN='\033[0;32m'
CYAN='\033[0;36m'
YELLOW='\033[1;33m'
RED='\033[0;31m'
NC='\033[0m'

# Host package manager, used only for install/remove hints. The build itself
# runs in the container, so this does not affect which packages are installed.
if command -v apt-get &>/dev/null; then
  HOST_PM="apt"
elif command -v dnf &>/dev/null; then
  HOST_PM="dnf"
elif command -v pacman &>/dev/null; then
  HOST_PM="pacman"
else
  HOST_PM=""
fi

host_install_cmd() {
  case "$HOST_PM" in
    apt) echo "sudo apt install $1" ;;
    dnf) echo "sudo dnf install $1" ;;
    pacman) echo "sudo pacman -S $1" ;;
    *) echo "install $1 with your package manager" ;;
  esac
}

host_remove_cmd() {
  case "$HOST_PM" in
    apt) echo "sudo apt remove $1" ;;
    dnf) echo "sudo dnf remove $1" ;;
    pacman) echo "sudo pacman -R $1" ;;
    *) echo "remove $1 with your package manager" ;;
  esac
}

# Generate shell completions into user-level dirs (no sudo needed).
# dcli ships a static zsh completion file; the RPM installs it system-wide.
install_completions() {
  local xdg_data="${XDG_DATA_HOME:-$HOME/.local/share}"
  local src="${PROJECT}/_dcli"

  if [[ -f "$src" ]]; then
    mkdir -p "$xdg_data/zsh/site-functions"
    cp "$src" "$xdg_data/zsh/site-functions/_dcli"
    echo -e "  Completions: ${CYAN}zsh${NC} (${xdg_data}/zsh/site-functions)"
  fi
}

echo -e "${CYAN}━━━ dcli Dev Build (distrobox) ━━━${NC}"

# Ensure distrobox is installed
if ! command -v distrobox &>/dev/null; then
  echo -e "${RED}Error: distrobox not found.${NC}"
  echo "  Install it: $(host_install_cmd distrobox)"
  exit 1
fi

# Install the toolchain using whichever package manager the container image
# provides. Debian/Ubuntu images need rustup because their packaged Rust is
# usually too old for dcli's dependencies.
install_toolchain() {
  distrobox enter "$CONTAINER" -- bash -c '
    set -e
    if command -v apt-get >/dev/null 2>&1; then
      sudo apt-get update
      sudo apt-get install -y --no-install-recommends \
        build-essential pkg-config curl ca-certificates
      curl --proto "=https" --tlsv1.2 -sSf https://sh.rustup.rs \
        | sh -s -- -y --profile minimal --default-toolchain stable
    elif command -v dnf >/dev/null 2>&1; then
      sudo dnf install -y rust cargo gcc make pkg-config
    elif command -v pacman >/dev/null 2>&1; then
      sudo pacman -Sy --needed --noconfirm rust gcc make pkg-config
    else
      echo "Unsupported package manager in the builder container." >&2
      exit 1
    fi
  '
}

# Exact container-name match from the NAME column of `distrobox list`.
# Reading the whole table avoids SIGPIPE from `grep -q`, which is fatal under
# `set -o pipefail` and makes an existing container look missing.
container_exists() {
  distrobox list 2>/dev/null | awk -F'|' -v name="$CONTAINER" '
    NR > 1 {
      gsub(/^[[:space:]]+|[[:space:]]+$/, "", $2)
      if ($2 == name) found = 1
    }
    END { exit !found }
  '
}

# A reused container may predate the current toolchain setup (for example a
# Debian container created before this script installed rustup).
container_has_toolchain() {
  distrobox enter "$CONTAINER" -- bash -c '
    export PATH="$HOME/.cargo/bin:$PATH"
    if command -v apt-get >/dev/null 2>&1; then
      [ -x "$HOME/.cargo/bin/cargo" ] || exit 1
    else
      command -v cargo >/dev/null 2>&1 || exit 1
    fi
    command -v gcc >/dev/null 2>&1 &&
    command -v make >/dev/null 2>&1 &&
    command -v pkg-config >/dev/null 2>&1
  '
}

# The container shares $HOME automatically. If the repo physically lives
# elsewhere (e.g. ~/Projects is a symlink onto another mount), bind-mount the
# real path at container creation so the build can see it.
VOLUMES=()
case "$PROJECT" in
  "$HOME"/*) ;;
  *) VOLUMES+=(--volume "${PROJECT}:${PROJECT}") ;;
esac

# Create or reuse the builder container
if ! container_exists; then
  echo -e "${YELLOW}Creating distrobox '${CONTAINER}' with Rust toolchain...${NC}"
  DBX_NON_INTERACTIVE=1 distrobox create \
    --name "$CONTAINER" \
    --image "$IMAGE" \
    --pull --yes \
    "${VOLUMES[@]}" \
    --additional-flags "--userns=keep-id"
  install_toolchain
  echo -e "${GREEN}Builder container created.${NC}"
else
  echo -e "${GREEN}Using existing builder container '${CONTAINER}'.${NC}"
  if ! container_has_toolchain; then
    echo -e "${YELLOW}Installing missing build toolchain in '${CONTAINER}'...${NC}"
    install_toolchain
  fi
fi

# Build the release binary exactly the way install.sh does. The PATH prefix
# picks up a rustup toolchain installed inside a Debian/Ubuntu container.
echo -e "${CYAN}Building dcli (release, locked)...${NC}"
distrobox enter "$CONTAINER" -- bash -c \
  "export PATH=\"\$HOME/.cargo/bin:\$PATH\" && cd '${PROJECT}' && cargo build --release --locked --all-features"

BINARY="${PROJECT}/target/release/dcli"
if [[ ! -x "$BINARY" ]]; then
  echo -e "${RED}Build failed. Check the output above for errors.${NC}"
  exit 1
fi

echo -e "${GREEN}✓ Build successful!${NC}"
echo -e "  Binary: ${CYAN}${BINARY}${NC}"
"$BINARY" --version
sha256sum "$BINARY" | cut -d' ' -f1 | sed 's/^/  sha256: /'
echo ""

if [[ "$ASSUME_YES" == "1" ]]; then
  ans="y"
else
  read -rp "Install to ${INSTALL_DIR}/dcli? [y/N] " ans < /dev/tty || ans=""
fi

if [[ "${ans,,}" == "y" || "${ans,,}" == "yes" ]]; then
  if [[ "$USE_SUDO" == "1" ]]; then
    sudo mkdir -p "$INSTALL_DIR"
    sudo cp "$BINARY" "${INSTALL_DIR}/dcli"
    sudo chmod 0755 "${INSTALL_DIR}/dcli"
  else
    mkdir -p "$INSTALL_DIR"
    cp "$BINARY" "${INSTALL_DIR}/dcli"
    chmod 0755 "${INSTALL_DIR}/dcli"
  fi
  echo -e "${GREEN}✓ Installed:${NC} ${INSTALL_DIR}/dcli"
  install_completions
  echo "  Note: ~/.local/bin comes before /usr/bin in PATH, so this build"
  echo "        shadows a system/COPR dcli (remove it with: $(host_remove_cmd dcli))"
else
  echo "  Install later with:"
  echo -e "    ${YELLOW}cp '${BINARY}' '${INSTALL_DIR}/dcli'${NC}"
fi

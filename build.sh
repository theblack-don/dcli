#!/usr/bin/env bash
# dcli developer build via distrobox
#
# Builds the dcli release binary inside a Fedora distrobox container (no host
# Rust toolchain needed) and installs it to ~/.local/bin, which takes
# precedence over /usr/bin (so a system/COPR dcli is shadowed cleanly).
#
# Usage:
#   ./build.sh              # build, then prompt to install to ~/.local/bin
#   ./build.sh --yes        # build and install without prompting
#   ./build.sh --system     # install to /usr/local/bin with sudo instead
#   ./build.sh --help
#
# Environment:
#   DCLI_BUILD_IMAGE      container image   (default: quay.io/fedora/fedora:44)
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
  echo "  Install it: sudo dnf install distrobox"
  exit 1
fi

# The container shares $HOME automatically. If the repo physically lives
# elsewhere (e.g. ~/Projects is a symlink onto another mount), bind-mount the
# real path at container creation so the build can see it.
VOLUMES=()
case "$PROJECT" in
  "$HOME"/*) ;;
  *) VOLUMES+=(--volume "${PROJECT}:${PROJECT}") ;;
esac

# Create or reuse the builder container
if ! distrobox list 2>/dev/null | grep -q "$CONTAINER"; then
  echo -e "${YELLOW}Creating distrobox '${CONTAINER}' with Rust toolchain...${NC}"
  DBX_NON_INTERACTIVE=1 distrobox create \
    --name "$CONTAINER" \
    --image "$IMAGE" \
    --pull --yes \
    "${VOLUMES[@]}" \
    --additional-flags "--userns=keep-id"
  distrobox enter "$CONTAINER" -- bash -c \
    "sudo dnf install -y rust cargo gcc make pkg-config"
  echo -e "${GREEN}Builder container created.${NC}"
else
  echo -e "${GREEN}Using existing builder container '${CONTAINER}'.${NC}"
fi

# Build the release binary exactly the way install.sh does
echo -e "${CYAN}Building dcli (release, locked)...${NC}"
distrobox enter "$CONTAINER" -- bash -c \
  "cd '${PROJECT}' && cargo build --release --locked --all-features"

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
  echo "        shadows a system/COPR dcli (remove it with: sudo dnf remove dcli)"
else
  echo "  Install later with:"
  echo -e "    ${YELLOW}cp '${BINARY}' '${INSTALL_DIR}/dcli'${NC}"
fi

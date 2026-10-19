#!/usr/bin/env bash
# dcli COPR build via distrobox
#
# Bumps the version, builds an SRPM, and submits it to COPR -- all inside a
# Fedora distrobox container, so no cargo/rpmbuild/copr-cli is needed on the
# host. Artifacts land in ~/rpmbuild (shared with the container) and copr-cli
# reuses the host's ~/.config/copr credentials.
#
# Usage:
#   ./build-copr.sh                    # Bump patch, build & submit
#   ./build-copr.sh --bump minor       # Bump minor version
#   ./build-copr.sh --bump major       # Bump major version
#   ./build-copr.sh --version 1.5.0    # Set exact version
#   ./build-copr.sh --no-bump          # Don't bump (use current)
#   ./build-copr.sh --srpm-only        # Only build SRPM locally
#   ./build-copr.sh --submit           # Submit pre-built SRPM
#   ./build-copr.sh --help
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
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
NAME="dcli"

SRPM_ONLY=0
SUBMIT_ONLY=0
NO_BUMP=0
BUMP_TYPE="patch"
EXPLICIT_VERSION=""

# Parse arguments
while [[ $# -gt 0 ]]; do
    case "$1" in
        --srpm-only) SRPM_ONLY=1; shift ;;
        --submit)    SUBMIT_ONLY=1; shift ;;
        --no-bump)   NO_BUMP=1; shift ;;
        --bump)
            BUMP_TYPE="$2"
            [[ "$BUMP_TYPE" =~ ^(major|minor|patch)$ ]] || {
                echo "Error: --bump must be major, minor, or patch"; exit 1; }
            shift 2 ;;
        --bump=*)
            BUMP_TYPE="${1#*=}"
            [[ "$BUMP_TYPE" =~ ^(major|minor|patch)$ ]] || {
                echo "Error: --bump must be major, minor, or patch"; exit 1; }
            shift ;;
        --version)
            EXPLICIT_VERSION="$2"
            [[ "$EXPLICIT_VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || {
                echo "Error: --version must be X.Y.Z format"; exit 1; }
            shift 2 ;;
        --version=*)
            EXPLICIT_VERSION="${1#*=}"
            [[ "$EXPLICIT_VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || {
                echo "Error: --version must be X.Y.Z format"; exit 1; }
            shift ;;
        -h|--help)
            sed -n '2,24p' "$0" | sed 's/^# \{0,1\}//'
            exit 0
            ;;
        *)
            echo "Unknown option: $1 (try --help)" >&2
            exit 1
            ;;
    esac
done

GREEN='\033[0;32m'
CYAN='\033[0;36m'
YELLOW='\033[1;33m'
RED='\033[0;31m'
NC='\033[0m'

PKGS="rust cargo gcc make pkg-config rpm-build rpmdevtools copr-cli rsync tar gzip"

echo -e "${CYAN}━━━ dcli COPR Build (distrobox) ━━━${NC}"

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
case "$SCRIPT_DIR" in
  "$HOME"/*) ;;
  *) VOLUMES+=(--volume "${SCRIPT_DIR}:${SCRIPT_DIR}") ;;
esac

# Create or reuse the builder container
if ! distrobox list 2>/dev/null | grep -q "$CONTAINER"; then
  echo -e "${YELLOW}Creating distrobox '${CONTAINER}' with Rust + RPM toolchain...${NC}"
  DBX_NON_INTERACTIVE=1 distrobox create \
    --name "$CONTAINER" \
    --image "$IMAGE" \
    --pull --yes \
    "${VOLUMES[@]}" \
    --additional-flags "--userns=keep-id"
  distrobox enter "$CONTAINER" -- bash -c "sudo dnf install -y ${PKGS}"
  echo -e "${GREEN}Builder container created.${NC}"
else
  echo -e "${GREEN}Using existing builder container '${CONTAINER}'.${NC}"
  # A container created by ./build.sh already has the Rust toolchain but not
  # the RPM tooling; probe first so repeated runs skip dnf entirely.
  if ! distrobox enter "$CONTAINER" -- bash -c \
      'command -v cargo >/dev/null && command -v rpmbuild >/dev/null \
        && command -v copr-cli >/dev/null && command -v rsync >/dev/null' 2>/dev/null; then
    echo -e "${YELLOW}Installing RPM tooling in '${CONTAINER}'...${NC}"
    distrobox enter "$CONTAINER" -- bash -c "sudo dnf install -y ${PKGS}"
  fi
fi

# --- Version bumping (host-side, no toolchain required) ---
cd "$SCRIPT_DIR"
CURRENT_VERSION=$(grep '^version' Cargo.toml | head -1 | sed 's/.*"\(.*\)"/\1/')

if [[ "$NO_BUMP" == "1" ]]; then
    NEW_VERSION="$CURRENT_VERSION"
    echo "==> Using current version: ${NEW_VERSION} (no bump)"
elif [ -n "$EXPLICIT_VERSION" ]; then
    NEW_VERSION="$EXPLICIT_VERSION"
    echo "==> Setting version: ${CURRENT_VERSION} -> ${NEW_VERSION}"
else
    IFS='.' read -r MAJOR MINOR PATCH <<< "$CURRENT_VERSION"
    case "$BUMP_TYPE" in
        major) MAJOR=$((MAJOR + 1)); MINOR=0; PATCH=0 ;;
        minor) MINOR=$((MINOR + 1)); PATCH=0 ;;
        patch) PATCH=$((PATCH + 1)) ;;
    esac
    NEW_VERSION="${MAJOR}.${MINOR}.${PATCH}"
    echo "==> Bumping ${BUMP_TYPE}: ${CURRENT_VERSION} -> ${NEW_VERSION}"
fi

if [ "$NEW_VERSION" != "$CURRENT_VERSION" ]; then
    # Update Cargo.toml
    sed -i "s/^version = \"${CURRENT_VERSION}\"/version = \"${NEW_VERSION}\"/" Cargo.toml

    # Update dcli.spec Version
    sed -i "s/^Version:.*/Version:        ${NEW_VERSION}/" dcli.spec

    # Add changelog entries after %changelog line
    DATE=$(date "+%a %b %d %Y")
    sed -i "/^%changelog/a - Update to ${NEW_VERSION}" dcli.spec
    sed -i "/^%changelog/a * ${DATE} Don <theblackdonatello@gmail.com> - ${NEW_VERSION}-1" dcli.spec

    echo "==> Updated Cargo.toml, dcli.spec, and changelog"
fi

# --- Packaging pipeline, executed inside the container ---
# Receives: $1 project dir, $2 name, $3 version, $4 srpm-only flag.
PIPELINE="$(cat <<'EOS'
set -euo pipefail

project_dir="$1"
name="$2"
version="$3"
srpm_only="$4"

cd "$project_dir"
mkdir -p "${HOME}/rpmbuild/"{SOURCES,SPECS,SRPMS,RPMS}

if [[ "$srpm_only" != "1" ]]; then
    workdir="$(mktemp -d)"
    trap 'rm -rf "$workdir"' EXIT

    echo "==> Preparing source tarball for ${name} v${version}..."

    echo "==> Running cargo vendor to ensure dependencies are vendored..."
    # Clean and re-vendor to ensure vendor dir is complete and consistent
    rm -rf vendor
    cargo vendor --versioned-dirs 2>/dev/null || cargo vendor

    # Verify vendor directory was created and is non-empty
    if [ ! -d vendor ] || [ -z "$(ls -A vendor 2>/dev/null)" ]; then
        echo "Error: cargo vendor failed or produced an empty vendor directory"
        exit 1
    fi
    echo "==> Vendor directory populated successfully"

    echo "==> Copying source files..."
    mkdir -p "${workdir}/${name}-${version}"
    rsync -a --exclude='.git' \
             --exclude='/target' \
             --exclude='*.rpm' \
             --exclude='*.tar.gz' \
             --exclude="${name}" \
             ./ "${workdir}/${name}-${version}/"

    echo "==> Creating tarball..."
    tar -C "$workdir" -czf "${HOME}/rpmbuild/SOURCES/${name}-${version}.tar.gz" "${name}-${version}/"
    cp "${workdir}/${name}-${version}/${name}.spec" "${HOME}/rpmbuild/SPECS/"
    echo "==> Tarball created: ${HOME}/rpmbuild/SOURCES/${name}-${version}.tar.gz"
fi

echo "==> Building SRPM..."
rpmbuild -bs "${HOME}/rpmbuild/SPECS/${name}.spec" \
    --define "_sourcedir ${HOME}/rpmbuild/SOURCES" \
    --define "_srcrpmdir ${HOME}/rpmbuild/SRPMS"

srpm_path="$(ls -t "${HOME}/rpmbuild/SRPMS/${name}-${version}"*.src.rpm 2>/dev/null | head -1)"

if [ -z "$srpm_path" ]; then
    echo "Error: SRPM not found!"
    exit 1
fi

echo "==> SRPM built: ${srpm_path}"

if [[ "$srpm_only" == "1" ]]; then
    echo "==> Done (SRPM only). Submit with: copr-cli build ${name} ${srpm_path}"
    exit 0
fi

echo "==> Submitting to COPR..."
copr-cli build "${name}" "${srpm_path}"

echo "==> Done! Check build status at:"
echo "    https://copr.fedorainfracloud.org/coprs/theblackdon/${name}/"
EOS
)"

echo -e "${CYAN}Packaging ${NAME} v${NEW_VERSION} in '${CONTAINER}'...${NC}"
distrobox enter "$CONTAINER" -- bash -c "$PIPELINE" build-copr \
  "$SCRIPT_DIR" "$NAME" "$NEW_VERSION" "$SRPM_ONLY"

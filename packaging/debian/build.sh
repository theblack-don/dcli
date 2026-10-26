#!/usr/bin/env bash
# Build a Debian binary package for dcli.
#
# Usage:
#   ./packaging/debian/build.sh [--no-build] [--arch ARCH] [--target TRIPLE]
#
# Environment:
#   DEB_REVISION       Debian revision (default: 1)
#   OUTPUT_DIR         output directory (default: <repo>/dist)
#   OBJDUMP            objdump binary to use (default: objdump)
#
# Requires cargo, dpkg-deb, and objdump (binutils). Build on the oldest
# supported glibc baseline: Ubuntu 22.04 (2.35) covers Debian 12/13 and
# Ubuntu 22.04/24.04+.

set -euo pipefail
umask 022

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd -P)"
OUTPUT_DIR="${OUTPUT_DIR:-${ROOT}/dist}"
REVISION="${DEB_REVISION:-1}"
ARCH=""
TARGET=""
BUILD=1

while [[ $# -gt 0 ]]; do
  case "$1" in
    --no-build) BUILD=0; shift ;;
    --arch) ARCH="$2"; shift 2 ;;
    --target) TARGET="$2"; shift 2 ;;
    -h|--help) sed -n '2,15p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "Unknown option: $1" >&2; exit 1 ;;
  esac
done

cd "$ROOT"

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
[[ -n "$VERSION" ]] || { echo "Could not read version from Cargo.toml" >&2; exit 1; }

if [[ -z "$ARCH" ]]; then
  if [[ -n "$TARGET" ]]; then
    case "$TARGET" in
      *aarch64*) ARCH=arm64 ;;
      *x86_64*) ARCH=amd64 ;;
      *) echo "Set --arch for target $TARGET" >&2; exit 1 ;;
    esac
  else
    ARCH="$(dpkg --print-architecture)"
  fi
fi

if [[ "$BUILD" == "1" ]]; then
  if [[ -n "$TARGET" ]]; then
    cargo build --release --locked --target "$TARGET"
  else
    cargo build --release --locked
  fi
fi

BIN="${ROOT}/target/release/dcli"
if [[ -n "$TARGET" ]]; then
  BIN="${ROOT}/target/${TARGET}/release/dcli"
fi
[[ -x "$BIN" ]] || { echo "Binary not found: $BIN" >&2; exit 1; }

OBJDUMP="${OBJDUMP:-objdump}"
command -v "$OBJDUMP" >/dev/null || {
  echo "$OBJDUMP not found (install binutils)" >&2
  exit 1
}

# Derive the minimum glibc version from the binary's versioned symbols.
GLIBC_MIN="$("$OBJDUMP" -T "$BIN" 2>/dev/null \
  | grep -o 'GLIBC_[0-9.]*' \
  | sed 's/^GLIBC_//' \
  | sort -Vu \
  | tail -1 || true)"
DEPENDS="libgcc-s1, sudo"
if [[ -n "$GLIBC_MIN" ]]; then
  DEPENDS="libc6 (>= ${GLIBC_MIN}), ${DEPENDS}"
fi

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT

install -Dm755 "$BIN" "$STAGE/usr/bin/dcli"
install -Dm644 "$ROOT/_dcli" "$STAGE/usr/share/zsh/vendor-completions/_dcli"
install -Dm644 "$ROOT/LICENSE" "$STAGE/usr/share/doc/dcli/copyright"
gzip -9n -c "$ROOT/README.md" > "$STAGE/usr/share/doc/dcli/README.md.gz"
chmod 0644 "$STAGE/usr/share/doc/dcli/README.md.gz"

SIZE="$(du -sk "$STAGE" | cut -f1)"
mkdir -p "$STAGE/DEBIAN"
cat > "$STAGE/DEBIAN/control" <<EOF
Package: dcli
Version: ${VERSION}-${REVISION}
Architecture: ${ARCH}
Maintainer: Don <theblackdonatello@gmail.com>
Installed-Size: ${SIZE}
Depends: ${DEPENDS}
Recommends: fzf
Suggests: flatpak, timeshift | snapper, xdg-utils, git
Section: admin
Priority: optional
Homepage: https://gitlab.com/theblackdon/dcli
Description: declarative package management CLI for Linux
 dcli lets you declare packages, services, and configuration in YAML, Lua,
 or Nix, then sync a machine to match. It supports pacman, apt, dnf, AUR,
 Flatpak, and Nix package sources.
EOF

(
  cd "$STAGE"
  find usr -type f -print0 | sort -z | xargs -0 md5sum > DEBIAN/md5sums
)
chmod 0644 "$STAGE/DEBIAN/control" "$STAGE/DEBIAN/md5sums"

mkdir -p "$OUTPUT_DIR"
DEB="${OUTPUT_DIR}/dcli_${VERSION}-${REVISION}_${ARCH}.deb"
dpkg-deb --build --root-owner-group "$STAGE" "$DEB"
echo "Built: $DEB"

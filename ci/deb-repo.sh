#!/usr/bin/env bash
# Rebuild the flat APT repo metadata in <repo-dir>, keeping the newest
# $KEEP_DEBS packages and removing older ones.
set -euo pipefail

repo_dir="${1:?usage: deb-repo.sh <repo-dir>}"
keep="${KEEP_DEBS:-4}"
architectures="${DEB_ARCHITECTURES:-amd64}"

command -v apt-ftparchive >/dev/null || {
    echo "deb-repo.sh: apt-ftparchive not found (install apt-utils)" >&2
    exit 1
}

cd "$repo_dir"
shopt -s nullglob
mapfile -t debs < <(ls -1t dcli_*.deb 2>/dev/null || true)

if ((${#debs[@]} == 0)); then
    echo "deb-repo.sh: no dcli .deb packages found in $repo_dir" >&2
    exit 1
fi

if ((${#debs[@]} > keep)); then
    echo "Pruning $(( ${#debs[@]} - keep )) old build(s):"
    printf '  %s\n' "${debs[@]:keep}"
    rm -f "${debs[@]:keep}"
fi

apt-ftparchive packages . > Packages
gzip -9nc Packages > Packages.gz
apt-ftparchive \
    -o APT::FTPArchive::Release::Origin=dcli \
    -o APT::FTPArchive::Release::Label=dcli \
    -o APT::FTPArchive::Release::Suite=stable \
    -o APT::FTPArchive::Release::Codename=stable \
    -o APT::FTPArchive::Release::Architectures="$architectures" \
    release . > Release
chmod 0644 Packages Packages.gz Release

echo 'APT repo rebuilt:'
grep -E '^(Package|Version|Architecture|Filename):' Packages

#!/usr/bin/env bash
# Verify the published APT repo installs on the current Debian/Ubuntu system.
# Run as root inside a disposable container.
set -euo pipefail

server="${1:?usage: smoke-deb.sh <repo-url>}"
server="${server%/}"

if [ "$EUID" -ne 0 ]; then
    echo "smoke-deb.sh: run as root (or with sudo)" >&2
    exit 1
fi

code="$(curl -sS -o /dev/null -w '%{http_code}' "$server/Release")"
if [ "$code" != "200" ]; then
    echo ">> REPO NOT PUBLIC: $server/Release returned HTTP $code" >&2
    echo ">> Check GitLab Pages access control (Pages -> Everyone)." >&2
    exit 1
fi

echo "deb [trusted=yes] $server ./" > /etc/apt/sources.list.d/dcli.list
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq --no-install-recommends dcli
dcli --version
echo '>> APT SMOKE TEST PASSED'

#!/bin/sh
# repo.sh: the package repository, signed in the build VM (buildvm.sh, started) with the key
# make-key.sh made there: build/pkg/*.pkg into /build/repo/${ABI}/latest/All/, `pkg repo`
# with /usr/local/etc/ssl/ferrowall/repo.key, and the signed tree copied back to build/repo/.
# The key never leaves the VM.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
DIR=${BUILDVM_DIR:-$HOME/vm/freebsd-build}
SHARE=$DIR/share
# VM <seconds>, the command on stdin (one line, as the build VM's serial console takes it).
VM() { sh "$ROOT/tools/package/buildvm.sh" run "$1" "$(cat)"; }

ls "$ROOT"/build/pkg/ferrowall-*.pkg >/dev/null 2>&1 || { echo "repo: no package in build/pkg (run build.sh)" >&2; exit 2; }
rm -rf "$SHARE/pkg" "$SHARE/repo"
mkdir -p "$SHARE/pkg"
cp "$ROOT"/build/pkg/ferrowall-*.pkg "$SHARE/pkg/"
VM 300 <<'GUEST'
mountpoint=$(mount -t p9fs | wc -l); [ "$mountpoint" -gt 0 ] || mount -t p9fs share /share; K=/usr/local/etc/ssl/ferrowall/repo.key; [ -f "$K" ] || { echo "repo: no signing key in the VM (run make-key.sh)" >&2; exit 2; }; R=/build/repo/$(pkg config abi)/latest; rm -rf /build/repo && mkdir -p "$R/All" && cp /share/pkg/ferrowall-*.pkg "$R/All/" && pkg repo -q "$R" "$K" && cp -R /build/repo /share/repo
GUEST
rm -rf "$ROOT/build/repo"
cp -R "$SHARE/repo" "$ROOT/build/repo"
rm -rf "$SHARE/repo" "$SHARE/pkg"
find "$ROOT/build/repo" -type f | sed "s|^$ROOT/||" | sort

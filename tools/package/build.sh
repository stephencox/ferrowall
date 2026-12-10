#!/bin/sh
# build.sh <tag>: www/ferrowall built by poudriere in the build VM (buildvm.sh, started):
# the tag's distfiles (distfiles.sh) into poudriere's distfiles cache, port/ as the overlay's
# www/ferrowall, `poudriere bulk`, and the package copied back to build/pkg/. Everything
# crosses through the VM's 9p share. `build.sh <tag> sums` instead regenerates the port's
# Makefile.crates and distinfo in the VM (fetching the crates) and copies them into port/.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
DIR=${BUILDVM_DIR:-$HOME/vm/freebsd-build}
SHARE=$DIR/share
TAG=${1:-}
[ -n "$TAG" ] || { echo "usage: build.sh <tag> [sums]" >&2; exit 2; }
# VM <seconds>, the command on stdin (one line, as the build VM's serial console takes it).
VM() { sh "$ROOT/tools/package/buildvm.sh" run "$1" "$(cat)"; }

rm -rf "$SHARE/distfiles" "$SHARE/port" "$SHARE/pkg"
sh "$ROOT/tools/package/distfiles.sh" "$TAG" "$SHARE/distfiles"
cp -R "$ROOT/port" "$SHARE/port"
VM 120 <<'GUEST'
mountpoint=$(mount -t p9fs | wc -l); [ "$mountpoint" -gt 0 ] || mount -t p9fs share /share; cp /share/distfiles/* /usr/local/poudriere/distfiles/ && rm -rf /build/overlay/www/ferrowall && cp -R /share/port /build/overlay/www/ferrowall
GUEST

if [ "${2:-}" = sums ]; then
	VM 10800 <<'GUEST'
cd /build/overlay/www/ferrowall && export PORTSDIR=/usr/local/poudriere/ports/default DISTDIR=/usr/local/poudriere/distfiles BATCH=yes && rm -f Makefile.crates distinfo && make cargo-crates | grep -v "^===>" > /tmp/Makefile.crates && mv /tmp/Makefile.crates Makefile.crates && make makesum >/share/makesum.log 2>&1 && make clean >/dev/null && cp Makefile.crates distinfo /share/
GUEST
	cp "$SHARE/Makefile.crates" "$SHARE/distinfo" "$ROOT/port/"
	echo "build: port/Makefile.crates and port/distinfo regenerated"
	exit 0
fi

if ! VM 14400 <<'GUEST'
poudriere bulk -C -j 151amd64 -p default -O ferrowall www/ferrowall > /share/bulk.log 2>&1; status=$?; mkdir -p /share/pkg; cp /usr/local/poudriere/data/packages/151amd64-default/All/ferrowall-*.pkg /share/pkg/ 2>/dev/null; exit $status
GUEST
then
	tail -30 "$SHARE/bulk.log" >&2
	exit 1
fi
mkdir -p "$ROOT/build/pkg"
cp "$SHARE"/pkg/ferrowall-*.pkg "$ROOT/build/pkg/"
ls -l "$ROOT"/build/pkg/

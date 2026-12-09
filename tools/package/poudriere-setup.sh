#!/bin/sh
# poudriere-setup.sh, run as root in the build VM (buildvm.sh): pkg and poudriere; poudriere
# on UFS with build dependencies fetched as packages from FreeBSD's quarterly branch, one
# build at a time; jail 151amd64 (15.1-RELEASE); ports tree `default` (a shallow clone of the
# quarterly branch) and the overlay `ferrowall` (/build/overlay, holding www/ferrowall).
# Run again, it leaves what exists.
set -eu
QUARTER=${QUARTER:-2026Q4}
export ASSUME_ALWAYS_YES=yes
pkg info -e poudriere || pkg install -y poudriere git-lite
mkdir -p /usr/local/poudriere/distfiles /build/overlay/www
cat > /usr/local/etc/poudriere.conf <<CONF
NO_ZFS=yes
FREEBSD_HOST=https://download.FreeBSD.org
RESOLV_CONF=/etc/resolv.conf
BASEFS=/usr/local/poudriere
USE_PORTLINT=no
USE_TMPFS=no
DISTFILES_CACHE=/usr/local/poudriere/distfiles
PACKAGE_FETCH_BRANCH=quarterly
PACKAGE_FETCH_URL=pkg+https://pkg.FreeBSD.org/\${ABI}
PARALLEL_JOBS=1
ALLOW_MAKE_JOBS=yes
CONF
poudriere jail -l -n -q | grep -q -x 151amd64 ||
	poudriere jail -c -j 151amd64 -v 15.1-RELEASE -a amd64 -m http
poudriere ports -l -n -q | grep -q -x default ||
	poudriere ports -c -p default -m git+https -B "$QUARTER" -D
poudriere ports -l -n -q | grep -q -x ferrowall ||
	poudriere ports -c -p ferrowall -m null -M /build/overlay
poudriere jail -l
poudriere ports -l

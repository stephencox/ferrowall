#!/bin/sh
# make-key.sh: the package repository's signing key, made once, in the build VM (buildvm.sh,
# started): /usr/local/etc/ssl/ferrowall/repo.key (RSA 4096, root, 0600). Only its public
# half leaves the VM, as tools/package/ferrowall.pub. Stephen runs it; it refuses to replace
# a key that exists, since every installed box trusts the old one.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
DIR=${BUILDVM_DIR:-$HOME/vm/freebsd-build}
PUB=$ROOT/tools/package/ferrowall.pub
VM() { sh "$ROOT/tools/package/buildvm.sh" run "$@"; }

[ ! -e "$PUB" ] || { echo "make-key: $PUB exists; the key is made already" >&2; exit 1; }
VM 60 'mountpoint=$(mount -t p9fs | wc -l); [ "$mountpoint" -gt 0 ] || mount -t p9fs share /share'
VM 120 'K=/usr/local/etc/ssl/ferrowall/repo.key; if [ -e "$K" ]; then echo "make-key: $K exists in the VM" >&2; exit 1; fi; install -d -o root -g wheel -m 0700 /usr/local/etc/ssl/ferrowall && (umask 077; openssl genrsa -out "$K" 4096 2>/dev/null) && chmod 0600 "$K" && openssl rsa -in "$K" -pubout -out /share/ferrowall.pub 2>/dev/null'
mv "$DIR/share/ferrowall.pub" "$PUB"
head -1 "$PUB"
echo "make-key: the public half is $PUB; the private half stays in the VM"

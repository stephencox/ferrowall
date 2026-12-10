#!/bin/sh
# record.sh [--ssh-port <port>] <version>: the verified manifest of an OPNsense version, the
# SHA-256 of every file the update guard tracks, read from a stock box over SSH (the
# throwaway by default, freshly reset: nothing seeded or deployed) into
# crates/ferrowall-api/guard/<version>.json. The box must run that version.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
PORT=10122
if [ "${1:-}" = "--ssh-port" ]; then
	PORT=$2
	shift 2
fi
VERSION=${1:?usage: record.sh [--ssh-port <port>] <version>}
ssh_box() { sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR -o ConnectTimeout=5 "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
# The trees in TRACKED (crates/ferrowall-api/src/guard/manifest.rs), and the box's version.
ssh_box -p "$PORT" root@127.0.0.1 sh > "$WORK/sums" <<'REMOTE'
cd /usr/local
sed -n 's/.*"product_version": *"\([^"]*\)".*/version \1/p' opnsense/version/core
{
	find opnsense/mvc/app/controllers opnsense/mvc/app/models -type f \( -name '*.php' -o -name '*.xml' \)
	find opnsense/mvc/app/views -type f -name '*.volt'
	find www -maxdepth 1 -type f -name '*.php'
} | sort | xargs sha256 -r
REMOTE
node "$ROOT/tools/guard/record.mjs" "$VERSION" < "$WORK/sums" > "$WORK/manifest.json"
mv "$WORK/manifest.json" "$ROOT/crates/ferrowall-api/guard/$VERSION.json"
echo "recorded $(grep -c '": "' "$ROOT/crates/ferrowall-api/guard/$VERSION.json") files for $VERSION"

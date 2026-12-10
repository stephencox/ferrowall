#!/bin/sh
# test_port.sh: the www/ferrowall port checked without FreeBSD: its version is Cargo's, every
# helper is installed and listed, the rc script parses and names its settings, configd's
# actions run it, distinfo names the version's distfiles, and the repository's public key is
# one while no private key is tracked. One `ok:` or `not ok:` line per check; exit 1 when any failed.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
PORT=$ROOT/port
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
failed=0
check() {
	if [ "$2" = 1 ]; then echo "ok: $1"; else echo "not ok: $1" && failed=1; fi
}

# "the port's version is Cargo's"
cargo=$(awk '/^\[workspace.package\]/ { in_ws = 1; next } /^\[/ { in_ws = 0 } in_ws && /^version *=/ { gsub(/[" ]/, "", $3); print $3 }' "$ROOT/Cargo.toml")
port=$(awk -F= '/^DISTVERSION=/ { gsub(/[ \t]/, "", $2); print $2 }' "$PORT/Makefile" 2>/dev/null || true)
[ -n "$cargo" ] && [ "$cargo" = "$port" ] && r=1 || r=0
check "the port's version is Cargo's ($cargo, port ${port:-none})" "$r"

# "every helper is installed and listed"
r=1
for file in "$PORT"/files/ferrowall-*.php; do
	grep -q -x "ferrowall/libexec/$(basename "$file")" "$PORT/pkg-plist" 2>/dev/null || { r=0; echo "  not listed: $(basename "$file")"; }
done
for entry in $(grep '^ferrowall/libexec/' "$PORT/pkg-plist" 2>/dev/null || true); do
	[ -f "$PORT/files/$(basename "$entry")" ] || { r=0; echo "  listed, no file: $entry"; }
done
grep -q '^ferrowall/libexec/' "$PORT/pkg-plist" 2>/dev/null || r=0
check "every helper is installed and listed" $r

# "the rc script parses and names its settings"
r=0
if [ -f "$PORT/files/ferrowall.in" ]; then
	sed 's|%%PREFIX%%|/usr/local|g' "$PORT/files/ferrowall.in" > "$WORK/ferrowall"
	listen_default=$(cat <<'RC'
: "${ferrowall_listen:=0.0.0.0:8443}"
RC
)
	if sh -n "$WORK/ferrowall" &&
		grep -q '^rcvar=ferrowall_enable$' "$WORK/ferrowall" &&
		grep -q -F "$listen_default" "$WORK/ferrowall" &&
		grep -q -F -- '--ui /usr/local/ferrowall/ui' "$WORK/ferrowall"; then
		r=1
	fi
fi
check "the rc script parses and names its settings" $r

# "configd's actions run the rc script"
r=1
for verb in start stop restart status; do
	awk -v s="[$verb]" '$0 == s { in_s = 1; next } /^\[/ { in_s = 0 } in_s' "$PORT/files/actions_ferrowall.conf" > "$WORK/$verb"
	grep -q -x "command:/usr/local/etc/rc.d/ferrowall one$verb" "$WORK/$verb" || { r=0; echo "  [$verb] doesn't run the rc script"; }
	# configd answers "Execute error" for a non-zero exit unless errors:no: "not running"
	# and "not bound" would be lost.
	grep -q -x "errors:no" "$WORK/$verb" || { r=0; echo "  [$verb] hides the rc script's answer"; }
done
for helper in configure crash trust backup interfaces openvpn ipsec opendns vouchers; do
	grep -q -x "\[$helper\]" "$PORT/files/actions_ferrowall.conf" || { r=0; echo "  [$helper] is gone"; }
done
check "configd's actions run the rc script" $r

# "distinfo names the version's distfiles"
r=1
for file in "ferrowall-$port.tar.gz" "ferrowall-ui-$port.tar.gz"; do
	for kind in SHA256 SIZE; do
		grep -q "^$kind ($file) = " "$PORT/distinfo" 2>/dev/null || { r=0; echo "  no $kind for $file"; }
	done
done
check "distinfo names the version's distfiles" $r

# "ferrowall.pub is a public key, and no private key is tracked anywhere in the tree": the
# repository's signing key stays in the build VM; known-test-keys.txt lists the placeholders
# and lab test keys that are allowed.
r=1
head -1 "$ROOT/tools/package/ferrowall.pub" 2>/dev/null | grep -q -x -e '-----BEGIN PUBLIC KEY-----' || { r=0; echo "  tools/package/ferrowall.pub isn't a public key"; }
for file in $(git -C "$ROOT" grep -l -E -e '-----BEGIN [A-Z ]*PRIVATE KEY-----' -- . 2>/dev/null || true); do
	cut -f1 "$ROOT/tools/package/known-test-keys.txt" | grep -q -x -F "$file" || { r=0; echo "  a private key: $file"; }
done
check "ferrowall.pub is a public key, and no private key is tracked anywhere in the tree" $r

exit "$failed"

#!/bin/sh
# test_port.sh: the www/ferrowall port checked without FreeBSD: its version is Cargo's, every
# helper is installed and listed, the rc script parses and names its settings, configd's
# actions run it, distinfo names the version's distfiles, a configd restart waits for
# configd's pid, and the repository's public key is one while no private key is tracked. One `ok:` or `not ok:` line per check; exit 1 when any failed.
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

# "a configd restart waits for configd's pid": pkg-plist's scripts run as pkg runs them, each
# phase's lines as one sh script with PKG_UPGRADE set in an upgrade (`pkg -o DEBUG_SCRIPTS=true
# upgrade` from 0.4.0 to 0.4.1, 2026-12-14: the old package's @preunexec, then the new one's
# @postexec; a removal runs @preunexec and @postunexec; an install @postexec), with configd,
# the rc script and /var/run as stubs. configd empties its pidfile as it starts and writes its
# pid only later; rc.d/configd's start waits at most 5 s for its socket, so on a slow box a
# restart returns before the pid is there, and a `configd stop` then (OPNsense's own update,
# next in the same pkg run on the gateway) finds no pid, leaves it running, and the start after
# fails to lock the pidfile. The stub configd writes its pid 2 s after a restart returns.
mkdir -p "$WORK/hook/run"
cat > "$WORK/hook/service" <<STUB
#!/bin/sh
echo "\$*" >> "$WORK/hook/calls"
if [ "\$*" = "configd restart" ]; then
	: > "$WORK/hook/run/configd.pid"
	(sleep 2 && echo 4242 > "$WORK/hook/run/configd.pid") > /dev/null 2>&1 &
fi
STUB
cat > "$WORK/hook/ferrowall" <<STUB
#!/bin/sh
case "\$1" in
onestatus) [ -e "$WORK/hook/running" ] ;;
onestop) rm -f "$WORK/hook/running" ;;
onestart | onerestart) touch "$WORK/hook/running" ;;
esac
STUB
chmod +x "$WORK/hook/service" "$WORK/hook/ferrowall"
# `run_hooks <PKG_UPGRADE> <phase>`: the phase's `@<phase>` lines of pkg-plist, with the stubs'
# paths, as one script.
run_hooks() {
	{
		echo "set -- ferrowall"
		sed -n "s/^@$2 //p" "$PORT/pkg-plist" | sed -e "s|/usr/sbin/service|$WORK/hook/service|g" \
			-e "s|%%PREFIX%%/etc/rc.d/ferrowall|$WORK/hook/ferrowall|g" -e "s|/var/run/|$WORK/hook/run/|g"
	} > "$WORK/hook/script"
	if [ -n "$1" ]; then PKG_UPGRADE=$1 sh "$WORK/hook/script"; else sh "$WORK/hook/script"; fi
}
# After a phase: how many configd restarts it made, and whether configd's pid is written.
after() {
	printf '%s restarts, pid %s' "$(grep -c -x 'configd restart' "$WORK/hook/calls" 2>/dev/null || true)" \
		"$([ -s "$WORK/hook/run/configd.pid" ] && echo written || echo missing)"
}
r=1
echo 1 > "$WORK/hook/run/configd.pid"
touch "$WORK/hook/running"
: > "$WORK/hook/calls"
run_hooks true preunexec
run_hooks true postexec
upgrade=$(after)
[ "$upgrade" = "1 restarts, pid written" ] && [ -e "$WORK/hook/running" ] || r=0
: > "$WORK/hook/calls"
run_hooks "" preunexec
run_hooks "" postunexec
removal=$(after)
[ "$removal" = "1 restarts, pid written" ] && [ ! -e "$WORK/hook/running" ] || r=0
: > "$WORK/hook/calls"
run_hooks "" postexec
install=$(after)
[ "$install" = "1 restarts, pid written" ] && [ ! -e "$WORK/hook/running" ] || r=0
check "a configd restart waits for configd's pid (upgrade: $upgrade; removal: $removal; install: $install)" $r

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

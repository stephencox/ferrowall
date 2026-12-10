#!/bin/sh
# test_install.sh [package [published package]]: the www/ferrowall package (build.sh's, by
# default build/pkg/ferrowall-<version>.pkg) on the throwaway VM, reset and started: it
# installs, configd starts it, the guard trusts the box, a taken port fails the start, it
# starts at boot when enabled (the throwaway reboots), a reinstall restarts it, removal leaves
# no service or action, a `pkg upgrade` from the published package (by default the one in
# build/repo/) restarts it, a removal and a later install leave it stopped (also after the
# published package was removed), and config.xml is what it was. One `ok:` or `not ok:` line per check; exit 1 when
# any failed. Throwaway only: it reboots the box. 8443 is reached through an SSH tunnel.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
VERSION=$(awk -F= '/^DISTVERSION=/ { gsub(/[ \t]/, "", $2); print $2 }' "$ROOT/port/Makefile")
REVISION=$(awk -F= '/^PORTREVISION=/ { gsub(/[ \t]/, "", $2); print $2 }' "$ROOT/port/Makefile")
PKGVERSION=$VERSION${REVISION:+_$REVISION}
PKG=${1:-$ROOT/build/pkg/ferrowall-$PKGVERSION.pkg}
# The first published package in build/repo/, if any.
published_pkg() {
	for file in "$ROOT"/build/repo/*/latest/All/ferrowall-*.pkg; do
		if [ -e "$file" ]; then echo "$file"; return; fi
	done
}
OLD=${2:-$(published_pkg)}
PORT=${SSH_PORT:-10122}
TUNNEL=${TUNNEL_PORT:-10845}
ssh_box() { sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR -o ConnectTimeout=5 "$@"; }
scp_box() { sshpass -e scp -q -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR -o ConnectTimeout=5 "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"
URL=https://127.0.0.1:$TUNNEL
WORK=$(mktemp -d)
tunnel_pid=
close_tunnel() {
	if [ -n "$tunnel_pid" ]; then
		kill "$tunnel_pid" 2>/dev/null || true
		wait "$tunnel_pid" 2>/dev/null || true
		tunnel_pid=
	fi
}
trap 'close_tunnel; rm -rf "$WORK"' EXIT
[ -f "$PKG" ] || { echo "test_install: no package at $PKG (run build.sh)" >&2; exit 2; }
[ -n "$OLD" ] && [ -f "$OLD" ] || { echo "test_install: no published package (build/repo/, or the second argument)" >&2; exit 2; }

failed=0
check() {
	if [ "$2" = 1 ]; then echo "ok: $1"; else echo "not ok: $1" && failed=1; fi
}
# A command on the box (its text as one argument).
box() { echo "$1" | ssh_box -p "$PORT" root@127.0.0.1 sh; }
# A script on the box (on stdin).
box_sh() { ssh_box -p "$PORT" root@127.0.0.1 sh; }
put() { scp_box -P "$PORT" "$1" "root@127.0.0.1:$2"; }
# Until the box answers over SSH: 120 tries, 5 s apart.
wait_for_box() {
	tries=0
	until box true 2>/dev/null; do
		tries=$((tries + 1))
		[ "$tries" -lt 120 ] || return 1
		sleep 5
	done
}
open_tunnel() {
	sshpass -e ssh -N -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR -o ConnectTimeout=5 -o ExitOnForwardFailure=yes -L "127.0.0.1:$TUNNEL:127.0.0.1:8443" -p "$PORT" root@127.0.0.1 </dev/null >/dev/null 2>&1 &
	tunnel_pid=$!
	sleep 2
}
# The HTTP status of a GET (000 when nothing answers).
status() { curl -sk -o /dev/null -w '%{http_code}' --max-time 5 "$URL$1" || true; }
# Until 8443 answers through the tunnel: `$1` tries, 1 s apart.
answers() {
	tries=0
	while [ "$tries" -lt "$1" ]; do
		[ "$(status /)" != 000 ] && return 0
		sleep 1
		tries=$((tries + 1))
	done
	return 1
}
# Signed in as root through the login form, as a person would: the form's CSRF field and the
# stock field names. The session cookie lands in $WORK/cookies.
sign_in() {
	rm -f "$WORK/cookies"
	curl -sk -c "$WORK/cookies" -b "$WORK/cookies" "$URL/" > "$WORK/login.html"
	field=$(sed -n 's/.*<input type="hidden" name="\([^"]*\)" value="\([^"]*\)".*/\1=\2/p' "$WORK/login.html" | head -1)
	curl -sk -c "$WORK/cookies" -b "$WORK/cookies" -o /dev/null --data "$field" \
		--data-urlencode usernamefld=root --data-urlencode "passwordfld=$SSHPASS" --data login=1 "$URL/"
}
ferrowall_pid() { box 'cat /var/run/ferrowall.pid 2>/dev/null' || true; }
# "left" when the upgrade marker the package scripts pass between them is still there.
marker() { box '[ -e /var/run/ferrowall.upgrade ] && echo left; true' 2>/dev/null || true; }
# config.xml without what every save changes.
config() { box "sed -e '/<revision>/,/<\/revision>/d' -e '/persisted_at/d' /conf/config.xml"; }

wait_for_box || { echo "test_install: the throwaway doesn't answer on SSH port $PORT" >&2; exit 2; }
config > "$WORK/config.before"

# "the package installs"
put "$PKG" /root/ferrowall.pkg
box 'pkg add /root/ferrowall.pkg' > "$WORK/add.log" 2>&1 || true
version=$(box '/usr/local/ferrowall/bin/ferrowall --version' 2>/dev/null || true)
state=$(box 'configctl ferrowall status' 2>&1 || true)
r=0
case "$version" in *"$VERSION"*) case "$state" in *"not running"*) r=1 ;; esac ;; esac
check "the package installs (--version: ${version:-none}; status: $state)" $r
[ "$r" = 1 ] || sed 's/^/  /' "$WORK/add.log"

# "configd starts it"
box 'configctl ferrowall start' > "$WORK/start.log" 2>&1 || true
open_tunnel
r=0
if answers 10; then
	root=$(status /)
	sign_in
	dashboard=$(curl -sk -b "$WORK/cookies" "$URL/ui/core/dashboard" || true)
	case "$root" in 200 | 30?) case "$dashboard" in *'<meta name="csrf-token" content="'?*) r=1 ;; esac ;; esac
fi
check "configd starts it (/: ${root:-000})" $r
[ "$r" = 1 ] || sed 's/^/  /' "$WORK/start.log"

# "the guard trusts the box"
# The installed version is one ferrowall was verified against, and no page is read-only.
guard=$(curl -sk -b "$WORK/cookies" "$URL/ferrowall/shell" | jq -c '.guard | {installed, verified, readonly}' 2>/dev/null || true)
r=0
trusted=$(echo "$guard" | jq '.installed as $installed | (.verified | index($installed)) != null and (.readonly | length) == 0' 2>/dev/null || true)
[ "$trusted" = true ] && r=1
check "the guard trusts the box ($guard)" $r
close_tunnel

# "a taken port fails the start"
box 'configctl ferrowall stop' >/dev/null 2>&1 || true
box '(nc -l 8443 >/dev/null 2>&1 &); sleep 1'
taken=$(box 'configctl ferrowall start' 2>&1 || true)
state=$(box 'configctl ferrowall status' 2>&1 || true)
left=$(box 'pgrep -x ferrowall' 2>/dev/null || true)
box_sh <<'GUEST'
for pid in $(sockstat -4 -l -P tcp -p 8443 | awk '$2 == "nc" { print $3 }'); do kill "$pid"; done
GUEST
r=0
case "$taken" in *"not bound"*) case "$state" in *"not running"*) [ -z "$left" ] && r=1 ;; esac ;; esac
check "a taken port fails the start (start: $(echo "$taken" | tail -1); left: ${left:-none})" $r

# "it starts at boot when enabled"
box 'sysrc -f /etc/rc.conf.d/ferrowall ferrowall_enable=YES' >/dev/null
box 'shutdown -r now' >/dev/null 2>&1 || true
sleep 30
r=0
if wait_for_box; then
	open_tunnel
	answers 60 && r=1
	close_tunnel
fi
check "it starts at boot when enabled" $r

# "a reinstall restarts it"
before=$(ferrowall_pid)
box 'pkg add -f /root/ferrowall.pkg' > "$WORK/upgrade.log" 2>&1 || true
after=$(ferrowall_pid)
open_tunnel
r=0
if [ -n "$before" ] && [ -n "$after" ] && [ "$before" != "$after" ] && answers 10; then r=1; fi
close_tunnel
check "a reinstall restarts it (pid ${before:-none} -> ${after:-none})" $r
[ "$r" = 1 ] || sed 's/^/  /' "$WORK/upgrade.log"

# "removal leaves no service and no action"
box 'pkg delete -y ferrowall; rm -f /root/ferrowall.pkg' > "$WORK/delete.log" 2>&1 || true
listening=$(box 'sockstat -4 -6 -l -P tcp -p 8443 | sed 1d' 2>/dev/null || true)
files=$(box_sh 2>/dev/null <<'GUEST' || true
for f in /usr/local/ferrowall/bin /usr/local/ferrowall/libexec /usr/local/etc/rc.d/ferrowall /usr/local/opnsense/service/conf/actions.d/actions_ferrowall.conf; do [ -e "$f" ] && echo "$f"; done; true
GUEST
)
state=$(box 'configctl ferrowall status' 2>&1 || true)
r=0
if [ -z "$listening" ] && [ -z "$files" ]; then
	case "$state" in *"Action not allowed or missing"*) r=1 ;; esac
fi
check "removal leaves no service and no action (status: $state)" $r
[ -z "$listening" ] || echo "  still listening: $listening"
[ -z "$files" ] || echo "  left: $files"

# "an upgrade from the published package restarts it"
# The way a box upgrades: `pkg upgrade` from a repository (file://, so nothing leaves the
# box), with the published package installed and running.
put "$OLD" /root/ferrowall-old.pkg
put "$PKG" /root/ferrowall.pkg
box 'pkg add /root/ferrowall-old.pkg && configctl ferrowall start' > "$WORK/old.log" 2>&1 || true
before=$(ferrowall_pid)
box 'rm -rf /root/up && mkdir -p /root/up/repo/All /root/up/conf && cp /root/ferrowall.pkg /root/up/repo/All/ && pkg repo -q /root/up/repo && echo "up: { url: \"file:///root/up/repo\", enabled: yes }" > /root/up/conf/up.conf && pkg -R /root/up/conf upgrade -y -r up ferrowall' > "$WORK/pkgupgrade.log" 2>&1 || true
after=$(ferrowall_pid)
installed=$(box 'pkg query %v ferrowall' 2>/dev/null || true)
left=$(marker)
open_tunnel
r=0
if [ "$installed" = "$PKGVERSION" ] && [ -n "$before" ] && [ -n "$after" ] && [ "$before" != "$after" ] && [ -z "$left" ] && answers 10; then r=1; fi
close_tunnel
check "an upgrade from the published $(basename "$OLD") restarts it (version ${installed:-none}; pid ${before:-none} -> ${after:-none}; marker ${left:-gone})" $r
[ "$r" = 1 ] || sed 's/^/  /' "$WORK/old.log" "$WORK/pkgupgrade.log"

# "a removal and a later install leave it stopped"
# Removed while running, installed again with no reboot between: stopped, as a first install.
box 'pkg delete -y ferrowall && pkg add /root/ferrowall.pkg' > "$WORK/readd.log" 2>&1 || true
state=$(box 'configctl ferrowall status' 2>&1 || true)
left=$(marker)
r=0
case "$state" in *"not running"*) [ -z "$left" ] && r=1 ;; esac
check "a removal and a later install leave it stopped (status: $state; marker ${left:-gone})" $r

# "after the published package was removed, an install leaves it stopped"
# The published package may mark any removal of a running ferrowall as an upgrade; this
# package's install takes no such stale mark for one.
box 'pkg delete -y ferrowall; pkg add /root/ferrowall-old.pkg && configctl ferrowall start; pkg delete -y ferrowall; pkg add /root/ferrowall.pkg' > "$WORK/stale.log" 2>&1 || true
state=$(box 'configctl ferrowall status' 2>&1 || true)
left=$(marker)
r=0
case "$state" in *"not running"*) [ -z "$left" ] && r=1 ;; esac
check "after the published package was removed, an install leaves it stopped (status: $state; marker ${left:-gone})" $r
box 'pkg delete -y ferrowall; rm -rf /root/up /root/ferrowall.pkg /root/ferrowall-old.pkg /var/run/ferrowall.upgrade' > "$WORK/cleanup.log" 2>&1 || true

# "config.xml unchanged"
config > "$WORK/config.after"
r=0
diff -u "$WORK/config.before" "$WORK/config.after" > "$WORK/config.diff" && r=1
check "config.xml unchanged" $r
[ "$r" = 1 ] || head -40 "$WORK/config.diff" | sed 's/^/  /'

exit "$failed"

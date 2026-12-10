#!/bin/sh
# compare.sh <state> [--out <dir>]: the parity runs for one state on the throwaway, as
# tools/release/README.md step 6 lists them (state.sh built it): the state's pages, the menus
# for root, limited and deutsch (golden), and its API sets, each from a fresh copy of the box's
# config.xml (--verify-config). One line per run, then `compare <state>: ok` or
# `compare <state>: FAILED (<runs>)`, exiting 1 when any run failed.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
PARITY=$ROOT/tools/parity
PORT=${SSH_PORT:-10122}
ssh_box() { sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR -o ConnectTimeout=5 "$@"; }
scp_box() { sshpass -e scp -q -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR -o ConnectTimeout=5 "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"
LIMITED_PASS=${LIMITED_PASS:-limited-pw-1}
PHP_SIDE=http://127.0.0.1:10540
RUST_SIDE=http://127.0.0.1:10544
STATE=${1:-}
OUT=$PARITY/out/release-$STATE
if [ "${2:-}" = "--out" ]; then OUT=$3; fi

# Each state's own sets, and the pages it compares again (prefixes of pages.json's URLs).
own_sets() {
	case $1 in
	rules) echo "firewall firewall-saves nat-validation" ;;
	vpn) echo vpn ;;
	unbound) echo services ;;
	dhcp | dnsmasq | ntp | monit | ids | portal | power | netflow) echo "$1" ;;
	health) echo reporting ;;
	esac
}
pages_of() {
	case $1 in
	golden) echo / ;;
	rules) echo /ui/firewall /firewall_ ;;
	vpn) echo /ui/ipsec /ui/openvpn /ui/wireguard /ui/core/dashboard ;;
	unbound) echo /ui/unbound ;;
	dhcp) echo /ui/kea /ui/dhcrelay /ui/radvd ;;
	dnsmasq) echo /ui/dnsmasq ;;
	ntp) echo /ui/ntpd /services_ntpd ;;
	monit) echo /ui/monit ;;
	ids) echo /ui/ids ;;
	portal) echo /ui/captiveportal ;;
	power) echo /ui/core/reboot /ui/core/halt /ui/unbound/general ;;
	health) echo /ui/diagnostics/traffic /ui/diagnostics/systemhealth ;;
	netflow) echo /ui/diagnostics/netflow /ui/diagnostics/networkinsight ;;
	esac
}
STATES="golden rules vpn unbound dhcp dnsmasq ntp monit ids portal power health netflow"
case " $STATES " in
*" $STATE "*) ;;
*)
	echo "usage: compare.sh <$(echo "$STATES" | tr ' ' '|')> [--out <dir>]" >&2
	exit 2
	;;
esac

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$OUT"
box() { echo "$1" | ssh_box -p "$PORT" root@127.0.0.1 sh; }
# Root's API key, as http_setup.php left it on the box: kept in the work directory only.
box 'cat /tmp/golden-http-keys.json' > "$WORK/keys.json"
root_key_js=$(cat <<'JS'
const k = JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")).root; process.stdout.write(`${k.key}:${k.secret}`)
JS
)
node -e "$root_key_js" "$WORK/keys.json" > "$WORK/root.key"
chmod 600 "$WORK/root.key"

failed=""
run() {
	name=$1
	shift
	if (cd "$PARITY" && "$@") > "$OUT/$name.log" 2>&1; then
		echo "$name: ok"
	else
		echo "$name: FAILED (see $OUT/$name.log)"
		failed="$failed $name"
	fi
}

# The pages, never the firmware check: it reaches OPNsense's mirror (the box resolves through
# the VM's network), and nothing on the throwaway may. Golden runs every other page with the
# linked files; another state its own pages (a partial run, without them). The pages chosen
# are the positional parameters.
NEVER="/ui/core/firmware#checkupdate"
if [ "$STATE" = golden ]; then
	set -- --except "$NEVER"
else
	set --
	set -f
	for url in $(grep -o '"/[^"]*"' "$PARITY/pages.json" | tr -d '"'); do
		[ "$url" = "$NEVER" ] && continue
		for prefix in $(pages_of "$STATE"); do
			case $url in "$prefix"*) set -- "$@" --only "$url" && break ;; esac
		done
	done
	set +f
	if [ "$#" = 0 ]; then
		echo "compare $STATE: no page of pages.json starts with $(pages_of "$STATE")" >&2
		exit 1
	fi
fi
# A page that differs is new unless known-differences.txt lists it for this state; known
# ones are named, and pass.
(cd "$PARITY" && env PARITY_USER=root PARITY_PASS="$SSHPASS" node bin/parity.mjs --php "$PHP_SIDE" --rust "$RUST_SIDE" \
	--out "$OUT/pages" "$@") > "$OUT/pages.log" 2>&1 && pages_rc=0 || pages_rc=$?
if [ "$pages_rc" = 0 ]; then
	echo "pages: ok"
else
	# The report's failing pages: `<key> <url> DIFF|NOT CAPTURED` and `<url> FILE DIFF`.
	differing=$(awk '/^[0-9]+ .* (DIFF|NOT CAPTURED)$/ { print $2 } /^\/.* FILE DIFF$/ { print $1 }' "$OUT/pages.log")
	known="" new=""
	for url in $differing; do
		if grep -v '^#' "$ROOT/tools/release/known-differences.txt" | grep -q -x -F "$STATE $url"; then
			known="$known $url"
		else
			new="$new $url"
		fi
	done
	if [ -n "$differing" ] && [ -z "$new" ]; then
		echo "pages: ok (known:$known)"
	else
		echo "pages: FAILED (new:${new:- none named, the run itself failed}; see $OUT/pages.log)"
		failed="$failed pages"
	fi
fi

# The menus, with the users' own passwords.
if [ "$STATE" = golden ]; then
	run menu-root env PARITY_USER=root PARITY_PASS="$SSHPASS" node bin/menu.mjs --php "$PHP_SIDE" --rust "$RUST_SIDE"
	for user in limited deutsch; do
		run "menu-$user" env PARITY_USER=$user PARITY_PASS="$LIMITED_PASS" node bin/menu.mjs --php "$PHP_SIDE" --rust "$RUST_SIDE"
	done
fi

# The API sets: golden's are every set no other state owns, trust-ca-seed first on the PHP side
# (it adds the CAs the trust sets read, so changes the config on purpose).
api() {
	name=$1
	shift
	scp_box -P "$PORT" root@127.0.0.1:/conf/config.xml "$WORK/verified.xml"
	run "api-$name" env PARITY_USER=root PARITY_PASS="$SSHPASS" node bin/api.mjs --php "$PHP_SIDE" --rust "$RUST_SIDE" \
		--set "sets/$name.json" --out "$OUT/api-$name" --ssh-port "$PORT" \
		--api-key-file "$WORK/root.key" "$@"
}
if [ "$STATE" = golden ]; then
	owned=""
	for other in $STATES; do owned="$owned $(own_sets "$other")"; done
	# The seed changes the config on purpose, so api.mjs exits 1 on it (its config check): it
	# passed when its calls were all sent.
	scp_box -P "$PORT" root@127.0.0.1:/conf/config.xml "$WORK/verified.xml"
	(cd "$PARITY" && env PARITY_USER=root PARITY_PASS="$SSHPASS" node bin/api.mjs --php "$PHP_SIDE" --rust "$RUST_SIDE" \
		--set sets/trust-ca-seed.json --out "$OUT/api-trust-ca-seed" --ssh-port "$PORT" \
		--api-key-file "$WORK/root.key" --verify-config "$WORK/verified.xml" --side php) \
		> "$OUT/api-trust-ca-seed.log" 2>&1 || true
	if grep -q "^calls: [0-9]* sent to php$" "$OUT/api-trust-ca-seed.log" &&
		grep -q "^config.xml DIFFERS FROM " "$OUT/api-trust-ca-seed.log"; then
		echo "api-trust-ca-seed: ok (sent to PHP; the config changed, as a seed does)"
	else
		echo "api-trust-ca-seed: FAILED (see $OUT/api-trust-ca-seed.log)"
		failed="$failed api-trust-ca-seed"
	fi
	for file in "$PARITY"/sets/*.json; do
		name=$(basename "$file" .json)
		case " $owned trust-ca-seed " in *" $name "*) continue ;; esac
		api "$name" --verify-config "$WORK/verified.xml"
	done
else
	for name in $(own_sets "$STATE"); do
		api "$name" --verify-config "$WORK/verified.xml"
	done
fi

if [ -n "$failed" ]; then
	echo "compare $STATE: FAILED ($(echo "$failed" | sed 's/^ //'))"
	exit 1
fi
echo "compare $STATE: ok"

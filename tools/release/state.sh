#!/bin/sh
# state.sh <state>: one parity state on the throwaway VM, as tools/release/README.md step 6
# lists them: reset and started, the lab users and API keys (http_setup.php), the dashboard
# layouts without Announcements, the state's seeds, the port's helpers, ferrowall deployed,
# and the seeds that must come last. RELEASE_DRY_RUN=1 prints the steps without running them.
# The throwaway's own scripts are the lab's, outside the repo: SCRATCH, DEPLOY.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
G=$ROOT/tools/goldens
SCRATCH=${SCRATCH:-$HOME/vm/opn-26.7/scratch.sh}
DEPLOY=${DEPLOY:-$HOME/vm/opn-26.7/deploy-ferrowall.sh}
PORT=${SSH_PORT:-10122}
ssh_box() { sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR -o ConnectTimeout=5 "$@"; }
scp_box() { sshpass -e scp -q -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR -o ConnectTimeout=5 "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"
LIMITED_PASS=${LIMITED_PASS:-limited-pw-1}
STATES="golden rules vpn unbound dhcp dnsmasq ntp monit ids portal power health netflow"
STATE=${1:-}
case " $STATES " in
*" $STATE "*) ;;
*)
	echo "usage: state.sh <$(echo "$STATES" | tr ' ' '|')>" >&2
	exit 2
	;;
esac

# A step: printed, then run unless this is a dry run.
step() {
	echo "state $STATE: $*"
	[ -n "${RELEASE_DRY_RUN:-}" ] || "$@"
}
# A command on the box (its text as one argument).
box() { echo "$1" | ssh_box -p "$PORT" root@127.0.0.1 sh; }
put() { scp_box -P "$PORT" "$1" "root@127.0.0.1:$2"; }
# Until the box answers `$1`: WAIT_TRIES tries (120, 10 minutes), WAIT_SLEEP seconds apart.
wait_for() {
	tries=0
	until box "$1" 2>/dev/null; do
		tries=$((tries + 1))
		if [ "$tries" -ge "${WAIT_TRIES:-120}" ]; then
			echo "state $STATE: the box didn't answer '$1'" >&2
			exit 1
		fi
		sleep "${WAIT_SLEEP:-5}"
	done
}

step sh "$SCRATCH" reset
step sh "$SCRATCH" start
step wait_for true
step wait_for 'sockstat -4l | grep -q ":8441 "'
step put "$G/http_setup.php" /tmp/golden-http-setup.php
step box "php /tmp/golden-http-setup.php $LIMITED_PASS page-diagnostics-backup-restore > /tmp/golden-http-keys.json"
# Before any browser signs in: no layout with Announcements (its feed reaches out).
step put "$ROOT/tools/release/layouts.php" /tmp/layouts.php
step box "php /tmp/layouts.php $STATE"
lab() { step sh "$G/interfaces_seed.sh" lab; }
case $STATE in
golden)
	lab
	step sh "$ROOT/tools/lab/lab.sh" start
	step put "$ROOT/tools/lab/vm-fixture.php" /usr/local/etc/inc/vm-fixture.php
	step box 'cd /usr/local/etc/inc && php vm-fixture.php'
	;;
rules) step sh "$G/firewall_seed.sh" rules-lab ;;
vpn)
	step sh "$G/ipsec_seed.sh" seed
	step sh "$G/ipsec_seed.sh" lab
	step sh "$G/openvpn_seed.sh" lab
	step sh "$G/wireguard_seed.sh" lab
	;;
unbound) step sh "$G/unbound_seed.sh" lab ;;
dhcp)
	lab
	step sh "$G/dhcp_seed.sh" lab
	;;
dnsmasq)
	lab
	step sh "$G/dhcp_seed.sh" lab-dnsmasq
	;;
ntp | monit | ids | portal)
	lab
	step sh "$G/${STATE}_seed.sh" lab
	;;
esac
# Finishing the wizard: with the trigger left, the stock index.php starts the wizard.
finish_wizard=$(cat <<'PHP'
php -r 'require_once "/usr/local/opnsense/mvc/script/load_phalcon.php"; $c = OPNsense\Core\Config::getInstance(); $o = $c->object(); unset($o->trigger_initial_wizard); $c->save();'
PHP
)
step box "$finish_wizard"
step sh "$ROOT/port/test/configure.sh"
case $STATE in
rules) step box 'configctl filter reload' ;;
vpn)
	step sh "$G/ipsec_seed.sh" start
	step sh "$G/ipsec_seed.sh" status
	step sh "$G/openvpn_seed.sh" start
	step sh "$G/wireguard_seed.sh" start
	;;
unbound | ntp | monit | ids | portal) step sh "$G/${STATE}_seed.sh" start ;;
dhcp)
	step sh "$G/dhcp_seed.sh" start
	step sh "$G/dhcp_seed.sh" leases
	;;
dnsmasq)
	step sh "$G/dhcp_seed.sh" start-dnsmasq
	step sh "$G/dhcp_seed.sh" leases-dnsmasq
	;;
esac
step sh "$DEPLOY"
# After the deploy: a filter reload rewrites Power's /tmp/rules.error; Health's RRD file and
# NetFlow's flows have fixed times.
case $STATE in
power) step sh "$G/power_seed.sh" lab ;;
health) step sh "$G/health_seed.sh" lab ;;
netflow)
	step sh "$G/netflow_seed.sh" lab
	step sh "$G/netflow_seed.sh" data
	;;
esac
echo "state $STATE: ready"

#!/bin/sh
# Re-records the HTTP cases of one box state of recipes.txt on the throwaway VM: resets it
# (~/vm/opn-26.7/scratch.sh), sets the state up with its seed scripts, keeps its config, then
# records each of the state's prefixes with http.sh as a run of its own (without the cases a
# longer prefix claims), the kept config put back before each run.
#
#   sh tools/goldens/rerecord.sh golden               # every prefix of the state
#   sh tools/goldens/rerecord.sh golden auth_user_    # only these
#
# Each run's output goes to $RERECORD_LOGS (default: a new temporary directory, printed).
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
GOLDENS=$ROOT/tools/goldens
STATE=${1:?usage: rerecord.sh STATE [PREFIX...]}
shift
LOGS=${RERECORD_LOGS:-$(mktemp -d)}
ssh_box() { sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR -o ConnectTimeout=5 "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"
guest() {
  ssh_box -p 10122 root@127.0.0.1 sh
}

# Every prefix in recipes.txt, as "state prefix" lines.
recipes() {
  sed 's/#.*//' "$GOLDENS/recipes.txt" | awk 'NF > 1 { for (i = 2; i <= NF; i++) print $1, $i }'
}

if [ "$#" -gt 0 ]; then
  prefixes=$*
else
  prefixes=$(recipes | awk -v state="$STATE" '$1 == state { print $2 }')
fi
[ -n "$prefixes" ] || { echo "no prefixes for state $STATE" >&2; exit 2; }

sh ~/vm/opn-26.7/scratch.sh reset
sh ~/vm/opn-26.7/scratch.sh start
until echo true | guest 2>/dev/null; do sleep 5; done
# The PHP GUI answers once the box has finished booting.
until echo 'sockstat -4l | grep -q ":8441 "' | guest 2>/dev/null; do sleep 5; done

case $STATE in
  # The tests' lab always holds lab.in.xml's interface devices and VIPs.
  golden) sh "$GOLDENS/interfaces_seed.sh" lab ;;
  wireless)
    sh "$GOLDENS/interfaces_seed.sh" lab
    sh "$GOLDENS/interfaces_seed.sh" wireless
    # configd caches `interface list wlan-adapters` for 60 s: an answer from before the
    # radios existed would leave the Wlan model without them.
    sleep 61
    ;;
  firewall) sh "$GOLDENS/firewall_seed.sh" lab ;;
  rules) sh "$GOLDENS/firewall_seed.sh" rules-lab ;;
  openvpn)
    sh "$GOLDENS/openvpn_seed.sh" lab
    sh "$ROOT/port/test/configure.sh"
    sh "$GOLDENS/openvpn_seed.sh" start
    ;;
  ipsec)
    sh "$GOLDENS/ipsec_seed.sh" seed
    sh "$GOLDENS/ipsec_seed.sh" lab
    sh "$ROOT/port/test/configure.sh"
    sh "$GOLDENS/ipsec_seed.sh" start
    ;;
  wireguard)
    sh "$GOLDENS/wireguard_seed.sh" lab
    sh "$GOLDENS/wireguard_seed.sh" start
    ;;
  unbound)
    sh "$GOLDENS/unbound_seed.sh" lab
    sh "$GOLDENS/unbound_seed.sh" start
    ;;
  unbound_stopped) echo 'configctl unbound stop' | guest ;;
  dhcp)
    sh "$GOLDENS/interfaces_seed.sh" lab
    sh "$GOLDENS/dhcp_seed.sh" lab
    sh "$GOLDENS/dhcp_seed.sh" start
    sh "$GOLDENS/dhcp_seed.sh" leases
    ;;
  dnsmasq)
    sh "$GOLDENS/interfaces_seed.sh" lab
    sh "$GOLDENS/dhcp_seed.sh" lab-dnsmasq
    sh "$GOLDENS/dhcp_seed.sh" start-dnsmasq
    sh "$GOLDENS/dhcp_seed.sh" leases-dnsmasq
    ;;
  monit)
    sh "$GOLDENS/interfaces_seed.sh" lab
    sh "$GOLDENS/monit_seed.sh" lab
    sh "$GOLDENS/monit_seed.sh" start
    ;;
  portal)
    sh "$GOLDENS/interfaces_seed.sh" lab
    sh "$GOLDENS/portal_seed.sh" lab
    sh "$GOLDENS/portal_seed.sh" start
    ;;
  ids)
    sh "$GOLDENS/interfaces_seed.sh" lab
    sh "$GOLDENS/ids_seed.sh" lab
    sh "$GOLDENS/ids_seed.sh" start
    ;;
  power)
    sh "$GOLDENS/power_seed.sh" lab
    ;;
  health) sh "$GOLDENS/health_seed.sh" lab ;;
  netflow)
    sh "$GOLDENS/netflow_seed.sh" lab
    sh "$GOLDENS/netflow_seed.sh" data
    ;;
  ntp)
    sh "$GOLDENS/interfaces_seed.sh" lab
    sh "$GOLDENS/ntp_seed.sh" lab
    sh "$GOLDENS/ntp_seed.sh" start
    ;;
  *) echo "unknown state $STATE" >&2; exit 2 ;;
esac
echo 'cp /conf/config.xml /tmp/rerecord-state.xml' | guest

echo "logs in $LOGS"
for prefix in $prefixes; do
  # The config put back, and the filter reloaded with it: since 26.7.10 configd's
  # `filter list non_mvc_rules` and the automatic NAT lists read /tmp/rules_internal.json,
  # which only a reload writes, so each prefix starts from the same rules whatever ran before.
  echo 'cp /tmp/rerecord-state.xml /conf/config.xml && configctl filter reload >/dev/null' | guest
  # The status prefixes' own setup (wrapped status scripts, the kernel's lab SAs): run
  # before them only, as it outlives the config and would show in later prefixes. Record
  # these prefixes on their own (`rerecord.sh ipsec ipsec_status_`).
  case $prefix in
    ipsec_status_) sh "$GOLDENS/ipsec_seed.sh" status ;;
    wireguard_showlab_) sh "$GOLDENS/wireguard_seed.sh" status ;;
    # The reload above may rewrite /tmp/rules.error, the lab's Firewall status.
    power_system_) sh "$GOLDENS/power_seed.sh" lab ;;
    # NetFlow's reconfigure starts the aggregator and its reset flushes the data: seed again.
    diagnostics_networkinsight_) sh "$GOLDENS/netflow_seed.sh" data ;;
    # The history_seed case runs what history_seed.sh stages (known backups, fixed times).
    history_) sh "$GOLDENS/history_seed.sh" ;;
  esac
  exclude=$(recipes | awk -v prefix="$prefix" \
    'index($2, prefix) == 1 && $2 != prefix { print $2 }' | tr '\n' ' ')
  if HTTP_EXCLUDE="$exclude" sh "$GOLDENS/http.sh" "$prefix" >"$LOGS/$prefix.log" 2>&1; then
    echo "ok $prefix"
  else
    echo "FAIL $prefix (see $LOGS/$prefix.log)"
  fi
  # The box's own backups back after history_.
  [ "$prefix" != history_ ] || sh "$GOLDENS/history_seed.sh" restore
done

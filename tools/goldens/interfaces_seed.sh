#!/bin/sh
# On the throwaway VM only (~/vm/opn-26.7/scratch.sh, SSH on 10122): makes one item of each
# Interfaces kind through the stock GUI's own API, with root's API key from http_setup.php:
#   - a VLAN on vtnet1 (tag 10), a QinQ on it (tag 20), and the VLAN assigned as opt1;
#   - a LAGG of vtnet2, and a bridge of opt1;
#   - a GIF and a GRE starting from LAN;
#   - an IP alias and a CARP VIP on LAN;
#   - a static ARP and a static NDP neighbor.
# Nothing is reconfigured: the items are only in config.xml, and the guest's network stays as
# it was. vtnet0 (LAN, which carries SSH) is never a parent or a member.
#   sh tools/goldens/interfaces_seed.sh          # seed, and print the sections they fill
# `scratch.sh reset` undoes it.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
PORT=10122
SSH_OPTS="-o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR"
export SSHPASS="${PARITY_PASS:-opnsense}"
sshpass -e scp -q $SSH_OPTS -P $PORT "$ROOT/tools/goldens/http_setup.php" root@127.0.0.1:/tmp/http-setup.php
sshpass -e ssh $SSH_OPTS -p $PORT root@127.0.0.1 sh <<'GUEST'
set -eu
keys=$(php /tmp/http-setup.php limited-pw-1 page-diagnostics-backup-restore)
auth=$(echo "$keys" | php -r '$k = json_decode(stream_get_contents(STDIN), true)["root"]; echo "{$k["key"]}:{$k["secret"]}";')
post() {
  answer=$(curl -s -u "$auth" -H 'Content-Type: application/json' -d "$2" "http://127.0.0.1:8441/api/$1")
  echo "$1: $answer"
  case "$answer" in *'"result":"saved"'*|*'"status":"ok"'*) ;; *) exit 1 ;; esac
}
post interfaces/vlan_settings/add_item '{"vlan":{"if":"vtnet1","tag":"10","pcp":"0","proto":"","descr":"Lab VLAN","vlanif":""}}'
post interfaces/vlan_settings/add_item '{"vlan":{"if":"vlan01","tag":"20","pcp":"0","proto":"","descr":"Lab QinQ","vlanif":""}}'
post interfaces/assignment/add_item '{"interface":{"if":"vlan01","descr":"LABVLAN","lock":"0"}}'
post interfaces/lagg_settings/add_item '{"lagg":{"members":"vtnet2","proto":"failover","descr":"Lab LAGG"}}'
post interfaces/bridge_settings/add_item '{"bridge":{"members":"opt1","descr":"Lab bridge"}}'
post interfaces/gif_settings/add_item '{"gif":{"local-addr":"lan","remote-addr":"192.0.2.10","tunnel-local-addr":"10.99.10.1","tunnel-remote-addr":"10.99.10.2","tunnel-remote-net":"32","descr":"Lab GIF"}}'
post interfaces/gre_settings/add_item '{"gre":{"local-addr":"lan","remote-addr":"192.0.2.20","tunnel-local-addr":"10.99.20.1","tunnel-remote-addr":"10.99.20.2","tunnel-remote-net":"32","descr":"Lab GRE"}}'
post interfaces/vip_settings/add_item '{"vip":{"mode":"ipalias","interface":"lan","network":"10.0.2.240/32","descr":"Lab alias"}}'
post interfaces/vip_settings/add_item '{"vip":{"mode":"carp","interface":"lan","network":"10.0.2.241/24","vhid":"1","advbase":"1","advskew":"0","password":"labcarp","descr":"Lab CARP"}}'
post interfaces/neighbor_settings/add_item '{"neighbor":{"etheraddr":"02:00:00:00:00:10","ipaddress":"10.0.2.50","descr":"Lab ARP"}}'
post interfaces/neighbor_settings/add_item '{"neighbor":{"etheraddr":"02:00:00:00:00:11","ipaddress":"fd00:2::50","descr":"Lab NDP"}}'
GUEST

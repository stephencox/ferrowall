#!/bin/sh
# On the throwaway VM only (~/vm/opn-26.7/scratch.sh, SSH on 10122): makes the Intrusion
# Detection lab the Services part-3 recordings start from, through the stock GUI's own API
# with root's API key from http_setup.php. vtnet0 (LAN, which carries SSH) is never touched:
#   - vtnet1 assigned as opt1 (LABIDS, 192.0.2.1/24, static), IDS on it in pcap mode;
#   - the lab's rule files (tools/goldens/ids_lab/: lab.rules, five rules over two
#     classtypes, one disabled, with url and cve references; emerging-scan.rules, a file the
#     ET open metadata names) installed under /usr/local/etc/suricata/rules/ and
#     `ids install rules` run, so rules.sqlite and OPNsense.rules exist;
#   - emerging-scan.rules enabled as a ruleset, the abuse.ch token property set (a lab value);
#   - a user defined rule, two policies (one by rule content), two rule adjustments;
#   - /var/log/suricata/eve.json with four alerts, and a rotated eve.json.1.
# Suricata is never started by the seed, and `ids update` (which downloads rules) is never
# run. The token is not a secret: it is the lab's own made-up value.
#   sh tools/goldens/ids_seed.sh          # seed, as the lab was made
#   sh tools/goldens/ids_seed.sh record   # the guest's opt1 and <IDS> into ids_lab.xml
#   sh tools/goldens/ids_seed.sh lab      # the recorded sections back into the guest
#   sh tools/goldens/ids_seed.sh start    # opt1 up, the files in place, the rules installed
# `scratch.sh reset` undoes all of it.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
IDS_LAB=$ROOT/crates/ferrowall-model/testdata/xml/ids_lab.xml
FILES=$ROOT/tools/goldens/ids_lab
PORT=10122
ssh_box() { sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
scp_box() { sshpass -e scp -q -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
fetch() { scp_box -P $PORT root@127.0.0.1:/conf/config.xml "$WORK/config.xml"; }
store() { scp_box -P $PORT "$WORK/config.xml" root@127.0.0.1:/conf/config.xml; }
guest() { ssh_box -p $PORT root@127.0.0.1 sh; }
to_guest() { scp_box -P $PORT "$@" root@127.0.0.1:/tmp/; }

# The rule files and alert logs in place, opt1 up, the rules installed; suricata stopped.
files() {
  to_guest "$FILES/lab.rules" "$FILES/emerging-scan.rules" "$FILES/eve.json" "$FILES/eve.json.1"
  guest <<'GUEST'
set -eu
mkdir -p /usr/local/etc/suricata/rules /var/log/suricata
cp /tmp/lab.rules /tmp/emerging-scan.rules /usr/local/etc/suricata/rules/
cp /tmp/eve.json /tmp/eve.json.1 /var/log/suricata/
# emerging-scan.rules' local time, as `modified_local` shows it.
touch -t 202612010930.00 /usr/local/etc/suricata/rules/emerging-scan.rules
configctl interface reconfigure opt1 >/dev/null
configctl ids stop >/dev/null 2>&1 || true
configctl ids install rules >/dev/null
GUEST
}

seed() {
  guest <<'GUEST'
set -eu
php -r '
require_once "config.inc";
$cnf = OPNsense\Core\Config::getInstance();
$root = $cnf->object();
unset($root->interfaces->opt1);
$node = $root->interfaces->addChild("opt1");
$node->addChild("if", "vtnet1");
$node->addChild("descr", "LABIDS");
$node->addChild("enable", "1");
$node->addChild("ipaddr", "192.0.2.1");
$node->addChild("subnet", "24");
$cnf->save();
'
GUEST
  files
  scp_box -P $PORT "$ROOT/tools/goldens/http_setup.php" root@127.0.0.1:/tmp/http-setup.php
  guest <<'GUEST'
set -eu
keys=$(php /tmp/http-setup.php limited-pw-1 page-diagnostics-backup-restore)
auth=$(echo "$keys" | php -r '$k = json_decode(stream_get_contents(STDIN), true)["root"]; echo "{$k["key"]}:{$k["secret"]}";')
call() {
  curl -s -u "$auth" -H 'Content-Type: application/json' -d "$2" "http://127.0.0.1:8441/api/$1"
}
post() {
  answer=$(call "$1" "$2")
  case "$answer" in *'"result":"saved"'*|*'"status":'*) ;; *) echo "$1: $answer" >&2; exit 1 ;; esac
  echo "$1: $answer" >&2
  echo "$answer" | php -r 'echo json_decode(stream_get_contents(STDIN), true)["uuid"] ?? "";'
}
post ids/settings/set '{"ids":{"general":{"enabled":"1","mode":"pcap","interfaces":"opt1","homenet":"192.0.2.0/24,198.51.100.0/24"}}}' >/dev/null
post ids/settings/toggle_ruleset/emerging-scan.rules/1 '{}' >/dev/null
post ids/settings/set_rulesetproperties '{"properties":{"abuse_ch.token":"lab-abuse-token"}}' >/dev/null
post ids/settings/add_user_rule '{"rule":{"enabled":"1","source":"198.51.100.0/24","description":"lab user rule","action":"drop"}}' >/dev/null
post ids/settings/add_policy '{"policy":{"enabled":"1","prio":"1","action":"alert","new_action":"drop","description":"lab drop alerts"}}' >/dev/null
post ids/settings/add_policy '{"policy":{"enabled":"1","prio":"2","content":"signature_severity.Major","new_action":"alert","description":"lab major content"}}' >/dev/null
post ids/settings/add_policy_rule '{"rule":{"sid":"9000001","enabled":"1","action":"drop"}}' >/dev/null
post ids/settings/add_policy_rule '{"rule":{"sid":"9000003","enabled":"0","action":"alert"}}' >/dev/null
echo seeded
GUEST
}

case "${1:-seed}" in
  seed) seed ;;
  record)
    fetch
    python3 -I "$ROOT/tools/goldens/ids_lab.py" record "$WORK/config.xml" "$IDS_LAB"
    ;;
  lab)
    fetch
    python3 -I "$ROOT/tools/goldens/ids_lab.py" into "$WORK/config.xml" "$IDS_LAB"
    store
    ;;
  start) files ;;
  *)
    echo "usage: $0 [seed|record|lab|start]" >&2
    exit 2
    ;;
esac

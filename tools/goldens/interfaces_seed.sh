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
#   sh tools/goldens/interfaces_seed.sh          # seed through the API, as the lab was made
#   sh tools/goldens/interfaces_seed.sh lab      # the lab's own sections, before http.sh
#   sh tools/goldens/interfaces_seed.sh wireless # the wtap radios and the lab's clone device
#   sh tools/goldens/interfaces_seed.sh wireless-lab
#   sh tools/goldens/interfaces_seed.sh interfaces-lab  # interfaces_lab.xml's sections, for parity
# `wireless` loads wtap(4) and makes the radios wtap0 and wtap1 with the WTAPIOCTLCRT ioctl
# (_IOW('W', 1, int)) from the guest's python3, as 26.7 ships no wtap tool, then the ad-hoc
# clone wtap0_wlan1 as _interfaces_wlan_clone() makes it: system state only, for the
# legacy.sh cases with "lab": "interfaces". `wireless-lab` (after `wireless`) makes the
# config those cases start from, through the stock pages and API: a PPPoE link on vtnet2
# (interfaces_seed.cases.json, posted by legacy.sh) and the clone (the Wlan API), then
# vtnet1, the PPPoE link and the clone assigned. It writes the guest's <interfaces>, <ppps> and <wireless> to
# crates/ferrowall-api/testdata/legacy/interfaces_lab.xml.
# The `lab` form puts crates/ferrowall-model/testdata/xml/lab.in.xml's vlans, laggs, bridges,
# gifs, gres, virtualip and neighbors into the VM's config.xml, everything else kept, so the
# stock answers http.sh records start from what the replays load. `scratch.sh reset` undoes
# either.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
PORT=10122
ssh_box() { sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
scp_box() { sshpass -e scp -q -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"
if [ "${1:-}" = lab ]; then
  WORK=$(mktemp -d)
  trap 'rm -rf "$WORK"' EXIT
  scp_box -P $PORT root@127.0.0.1:/conf/config.xml "$WORK/config.xml"
  python3 -I - "$ROOT/crates/ferrowall-model/testdata/xml/lab.in.xml" "$WORK/config.xml" <<'PY'
import re, sys
lab = open(sys.argv[1]).read()
path = sys.argv[2]
config = open(path).read()
for tag, indent in [("vlans", "  "), ("laggs", "  "), ("bridges", "  "), ("gifs", "  "),
                    ("gres", "  "), ("virtualip", "  "), ("neighbors", "      ")]:
    pattern = re.compile(rf"\n{indent}<{tag}\b[^>]*?(?:/>|>.*?\n{indent}</{tag}>)", re.S)
    found = pattern.search(lab)
    assert found and pattern.search(config), tag
    config = pattern.sub(lambda _: found.group(0), config, count=1)
open(path, "w").write(config)
PY
  scp_box -P $PORT "$WORK/config.xml" root@127.0.0.1:/conf/config.xml
  echo "the lab's interfaces sections installed"
  exit 0
fi
if [ "${1:-}" = wireless ]; then
  ssh_box -p $PORT root@127.0.0.1 sh <<'GUEST'
set -eu
kldload -n wtap
for radio in 0 1; do
  case " $(sysctl -n net.wlan.devices) " in
    *" wtap$radio "*) ;;
    *) /usr/local/bin/python3 -I -c 'import fcntl, os, struct, sys; fcntl.ioctl(os.open("/dev/wtapctl", os.O_RDWR), 0x80045701, struct.pack("i", int(sys.argv[1])))' $radio ;;
  esac
done
ifconfig wtap0_wlan1 >/dev/null 2>&1 || ifconfig wlan create wlandev wtap0 wlanmode adhoc bssid name wtap0_wlan1 >/dev/null
echo "radio: $(sysctl -n net.wlan.devices); clone: $(ifconfig -l | tr ' ' '\n' | grep _wlan)"
GUEST
  exit 0
fi
if [ "${1:-}" = interfaces-lab ]; then
  WORK=$(mktemp -d)
  trap 'rm -rf "$WORK"' EXIT
  scp_box -P $PORT root@127.0.0.1:/conf/config.xml "$WORK/config.xml"
  python3 -I - "$ROOT/crates/ferrowall-api/testdata/legacy/interfaces_lab.xml" "$WORK/config.xml" <<'PY'
import re, sys
lab, path = open(sys.argv[1]).read(), sys.argv[2]
config = open(path).read()
for tag in ("interfaces", "ppps", "wireless"):
    pattern = re.compile(rf"\n  <{tag}\b[^>]*?(?:/>|>.*?\n  </{tag}>)", re.S)
    section = pattern.search(lab).group(0)
    if pattern.search(config):
        config = pattern.sub(lambda _: section, config, count=1)
    else:
        config = config.replace("\n</opnsense>", f"{section}\n</opnsense>", 1)
open(path, "w").write(config)
PY
  scp_box -P $PORT "$WORK/config.xml" root@127.0.0.1:/conf/config.xml
  echo "interfaces_lab.xml's sections installed"
  exit 0
fi
if [ "${1:-}" = wireless-lab ]; then
  WORK=$(mktemp -d)
  trap 'rm -rf "$WORK"' EXIT
  LEGACY_CASES="$ROOT/tools/goldens/interfaces_seed.cases.json" LEGACY_OUT="$WORK" LEGACY_KEEP=1 \
    sh "$ROOT/tools/goldens/legacy.sh"
  scp_box -P $PORT "$ROOT/tools/goldens/http_setup.php" root@127.0.0.1:/tmp/http-setup.php
  ssh_box -p $PORT root@127.0.0.1 sh <<'GUEST'
set -eu
keys=$(php /tmp/http-setup.php limited-pw-1 page-diagnostics-backup-restore)
auth=$(echo "$keys" | php -r '$k = json_decode(stream_get_contents(STDIN), true)["root"]; echo "{$k["key"]}:{$k["secret"]}";')
post() {
  answer=$(curl -s -u "$auth" -H 'Content-Type: application/json' -d "$2" "http://127.0.0.1:8441/api/$1")
  echo "$1: $answer"
  case "$answer" in *'"result":"saved"'*) ;; *) exit 1 ;; esac
}
# configd keeps wlan-adapters and assign-opts for 60 seconds (cache_ttl): the radios, the
# new link and the clone show after.
sleep 61
# The clone through the Wlan model (26.7.10: the legacy wireless pages are gone), the one
# device of its radio with the common settings.
post interfaces/wireless_settings/add_item '{"wireless":{"if":"wtap0","mode":"adhoc","descr":"Lab radio","use_common":"1"}}'
sleep 61
post interfaces/assignment/add_item '{"interface":{"if":"vtnet1","descr":"LABSTATIC","lock":"0"}}'
post interfaces/assignment/add_item '{"interface":{"if":"pppoe0","descr":"LABPPPOE","lock":"0"}}'
post interfaces/assignment/add_item '{"interface":{"if":"wtap0_wlan1","descr":"LABWIFI","lock":"0"}}'
GUEST
  scp_box -P $PORT root@127.0.0.1:/conf/config.xml "$WORK/config.xml"
  python3 -I - "$WORK/config.xml" "$ROOT/crates/ferrowall-api/testdata/legacy/interfaces_lab.xml" <<'PY'
import re, sys
config = open(sys.argv[1]).read()
sections = []
for tag in ("interfaces", "ppps", "wireless"):
    found = re.search(rf"\n  <{tag}\b[^>]*?(?:/>|>.*?\n  </{tag}>)", config, re.S)
    assert found, tag
    sections.append(found.group(0))
open(sys.argv[2], "w").write(
    "<!-- The <interfaces>, <ppps> and <wireless> sections interfaces_seed.sh wireless-lab made\n"
    "     through the stock pages on the throwaway VM (26.7). -->\n<lab>" + "".join(sections) + "\n</lab>\n")
PY
  echo "legacy/interfaces_lab.xml"
  exit 0
fi
scp_box -P $PORT "$ROOT/tools/goldens/http_setup.php" root@127.0.0.1:/tmp/http-setup.php
ssh_box -p $PORT root@127.0.0.1 sh <<'GUEST'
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
# The VLANs made before one is assigned: assign-opts offers only devices that exist, and
# configd keeps its answer for 30 seconds (cache_ttl).
post interfaces/vlan_settings/reconfigure '{}'
sleep 31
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

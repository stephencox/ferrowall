#!/bin/sh
# On the throwaway VM only (~/vm/opn-26.7/scratch.sh, SSH on 10122): makes the DHCP lab the
# Services part-2 recordings start from, through the stock GUI's own API with root's API key
# from http_setup.php. vtnet0 (LAN, which carries SSH) is never touched: the lab is on the
# spare devices, each on an isolated user-mode network, and every address a service talks to
# is on one of them.
#   - vtnet1 assigned as opt1 (LABDHCP, 192.0.2.1/24 and 2001:db8:1::1/64), vtnet2 as opt2
#     (LABRELAY, 198.51.100.1/24);
#   - Kea DHCPv4 on opt1: subnet 192.0.2.0/24 (pool 192.0.2.100-192.0.2.199, options
#     auto-collected, DDNS to 192.0.2.53 with a TSIG key) and 203.0.113.0/24 (no pool, no
#     interface); reservations 192.0.2.10 by MAC with a hostname and 192.0.2.11 by client
#     id; option 252 (string); HA off with a peer lab-peer at http://192.0.2.2:8001/;
#   - Kea DHCPv6 on opt1: subnet 2001:db8:1::/64 (pool 2001:db8:1::100-2001:db8:1::1ff), a PD
#     pool 2001:db8:100::/56 delegating /64, a reservation by DUID, option 23 (DNS servers);
#   - the Control Agent on (127.0.0.1:8000), DDNS off;
#   - the DHCP relay: lab_dest (192.0.2.67), an enabled relay on opt2 to it and a disabled
#     one on opt1;
#   - Router Advertisements: a managed entry on opt1, a disabled entry on opt2.
# The TSIG secret is random, made once, kept in ~/vm/opn-26.7/dhcp_lab.secrets (0600) and
# masked as bWFza2VkLXRzaWc= (base64 of masked-tsig, so the field still validates) in the
# recorded sections.
#   sh tools/goldens/dhcp_seed.sh           # seed, as the lab was made
#   sh tools/goldens/dhcp_seed.sh record    # the guest's sections into dhcp_lab.xml
#   sh tools/goldens/dhcp_seed.sh lab       # the recorded sections back into the guest
#   sh tools/goldens/dhcp_seed.sh leases    # the lab's leases, into the running Kea (after start)
#   sh tools/goldens/dhcp_seed.sh start     # the interfaces up, Kea, the relay and radvd
#   sh tools/goldens/dhcp_seed.sh combine <file>  # lab.in.xml with them, for recorders
# The Dnsmasq lab is its own (Kea off): opt1 and opt2 again, and the root <dnsmasq> section,
# enabled on lan and opt1 on port 53053 with a tag, a DHCPv4 range (domain lab.internal)
# and a DHCPv6 range constructed from opt1, a DHCP host and a host override with a CNAME,
# a domain override to 192.0.2.53#5353, two options and a boot entry; its leases a file.
#   sh tools/goldens/dhcp_seed.sh seed-dnsmasq | record-dnsmasq | lab-dnsmasq
#   sh tools/goldens/dhcp_seed.sh start-dnsmasq | leases-dnsmasq
# `record-dnsmasq` writes crates/ferrowall-model/testdata/xml/dnsmasq_lab.xml (no secrets);
# `combine` puts both labs' sections in.
# The sections are opt1 and opt2 in <interfaces>, and OPNsense's <Kea>, <DHCRelay> and
# <radvd>. `record` writes them twice: crates/ferrowall-model/testdata/xml/dhcp_lab.xml
# (masked) and ~/vm/opn-26.7/dhcp_lab.private.xml (0600, unmasked), which `lab` puts back.
# `scratch.sh reset` undoes all of it.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
LAB=$ROOT/crates/ferrowall-model/testdata/xml/lab.in.xml
DHCP_LAB=$ROOT/crates/ferrowall-model/testdata/xml/dhcp_lab.xml
DNSMASQ_LAB=$ROOT/crates/ferrowall-model/testdata/xml/dnsmasq_lab.xml
PRIVATE=$HOME/vm/opn-26.7/dhcp_lab.private.xml
SECRETS=$HOME/vm/opn-26.7/dhcp_lab.secrets
PORT=10122
ssh_box() { sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
scp_box() { sshpass -e scp -q -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
fetch() { scp_box -P $PORT root@127.0.0.1:/conf/config.xml "$WORK/config.xml"; }
store() { scp_box -P $PORT "$WORK/config.xml" root@127.0.0.1:/conf/config.xml; }

# The DHCP sections of argv[1]'s config. With argv[2] = "write", they go to argv[3] unmasked
# and argv[4] masked (argv[5]: the secret to mask); with "into", argv[3]'s sections replace
# theirs in argv[1] (added where missing).
# KIND=dnsmasq: the Dnsmasq lab's sections (opt1, opt2 and the root <dnsmasq>) instead.
sections() {
  KIND=${KIND:-dhcp} python3 -I - "$@" <<'PY'
import os, re, sys
MASK = "bWFza2VkLXRzaWc="
PATTERNS = {
    "opt1": re.compile(r"\n    <opt1>.*?\n    </opt1>", re.S),
    "opt2": re.compile(r"\n    <opt2>.*?\n    </opt2>", re.S),
}
PARENT = {"opt1": "interfaces", "opt2": "interfaces"}
if os.environ["KIND"] == "dnsmasq":
    PATTERNS["dnsmasq"] = re.compile(r"\n  <dnsmasq\b[^>]*?(?:/>|>.*?\n  </dnsmasq>)", re.S)
    PARENT["dnsmasq"] = "opnsense"
else:
    PATTERNS["Kea"] = re.compile(r"\n    <Kea>.*?\n    </Kea>", re.S)
    PATTERNS["DHCRelay"] = re.compile(r"\n    <DHCRelay\b[^>]*?(?:/>|>.*?\n    </DHCRelay>)", re.S)
    PATTERNS["radvd"] = re.compile(r"\n    <radvd\b[^>]*?(?:/>|>.*?\n    </radvd>)", re.S)
    PARENT.update({"Kea": "OPNsense", "DHCRelay": "OPNsense", "radvd": "OPNsense"})

def found(source):
    out = {}
    for name, pattern in PATTERNS.items():
        match = pattern.search(source)
        assert match, name
        out[name] = match.group(0)
    return out

source = open(sys.argv[1]).read()
if sys.argv[2] == "write":
    parts = found(source)
    body = "".join(parts.values())
    named = ("the root <dnsmasq>" if os.environ["KIND"] == "dnsmasq"
             else "OPNsense's <Kea>, <DHCRelay> and <radvd>")
    header = ("<!-- The DHCP lab dhcp_seed.sh made through the stock GUI on the throwaway VM\n"
              "     (26.7.10), as its config.xml has it: opt1 and opt2 of <interfaces>, and\n"
              f"     {named}; recorders and tests put each in its place. -->\n")
    open(sys.argv[3], "w").write(header + "<lab>" + body + "\n</lab>\n")
    secret = sys.argv[5]
    public = body.replace(f">{secret}<", f">{MASK}<") if secret else body
    assert not secret or secret not in public
    if secret:
        header = header.replace("as its config.xml has it", "the TSIG secret masked")
    open(sys.argv[4], "w").write(header + "<lab>" + public + "\n</lab>\n")
else:
    parts = found(open(sys.argv[3]).read())
    for name, section in parts.items():
        pattern = PATTERNS[name]
        if pattern.search(source):
            source = pattern.sub(lambda _: section, source, count=1)
        else:
            closing = ("\n</" if PARENT[name] == "opnsense" else "\n  </") + PARENT[name] + ">"
            assert closing in source, PARENT[name]
            source = source.replace(closing, section + closing, 1)
    open(sys.argv[1], "w").write(source)
PY
}

guest() { ssh_box -p $PORT root@127.0.0.1 sh; }

guest_api() {
  scp_box -P $PORT "$ROOT/tools/goldens/http_setup.php" root@127.0.0.1:/tmp/http-setup.php
  guest
}

secret() {
  umask 077
  [ -s "$SECRETS" ] || openssl rand -base64 32 >"$SECRETS"
  chmod 600 "$SECRETS"
  head -n 1 "$SECRETS"
}

# opt1 and opt2 assigned in config.xml, then brought up.
interfaces() {
  guest <<'GUEST'
set -eu
php -r '
require_once "config.inc";
$cnf = OPNsense\Core\Config::getInstance();
$root = $cnf->object();
foreach (["opt1" => ["vtnet1", "LABDHCP", "192.0.2.1", "24", "2001:db8:1::1", "64"],
          "opt2" => ["vtnet2", "LABRELAY", "198.51.100.1", "24", null, null]] as $name => $if) {
    unset($root->interfaces->$name);
    $node = $root->interfaces->addChild($name);
    $node->addChild("if", $if[0]);
    $node->addChild("descr", $if[1]);
    $node->addChild("enable", "1");
    $node->addChild("ipaddr", $if[2]);
    $node->addChild("subnet", $if[3]);
    if ($if[4] !== null) {
        $node->addChild("ipaddrv6", $if[4]);
        $node->addChild("subnetv6", $if[5]);
    }
}
$cnf->save();
'
configctl interface reconfigure opt1 >/dev/null
configctl interface reconfigure opt2 >/dev/null
# configd answers before the address is set.
n=0
until ifconfig vtnet1 | grep -q 'inet 192.0.2.1 ' && ifconfig vtnet2 | grep -q 'inet 198.51.100.1 '; do
  n=$((n + 1))
  [ $n -lt 30 ] || { echo "opt1 or opt2 is not up" >&2; exit 1; }
  sleep 1
done
echo interfaces
GUEST
}

seed() {
  tsig=$(secret)
  interfaces
  {
    echo "tsig='$tsig'"
    cat <<'GUEST'
set -eu
keys=$(php /tmp/http-setup.php limited-pw-1 page-diagnostics-backup-restore)
auth=$(echo "$keys" | php -r '$k = json_decode(stream_get_contents(STDIN), true)["root"]; echo "{$k["key"]}:{$k["secret"]}";')
call() {
  curl -s -u "$auth" -H 'Content-Type: application/json' -d "$2" "http://127.0.0.1:8441/api/$1"
}
post() {
  answer=$(call "$1" "$2")
  case "$answer" in *'"result":"saved"'*) ;; *) echo "$1: $answer" >&2; exit 1 ;; esac
  echo "$1: saved" >&2
  echo "$answer" | php -r 'echo json_decode(stream_get_contents(STDIN), true)["uuid"] ?? "";'
}
post kea/dhcpv4/set '{"dhcpv4":{"general":{"enabled":"1","interfaces":"opt1","fwrules":"1"},"ha":{"enabled":"0"}}}' >/dev/null
s4=$(post kea/dhcpv4/add_subnet "{\"subnet4\":{\"subnet\":\"192.0.2.0/24\",\"subnet_id\":\"1\",\"pools\":\"192.0.2.100-192.0.2.199\",\"option_data_autocollect\":\"1\",\"ddns_forward_zone\":\"lab.internal\",\"ddns_dns_server\":\"192.0.2.53\",\"ddns_domain_key_name\":\"lab-key\",\"ddns_domain_key_secret\":\"$tsig\",\"ddns_domain_key_algorithm\":\"hmac-sha256\",\"description\":\"lab subnet\"}}")
post kea/dhcpv4/add_subnet '{"subnet4":{"subnet":"203.0.113.0/24","subnet_id":"2","option_data_autocollect":"0","description":"lab no pool"}}' >/dev/null
post kea/dhcpv4/add_reservation "{\"reservation\":{\"subnet\":\"$s4\",\"ip_address\":\"192.0.2.10\",\"hw_address\":\"02:00:00:00:00:10\",\"hostname\":\"lab-res\",\"description\":\"lab by mac\"}}" >/dev/null
post kea/dhcpv4/add_reservation "{\"reservation\":{\"subnet\":\"$s4\",\"ip_address\":\"192.0.2.11\",\"client_id\":\"01:02:00:00:00:00:11\",\"description\":\"lab by client id\"}}" >/dev/null
post kea/dhcpv4/add_option '{"option":{"code":"252","encoding":"hex","data":"687474703a2f2f3139322e302e322e312f777061642e646174","description":"lab wpad"}}' >/dev/null
post kea/dhcpv4/add_option '{"option":{"code":"17","encoding":"string","data":"/lab-root","description":"lab root path"}}' >/dev/null
post kea/dhcpv4/add_peer '{"peer":{"name":"lab-peer","role":"standby","url":"http://192.0.2.2:8001/"}}' >/dev/null
post kea/dhcpv6/set '{"dhcpv6":{"general":{"enabled":"1","interfaces":"opt1","fwrules":"1"}}}' >/dev/null
s6=$(post kea/dhcpv6/add_subnet '{"subnet6":{"subnet":"2001:db8:1::/64","subnet_id":"1","interface":"opt1","pools":"2001:db8:1::100-2001:db8:1::1ff","description":"lab subnet6"}}')
post kea/dhcpv6/add_pd_pool "{\"pd_pool\":{\"subnet\":\"$s6\",\"prefix\":\"2001:db8:100::\",\"prefix_len\":\"56\",\"delegated_len\":\"64\",\"description\":\"lab pd\"}}" >/dev/null
post kea/dhcpv6/add_reservation "{\"reservation\":{\"subnet\":\"$s6\",\"ip_address\":\"2001:db8:1::10\",\"duid\":\"00:01:00:01:aa:bb:cc:dd:02:00:00:00:00:20\",\"hostname\":\"lab-res6\",\"description\":\"lab by duid\"}}" >/dev/null
post kea/dhcpv6/add_option '{"option":{"code":"23","encoding":"ipv6-address","data":"2001:db8:1::53","description":"lab dns6"}}' >/dev/null
post kea/ctrl_agent/set '{"ctrlagent":{"general":{"enabled":"1"}}}' >/dev/null
dest=$(post dhcrelay/settings/add_dest '{"destination":{"name":"lab_dest","server":"192.0.2.67"}}')
post dhcrelay/settings/add_relay "{\"relay\":{\"enabled\":\"1\",\"interface\":\"opt2\",\"destination\":\"$dest\",\"agent_info\":\"0\"}}" >/dev/null
post dhcrelay/settings/add_relay "{\"relay\":{\"enabled\":\"0\",\"interface\":\"opt1\",\"destination\":\"$dest\",\"agent_info\":\"1\"}}" >/dev/null
post radvd/settings/add_entry '{"entries":{"enabled":"1","interface":"opt1","mode":"managed","dns":"1"}}' >/dev/null
post radvd/settings/add_entry '{"entries":{"enabled":"0","interface":"opt2","mode":"stateless","dns":"0","MaxRtrAdvInterval":"900"}}' >/dev/null
echo seeded
GUEST
  } | guest_api
}

seed_dnsmasq() {
  interfaces
  guest_api <<'GUEST'
set -eu
keys=$(php /tmp/http-setup.php limited-pw-1 page-diagnostics-backup-restore)
auth=$(echo "$keys" | php -r '$k = json_decode(stream_get_contents(STDIN), true)["root"]; echo "{$k["key"]}:{$k["secret"]}";')
post() {
  answer=$(curl -s -u "$auth" -H 'Content-Type: application/json' -d "$2" "http://127.0.0.1:8441/api/$1")
  case "$answer" in *'"result":"saved"'*) ;; *) echo "$1: $answer" >&2; exit 1 ;; esac
  echo "$1: saved" >&2
  echo "$answer" | php -r 'echo json_decode(stream_get_contents(STDIN), true)["uuid"] ?? "";'
}
post dnsmasq/settings/set '{"dnsmasq":{"enable":"1","interface":"lan,opt1","port":"53053"}}' >/dev/null
tag=$(post dnsmasq/settings/add_tag '{"tag":{"tag":"labtag"}}')
post dnsmasq/settings/add_range "{\"range\":{\"interface\":\"opt1\",\"start_addr\":\"192.0.2.150\",\"end_addr\":\"192.0.2.199\",\"domain_type\":\"range\",\"domain\":\"lab.internal\",\"set_tag\":\"$tag\",\"description\":\"lab range4\"}}" >/dev/null
post dnsmasq/settings/add_range '{"range":{"interface":"opt1","start_addr":"::1000","end_addr":"::2000","constructor":"opt1","prefix_len":"64","ra_mode":"slaac","description":"lab range6"}}' >/dev/null
post dnsmasq/settings/add_host "{\"host\":{\"host\":\"lab-dhcp\",\"domain\":\"lab.internal\",\"ip\":\"192.0.2.160\",\"hwaddr\":\"02:00:00:00:03:01\",\"set_tag\":\"$tag\",\"descr\":\"lab dhcp host\"}}" >/dev/null
post dnsmasq/settings/add_host '{"host":{"host":"lab-ovr","domain":"lab.internal","ip":"192.0.2.161","cnames":"alias1.lab.internal","descr":"lab override"}}' >/dev/null
post dnsmasq/settings/add_domain '{"domainoverride":{"domain":"forward.internal","ip":"192.0.2.53","port":"5353","descr":"lab forward"}}' >/dev/null
post dnsmasq/settings/add_option '{"option":{"type":"set","option":"6","value":"192.0.2.1","interface":"opt1","description":"lab dns"}}' >/dev/null
post dnsmasq/settings/add_option "{\"option\":{\"type\":\"match\",\"option\":\"60\",\"value\":\"PXEClient\",\"set_tag\":\"$tag\",\"description\":\"lab pxe\"}}" >/dev/null
post dnsmasq/settings/add_boot "{\"boot\":{\"tag\":\"$tag\",\"filename\":\"pxelinux.0\",\"servername\":\"lab\",\"address\":\"192.0.2.1\",\"description\":\"lab boot\"}}" >/dev/null
echo seeded
GUEST
}

case "${1:-seed}" in
  seed) seed ;;
  seed-dnsmasq) seed_dnsmasq ;;
  record-dnsmasq)
    fetch
    KIND=dnsmasq sections "$WORK/config.xml" write "$WORK/private.xml" "$DNSMASQ_LAB" ""
    echo "$DNSMASQ_LAB"
    ;;
  lab-dnsmasq)
    fetch
    KIND=dnsmasq sections "$WORK/config.xml" into "$DNSMASQ_LAB"
    store
    ;;
  start-dnsmasq)
    guest_api <<'GUEST'
set -eu
configctl interface reconfigure opt1 >/dev/null
configctl interface reconfigure opt2 >/dev/null
keys=$(php /tmp/http-setup.php limited-pw-1 page-diagnostics-backup-restore)
auth=$(echo "$keys" | php -r '$k = json_decode(stream_get_contents(STDIN), true)["root"]; echo "{$k["key"]}:{$k["secret"]}";')
printf 'dnsmasq/service/reconfigure '
curl -s -u "$auth" -X POST -H 'Content-Type: application/json' -d '{}' "http://127.0.0.1:8441/api/dnsmasq/service/reconfigure"
echo
GUEST
    ;;
  leases-dnsmasq)
    # get_dnsmasq_leases.py reads the file; dnsmasq only rewrites it on lease activity, and
    # the lab's networks have no clients. A DHCPv4 lease, one for the lab's DHCP host's MAC
    # and one for its client-id host (so reserved each way), a DHCPv6 one (DUID-LL, whose MAC the script takes), and the DUID line
    # the script skips.
    guest <<'GUEST'
set -eu
cat > /var/db/dnsmasq.leases <<'LEASES'
1999999999 02:00:00:00:03:10 192.0.2.170 lab-lease4 01:02:00:00:00:03:10
1999999999 02:00:00:00:03:01 192.0.2.160 lab-dhcp *
1999999999 02:00:00:00:03:31 192.0.2.165 lab-cid 01:02:00:00:00:03:30
1999999999 4660 2001:db8:1::1500 lab-lease6 00:03:00:01:02:00:00:00:03:20
duid 00:01:00:01:aa:bb:cc:dd:52:54:00:12:34:56
LEASES
echo leases
GUEST
    ;;
  record)
    fetch
    sections "$WORK/config.xml" write "$WORK/private.xml" "$DHCP_LAB" "$(secret)"
    install -m 600 "$WORK/private.xml" "$PRIVATE"
    echo "$DHCP_LAB (masked), $PRIVATE"
    ;;
  lab)
    secret >/dev/null
    fetch
    sections "$WORK/config.xml" into "$PRIVATE"
    store
    ;;
  leases)
    # Kea's leases come from the running server (lease4-get-all over its control socket),
    # so the lab's are added the same way, after `start`: two DHCPv4 leases (one for the
    # reservation's MAC at its address) and one DHCPv6 lease, each for a TEST-NET client.
    scp_box -P $PORT "$ROOT/tools/goldens/dhcp_leases.py" root@127.0.0.1:/tmp/dhcp-leases.py
    echo 'python3 /tmp/dhcp-leases.py' | guest
    ;;
  start)
    guest_api <<'GUEST'
set -eu
configctl interface reconfigure opt1 >/dev/null
configctl interface reconfigure opt2 >/dev/null
keys=$(php /tmp/http-setup.php limited-pw-1 page-diagnostics-backup-restore)
auth=$(echo "$keys" | php -r '$k = json_decode(stream_get_contents(STDIN), true)["root"]; echo "{$k["key"]}:{$k["secret"]}";')
for path in kea/service/reconfigure dhcrelay/service/reconfigure radvd/service/reconfigure; do
  printf '%s ' "$path"
  curl -s -u "$auth" -X POST -H 'Content-Type: application/json' -d '{}' "http://127.0.0.1:8441/api/$path"
  echo
done
GUEST
    ;;
  combine)
    cp "$LAB" "$2"
    sections "$2" into "$DHCP_LAB"
    [ ! -s "$DNSMASQ_LAB" ] || KIND=dnsmasq sections "$2" into "$DNSMASQ_LAB"
    ;;
  *) echo "usage: $0 [seed|record|lab|leases|start|combine <file>|seed-dnsmasq|record-dnsmasq|lab-dnsmasq|start-dnsmasq|leases-dnsmasq]" >&2; exit 2 ;;
esac

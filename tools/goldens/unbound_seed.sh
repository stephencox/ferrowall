#!/bin/sh
# On the throwaway VM only (~/vm/opn-26.7/scratch.sh, SSH on 10122): makes the Unbound lab
# the Services part-1 recordings start from, through the stock GUI's own API with root's API
# key from http_setup.php. Nothing it sets reaches out: no predefined or remote blocklist
# (blocklists.py downloads only those), forwarders and the DoT server on TEST-NET addresses,
# and the test queries ask only names Unbound answers itself.
#   - Unbound enabled with statistics (the overview's database), DNSSEC off, port 53;
#   - host overrides lab-a.lab.internal (A 192.0.2.10, aliases alias-a in its own domain and
#     alias-b.other.internal, set through the host as AliasReflector does), lab-mx.lab.internal
#     (MX lab-a.lab.internal, priority 10), lab-off.lab.internal (disabled, A 192.0.2.11),
#     and *.wild.internal (A 192.0.2.12);
#   - `start`'s queries: lab-a, alias-a, alias-b, blocked.lab.internal (once the blocklist is
#     loaded) and x.wild.internal, each answered by Unbound itself, then lab-a again 11
#     seconds later so the statistics logger stores them;
#   - a forward lab.forward -> 192.0.2.53, a disabled forward off.forward -> 192.0.2.54, a
#     DoT server 198.51.100.53 port 853 verifying dot.lab.internal;
#   - ACLs lab_allow (allow 198.51.100.0/24) and lab_deny (deny 203.0.113.0/24);
#   - blocklist policies lab_policy (enabled, no source networks so it applies to the box's
#     own queries; blocked.lab.internal and ads.lab.internal blocked, ok.lab.internal
#     allowed) and lab_nets (disabled, source networks 192.0.2.0/24), applied with
#     `unbound dnsbl`;
#   - OpenDNS left disabled with a lab account (username lab-opendns, password
#     lab-opendns-pass, network lab-net), its password listed in
#     ~/vm/opn-26.7/unbound_lab.secrets (0600) for record.sh's no_keys.
#   sh tools/goldens/unbound_seed.sh           # seed, as the lab was made
#   sh tools/goldens/unbound_seed.sh record    # the guest's sections into unbound_lab.xml
#   sh tools/goldens/unbound_seed.sh lab       # the recorded sections back into the guest
#   sh tools/goldens/unbound_seed.sh start     # reconfigure, blocklists, a few queries
#   sh tools/goldens/unbound_seed.sh combine <file>  # lab.in.xml with them, for recorders
# The sections are OPNsense's <unboundplus> and the legacy <opendns>. `record` writes them
# twice: crates/ferrowall-model/testdata/xml/unbound_lab.xml with the OpenDNS password
# masked as `masked-password`, and ~/vm/opn-26.7/unbound_lab.private.xml (0600), unmasked,
# which `lab` puts back. `scratch.sh reset` undoes all of it.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
LAB=$ROOT/crates/ferrowall-model/testdata/xml/lab.in.xml
UNBOUND_LAB=$ROOT/crates/ferrowall-model/testdata/xml/unbound_lab.xml
PRIVATE=$HOME/vm/opn-26.7/unbound_lab.private.xml
SECRETS=$HOME/vm/opn-26.7/unbound_lab.secrets
PORT=10122
ssh_box() { sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
scp_box() { sshpass -e scp -q -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
fetch() { scp_box -P $PORT root@127.0.0.1:/conf/config.xml "$WORK/config.xml"; }
store() { scp_box -P $PORT "$WORK/config.xml" root@127.0.0.1:/conf/config.xml; }

# The Unbound sections of argv[1]'s config: <unboundplus> in <OPNsense> and the legacy
# <opendns>. With argv[2] = "write", they go to argv[3] unmasked and argv[4] masked; with
# "into", argv[3]'s sections replace theirs in argv[1] (added where missing).
sections() {
  python3 -I - "$@" <<'PY'
import re, sys
MASK = "masked-password"
MODEL = re.compile(r"\n    <unboundplus\b.*?\n    </unboundplus>", re.S)
OPENDNS = re.compile(r"\n  <opendns>.*?\n  </opendns>", re.S)

def sections(source):
    model = MODEL.search(source)
    assert model, "unboundplus"
    opendns = OPENDNS.search(source)
    return [model.group(0), opendns.group(0) if opendns else ""]

def masked(text):
    return re.sub(r"(<opendns>.*?<password>)[^<]*(</password>)", rf"\g<1>{MASK}\g<2>", text, flags=re.S)

source = open(sys.argv[1]).read()
if sys.argv[2] == "write":
    model, opendns = sections(source)
    header = ("<!-- The Unbound lab unbound_seed.sh made through the stock GUI on the throwaway VM\n"
              "     (26.7.10), as its config.xml has it: OPNsense's <unboundplus> and the legacy\n"
              "     <opendns>; recorders and tests put each into lab.in.xml in its place. -->\n")
    with open(sys.argv[3], "w") as private:
        private.write(header + "<lab>" + model + opendns + "\n</lab>\n")
    public = masked(opendns)
    assert "lab-opendns-pass" not in public
    open(sys.argv[4], "w").write(header.replace("as its config.xml has it", "the OpenDNS password masked")
                                 + "<lab>" + model + public + "\n</lab>\n")
else:
    model, opendns = sections(open(sys.argv[3]).read())
    source = MODEL.sub(lambda _: model, source, count=1) if MODEL.search(source) else source.replace("\n  </OPNsense>", model + "\n  </OPNsense>", 1)
    if opendns:
        source = OPENDNS.sub(lambda _: opendns, source, count=1) if OPENDNS.search(source) else source.replace("\n</opnsense>", opendns + "\n</opnsense>", 1)
    open(sys.argv[1], "w").write(source)
PY
}

guest_api() {
  scp_box -P $PORT "$ROOT/tools/goldens/http_setup.php" root@127.0.0.1:/tmp/http-setup.php
  ssh_box -p $PORT root@127.0.0.1 sh
}

secrets() {
  umask 077
  echo lab-opendns-pass >"$SECRETS"
  chmod 600 "$SECRETS"
}

seed() {
  secrets
  guest_api <<'GUEST'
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
host() {
  post unbound/settings/add_host_override "{\"host\":{\"enabled\":\"$1\",\"hostname\":\"$2\",\"domain\":\"$3\",\"rr\":\"$4\",\"server\":\"$5\",\"mxprio\":\"$6\",\"mx\":\"$7\",\"aliases\":\"$8\",\"description\":\"$9\"}}" >/dev/null
}
forward() {
  post unbound/settings/add_forward "{\"dot\":{\"enabled\":\"$1\",\"domain\":\"$2\",\"server\":\"$3\",\"port\":\"\",\"description\":\"$4\"}}" >/dev/null
}
post unbound/settings/set '{"unbound":{"general":{"enabled":"1","stats":"1","dnssec":"0","port":"53"}}}' >/dev/null
host 1 lab-a lab.internal A 192.0.2.10 "" "" "alias-a.lab.internal,alias-b.other.internal" "lab host"
host 1 lab-mx lab.internal MX "" 10 lab-a.lab.internal "" "lab mail"
host 0 lab-off lab.internal A 192.0.2.11 "" "" "" "lab disabled"
host 1 "*" wild.internal A 192.0.2.12 "" "" "" "lab wildcard"
forward 1 lab.forward 192.0.2.53 "lab forward"
forward 0 off.forward 192.0.2.54 "lab forward off"
post unbound/settings/add_dot '{"dot":{"enabled":"1","domain":"","server":"198.51.100.53","port":"853","verify":"dot.lab.internal","description":"lab dot"}}' >/dev/null
post unbound/settings/add_acl '{"acl":{"enabled":"1","name":"lab_allow","action":"allow","networks":"198.51.100.0/24","description":"lab allow"}}' >/dev/null
post unbound/settings/add_acl '{"acl":{"enabled":"1","name":"lab_deny","action":"deny","networks":"203.0.113.0/24","description":"lab deny"}}' >/dev/null
post unbound/settings/add_dnsbl '{"blocklist":{"enabled":"1","type":"","lists":"","allowlists":"ok.lab.internal","blocklists":"blocked.lab.internal,ads.lab.internal","wildcards":"","source_nets":"","description":"lab_policy"}}' >/dev/null
post unbound/settings/add_dnsbl '{"blocklist":{"enabled":"0","type":"","lists":"","allowlists":"","blocklists":"nets.lab.internal","wildcards":"","source_nets":"192.0.2.0/24","description":"lab_nets"}}' >/dev/null
# OpenDNS has no API: its section as it stands before a first save, disabled.
php -r '
require_once "config.inc";
$cnf = OPNsense\Core\Config::getInstance();
$root = $cnf->object();
unset($root->opendns);
$opendns = $root->addChild("opendns");
$opendns->addChild("username", "lab-opendns");
$opendns->addChild("password", "lab-opendns-pass");
$opendns->addChild("host", "lab-net");
$cnf->save();
'
echo seeded
GUEST
}

case "${1:-seed}" in
  seed) seed ;;
  record)
    fetch
    sections "$WORK/config.xml" write "$WORK/private.xml" "$UNBOUND_LAB"
    install -m 600 "$WORK/private.xml" "$PRIVATE"
    echo "$UNBOUND_LAB (masked), $PRIVATE"
    ;;
  lab)
    secrets
    fetch
    sections "$WORK/config.xml" into "$PRIVATE"
    store
    ;;
  start)
    guest_api <<'GUEST'
set -eu
keys=$(php /tmp/http-setup.php limited-pw-1 page-diagnostics-backup-restore)
auth=$(echo "$keys" | php -r '$k = json_decode(stream_get_contents(STDIN), true)["root"]; echo "{$k["key"]}:{$k["secret"]}";')
call() { curl -s -u "$auth" -X POST -H 'Content-Type: application/json' -d '{}' "http://127.0.0.1:8441/api/$1"; echo; }
call unbound/service/reconfigure
call unbound/service/dnsbl
# The blocklist module reads dnsbl.json when Unbound starts; its statistics pipe opens some
# 20 seconds later, and a query before that is not counted.
configctl unbound restart
sleep 25
n=0
until drill -Q @127.0.0.1 lab-a.lab.internal >/dev/null 2>&1; do
  n=$((n + 1))
  [ $n -lt 30 ] || { echo "unbound does not answer" >&2; exit 1; }
  sleep 1
done
for name in lab-a.lab.internal alias-a.lab.internal alias-b.other.internal blocked.lab.internal x.wild.internal; do
  printf '%s %s\n' "$name" "$(drill -Q @127.0.0.1 "$name" | tr '\n' ' ')"
done
# The statistics logger writes what it read to its database once 10 seconds have passed,
# when the next query arrives: one more, so the overview has the queries above.
sleep 11
drill -Q @127.0.0.1 lab-a.lab.internal >/dev/null
sleep 2
configctl unbound qstats totals 10 | head -c 120
echo
GUEST
    ;;
  combine)
    cp "$LAB" "$2"
    sections "$2" into "$UNBOUND_LAB"
    ;;
  *) echo "usage: $0 [seed|record|lab|start|combine <file>]" >&2; exit 2 ;;
esac

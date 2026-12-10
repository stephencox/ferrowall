#!/bin/sh
# On the throwaway VM only (~/vm/opn-26.7/scratch.sh, SSH on 10122): makes the Captive Portal
# lab the Services part-3 recordings start from, through the stock GUI's own API with root's
# API key from http_setup.php. vtnet0 (LAN, which carries SSH) is never touched:
#   - vtnet1 assigned as opt1 (LABPORTAL, 192.0.2.1/24, static: a zone isn't offered a DHCP
#     interface);
#   - a voucher server `labvouchers` (System › Access › Servers);
#   - the lab template (tools/goldens/portal_lab/lab-template.zip: index.html under a
#     subfolder) uploaded as `labtemplate`;
#   - a zone on opt1 with that server and template, CORS `listed` with two origins, an
#     allowed address and MAC, a hard timeout;
#   - `start`: the service reconfigured (it creates the session database), the voucher
#     group `labgroup` of three vouchers (one then expired) when the box has none yet (the
#     voucher database is the guest's own, not config; the generated passwords are never
#     written anywhere: the API's answer is dropped on the guest), and two sessions for
#     TEST-NET clients on opt1's network (192.0.2.50, 192.0.2.51).
#   sh tools/goldens/portal_seed.sh          # seed, as the lab was made
#   sh tools/goldens/portal_seed.sh record   # the guest's sections into portal_lab.xml
#   sh tools/goldens/portal_seed.sh lab      # the recorded sections back into the guest
#   sh tools/goldens/portal_seed.sh start    # the service and the two sessions
#   sh tools/goldens/portal_seed.sh strip    # strip_template's answers for the http cases
# `strip` runs configd's `captiveportal strip_template` over each portal_template_save_
# case's content (written as the controller writes it, under /var/lib/php/tmp: the script
# reads nowhere else) and writes the answers, keyed by
# the content's SHA-256, to crates/ferrowall-api/testdata/http/portal_strip_template.json,
# which the replays' fake configd answers from.
# The voucher database (/conf/vouchers_<refid>.db) is the guest's own and stays there.
# `scratch.sh reset` undoes all of it.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
PORTAL_LAB=$ROOT/crates/ferrowall-model/testdata/xml/portal_lab.xml
PORT=10122
ssh_box() { sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
scp_box() { sshpass -e scp -q -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
fetch() { scp_box -P $PORT root@127.0.0.1:/conf/config.xml "$WORK/config.xml"; }
store() { scp_box -P $PORT "$WORK/config.xml" root@127.0.0.1:/conf/config.xml; }
guest() { ssh_box -p $PORT root@127.0.0.1 sh; }

seed() {
  python3 -c 'import base64, json, sys; print(json.dumps({"name": "labtemplate", "content": base64.b64encode(open(sys.argv[1], "rb").read()).decode()}))' \
    "$ROOT/tools/goldens/portal_lab/lab-template.zip" >"$WORK/template.json"
  scp_box -P $PORT "$WORK/template.json" root@127.0.0.1:/tmp/portal-template.json
  scp_box -P $PORT "$ROOT/tools/goldens/http_setup.php" root@127.0.0.1:/tmp/http-setup.php
  guest <<'GUEST'
set -eu
php -r '
require_once "config.inc";
$cnf = OPNsense\Core\Config::getInstance();
$root = $cnf->object();
unset($root->interfaces->opt1);
$node = $root->interfaces->addChild("opt1");
$node->addChild("if", "vtnet1");
$node->addChild("descr", "LABPORTAL");
$node->addChild("enable", "1");
$node->addChild("ipaddr", "192.0.2.1");
$node->addChild("subnet", "24");
$server = $root->system->addChild("authserver");
$server->addChild("refid", "6b5e1a0000001");
$server->addChild("type", "voucher");
$server->addChild("name", "labvouchers");
$server->addChild("simplePasswords", "0");
$server->addChild("usernameLength", "8");
$server->addChild("passwordLength", "10");
$cnf->save();
'
configctl interface reconfigure opt1 >/dev/null
keys=$(php /tmp/http-setup.php limited-pw-1 page-diagnostics-backup-restore)
auth=$(echo "$keys" | php -r '$k = json_decode(stream_get_contents(STDIN), true)["root"]; echo "{$k["key"]}:{$k["secret"]}";')
call() {
  curl -s -u "$auth" -H 'Content-Type: application/json' -d "$2" "http://127.0.0.1:8441/api/$1"
}
answer=$(call captiveportal/template/save_template @/tmp/portal-template.json)
echo "save_template: $answer" >&2
template=$(cd /usr/local/opnsense/mvc && php -r 'require_once "script/load_phalcon.php"; $cp = new \OPNsense\CaptivePortal\CaptivePortal(); foreach ($cp->templates->template->iterateItems() as $uuid => $t) { if ((string)$t->name == "labtemplate") echo $uuid; }')
[ -n "$template" ] || { echo "no labtemplate" >&2; exit 1; }
answer=$(call captiveportal/settings/add_zone "{\"zone\":{\"enabled\":\"1\",\"interfaces\":\"opt1\",\"authservers\":\"labvouchers\",\"hardtimeout\":\"120\",\"corsPolicy\":\"listed\",\"corsOrigins\":\"https://Portal.Example.invalid:443,http://192.0.2.80:8080\",\"allowedAddresses\":\"192.0.2.60\",\"allowedMACAddresses\":\"02:00:00:00:00:60\",\"template\":\"$template\",\"description\":\"lab zone\"}}")
echo "add_zone: $answer" >&2
case "$answer" in *'"result":"saved"'*) ;; *) exit 1 ;; esac
rm -f /tmp/portal-template.json
echo seeded
GUEST
}

case "${1:-seed}" in
  seed) seed ;;
  record)
    fetch
    python3 -I "$ROOT/tools/goldens/portal_lab.py" record "$WORK/config.xml" "$PORTAL_LAB"
    ;;
  lab)
    fetch
    python3 -I "$ROOT/tools/goldens/portal_lab.py" into "$WORK/config.xml" "$PORTAL_LAB"
    store
    ;;
  start)
    scp_box -P $PORT "$ROOT/tools/goldens/http_setup.php" root@127.0.0.1:/tmp/http-setup.php
    guest <<'GUEST'
set -eu
configctl interface reconfigure opt1 >/dev/null
keys=$(php /tmp/http-setup.php limited-pw-1 page-diagnostics-backup-restore)
auth=$(echo "$keys" | php -r '$k = json_decode(stream_get_contents(STDIN), true)["root"]; echo "{$k["key"]}:{$k["secret"]}";')
curl -s -u "$auth" -H 'Content-Type: application/json' -d '{}' http://127.0.0.1:8441/api/captiveportal/service/reconfigure >&2
echo >&2
# The voucher group, made once per box (its database is the guest's own, not config).
if [ "$(curl -s -u "$auth" http://127.0.0.1:8441/api/captiveportal/voucher/list_voucher_groups/labvouchers)" = "[]" ]; then
call() {
  curl -s -u "$auth" -H 'Content-Type: application/json' -d "$2" "http://127.0.0.1:8441/api/$1"
}
# The vouchers' passwords stay in the answer, which is dropped here.
call captiveportal/voucher/generate_vouchers/labvouchers '{"count":"3","validity":"3600","expirytime":"0","vouchergroup":"labgroup"}' >/dev/null
# The first voucher expired; its username (any character) JSON-encoded by PHP.
expire=$(call captiveportal/voucher/list_vouchers/labvouchers/labgroup '' | php -r '$v = json_decode(stream_get_contents(STDIN), true); echo json_encode(["username" => $v[0]["username"] ?? ""]);')
answer=$(call captiveportal/voucher/expire_voucher/labvouchers "$expire")
echo "expire_voucher: $answer" >&2
fi
configctl captiveportal allow 0 labuser 192.0.2.50 manual >/dev/null
configctl captiveportal allow 0 labuser2 192.0.2.51 manual >/dev/null
GUEST
    ;;
  strip)
    python3 -I - "$ROOT/crates/ferrowall-api/testdata/http/cases.json" "$WORK" >"$WORK/list" <<'CASES'
import hashlib, json, os, sys
cases, work = sys.argv[1:3]
for case in json.load(open(cases)):
    if case["name"].startswith("portal_template_save_") and "body" in case:
        content = json.loads(case["body"]).get("content")
        if isinstance(content, str):
            digest = hashlib.sha256(content.encode()).hexdigest()
            open(os.path.join(work, digest), "w").write(content)
            print(digest)
CASES
    out="$ROOT/crates/ferrowall-api/testdata/http/portal_strip_template.json"
    echo "{" >"$out.tmp"
    first=1
    while read -r digest; do
      scp_box -P $PORT "$WORK/$digest" root@127.0.0.1:/var/lib/php/tmp/ferrowall-strip.tmp
      answer=$(echo 'configctl captiveportal strip_template /var/lib/php/tmp/ferrowall-strip.tmp; rm -f /var/lib/php/tmp/ferrowall-strip.tmp' | guest)
      [ $first -eq 1 ] || echo "," >>"$out.tmp"
      first=0
      printf '%s' "$answer" | python3 -c 'import json, sys; print(json.dumps(sys.argv[1]) + ": " + json.dumps(sys.stdin.read()), end="")' "$digest" >>"$out.tmp"
    done <"$WORK/list"
    printf '\n}\n' >>"$out.tmp"
    mv "$out.tmp" "$out"
    ;;
  *)
    echo "usage: $0 [seed|record|lab|start|strip]" >&2
    exit 2
    ;;
esac

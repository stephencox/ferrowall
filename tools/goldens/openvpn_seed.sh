#!/bin/sh
# On the throwaway VM only (~/vm/opn-26.7/scratch.sh, SSH on 10122): makes the OpenVPN lab
# the VPN part-1 recordings start from, through the stock GUI's own API with root's API key
# from http_setup.php:
#   - a CA lab_ovpn_ca, with a server certificate lab_ovpn_server (vpn.lab.internal) and a
#     client certificate lab_ovpn_user whose common name is the local user lab_ovpn_user;
#     a second CA lab_other_ca with a certificate lab_other_cert of its own;
#   - a static key lab_tls (crypt), made with the API's own genkey;
#   - lab_server: a tun server on 127.0.0.1 UDP 1195, tunnel networks 203.0.113.0/24 and
#     2001:db8:1195::/64, with lab_tls;
#   - lab_client: a client of lab_server at 127.0.0.1:1195, with lab_ovpn_user and lab_tls;
#   - lab_tap: a tap server, disabled, on 127.0.0.1 UDP 1196, bridge gateway
#     198.51.100.1/24 and pool 198.51.100.100-198.51.100.150 (no bridge, no member);
#   - a client specific override lab_cso for lab_ovpn_user on lab_server;
#   - lab_server's export preset (vpn.lab.internal, File Only).
# Nothing starts: `start` runs the API's reconfigure, which starts the enabled instances.
#   sh tools/goldens/openvpn_seed.sh           # seed, as the lab was made
#   sh tools/goldens/openvpn_seed.sh record    # the guest's sections into openvpn_lab.xml
#   sh tools/goldens/openvpn_seed.sh lab       # the recorded sections back into the guest
#   sh tools/goldens/openvpn_seed.sh start     # reconfigure: lab_server and lab_client run
#   sh tools/goldens/openvpn_seed.sh combine <file>  # lab.in.xml with them, for recorders
# The sections are the lab's <ca> and <cert> items, lab_ovpn_user's <system><user>, and
# OPNsense's OpenVPN and OpenVPNExport. `record` writes them twice:
#   - crates/ferrowall-model/testdata/xml/openvpn_lab.xml, with every secret masked as
#     `masked-key` (each <prv>, the static key's lines, the user's password hash). It
#     refuses to write a file that still holds one;
#   - ~/vm/opn-26.7/openvpn_lab.private.xml (0600, outside the repository), unmasked, which
#     `lab` puts back so the recordings' uuids and refids stay the same after a reset.
# `combine` uses the masked file: what PHP records over it is what the tests replay.
# `scratch.sh reset` undoes all of it.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
LAB=$ROOT/crates/ferrowall-model/testdata/xml/lab.in.xml
OPENVPN_LAB=$ROOT/crates/ferrowall-model/testdata/xml/openvpn_lab.xml
PRIVATE=$HOME/vm/opn-26.7/openvpn_lab.private.xml
PORT=10122
ssh_box() { sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
scp_box() { sshpass -e scp -q -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
fetch() { scp_box -P $PORT root@127.0.0.1:/conf/config.xml "$WORK/config.xml"; }
store() { scp_box -P $PORT "$WORK/config.xml" root@127.0.0.1:/conf/config.xml; }

# The sections in argv[1]'s config (as its text has them). With argv[2] = "write", they go
# to argv[3] unmasked and argv[4] masked; with argv[2] = "into", the sections of argv[3]
# (a file `write` made) replace their places in argv[1].
sections() {
  python3 -I - "$@" <<'PY'
import re, sys
REFIDS = ["6b10000000c01", "6b10000000c02", "6b10000000e01", "6b10000000e02", "6b10000000e03"]
MASK = "masked-key"

def items(source):
    """The lab's sections of a config's text, each (pattern, text)."""
    found = []
    for tag in ("ca", "cert"):
        for refid in REFIDS:
            pattern = re.compile(
                rf"\n  <{tag}\b[^>]*>(?:(?!\n  </{tag}>).)*?<refid>{refid}</refid>.*?\n  </{tag}>", re.S)
            match = pattern.search(source)
            if match:
                found.append((pattern, match.group(0)))
    user = re.compile(r"\n    <user\b[^>]*>(?:(?!\n    </user>).)*?<name>lab_ovpn_user</name>.*?\n    </user>", re.S)
    match = user.search(source)
    assert match, "user"
    found.append((user, match.group(0)))
    for tag in ("OpenVPN", "OpenVPNExport"):
        pattern = re.compile(rf"\n    <{tag}\b[^>]*?(?:/>|>.*?\n    </{tag}>)", re.S)
        match = pattern.search(source)
        assert match, tag
        found.append((pattern, match.group(0)))
    assert len(found) == 8, [text[:60] for _, text in found]
    return found

def masked(text):
    text = re.sub(r"<prv>[^<]*</prv>", f"<prv>{MASK}</prv>", text)
    text = re.sub(r"<password>[^<]*</password>", f"<password>{MASK}</password>", text)
    text = re.sub(r"(-----BEGIN OpenVPN Static key V1-----).*?(-----END OpenVPN Static key V1-----)",
                  rf"\1\n{MASK}\n\2", text, flags=re.S)
    return text

def refuse(text):
    """Nothing in text may still be a secret."""
    for prv in re.findall(r"<prv>([^<]*)</prv>", text):
        assert prv == MASK, "a private key is left"
    for password in re.findall(r"<password>([^<]*)</password>", text):
        assert password == MASK, "a password hash is left"
    assert not re.search(r"^[0-9a-f]{32}$", text, re.M), "a static key line is left"
    assert "PRIVATE KEY" not in text, "a private key is left"

source = open(sys.argv[1]).read()
if sys.argv[2] == "write":
    found = items(source)
    body = "".join(text for _, text in found)
    header = ("<!-- The OpenVPN lab openvpn_seed.sh made through the stock GUI on the throwaway VM\n"
              "     (26.7), as its config.xml has it; recorders and tests put each section into\n"
              "     lab.in.xml in its place. -->\n")
    with open(sys.argv[3], "w") as private:
        private.write(header + "<lab>" + body + "\n</lab>\n")
    public = header.replace("as its config.xml has it", "every secret masked") + "<lab>" + masked(body) + "\n</lab>\n"
    refuse(public)
    open(sys.argv[4], "w").write(public)
else:
    lab = open(sys.argv[3]).read()
    for pattern, text in items(lab):
        tag = re.match(r"\n *<([A-Za-z]+)", text).group(1)
        if pattern.search(source):
            source = pattern.sub(lambda _: text, source, count=1)
        elif tag in ("ca", "cert"):
            # a fresh config has none: each goes in before the first </opnsense> child end
            source = source.replace("\n</opnsense>", text + "\n</opnsense>", 1)
        elif tag == "user":
            source = re.sub(r"(\n    </user>)(?!.*\n    </user>)", lambda m: m.group(1) + text, source, count=1, flags=re.S)
        else:
            empty = re.compile(rf"\n    <{tag}\b[^>]*/>")
            if empty.search(source):
                source = empty.sub(lambda _: text, source, count=1)
            else:
                source = source.replace("\n  </OPNsense>", text + "\n  </OPNsense>", 1)
    open(sys.argv[1], "w").write(source)
PY
}

seed() {
  scp_box -P $PORT "$ROOT/tools/goldens/http_setup.php" root@127.0.0.1:/tmp/http-setup.php
  ssh_box -p $PORT root@127.0.0.1 sh <<'GUEST'
set -eu
keys=$(php /tmp/http-setup.php limited-pw-1 page-diagnostics-backup-restore)
auth=$(echo "$keys" | php -r '$k = json_decode(stream_get_contents(STDIN), true)["root"]; echo "{$k["key"]}:{$k["secret"]}";')
post() {
  answer=$(curl -s -u "$auth" -H 'Content-Type: application/json' -d "$2" "http://127.0.0.1:8441/api/$1")
  case "$answer" in *'"result":"saved"'*|*'"result":"ok"'*) ;; *) echo "$1: $answer" >&2; exit 1 ;; esac
  echo "$1: saved" >&2
  echo "$answer" | php -r 'echo json_decode(stream_get_contents(STDIN), true)["uuid"] ?? "";'
}
ca() {
  post trust/ca/add "{\"ca\":{\"refid\":\"$1\",\"action\":\"internal\",\"descr\":\"$2\",\"key_type\":\"prime256v1\",\"digest\":\"sha256\",\"lifetime\":\"3650\",\"country\":\"NZ\",\"state\":\"\",\"city\":\"\",\"organization\":\"ferrowall lab\",\"organizationalunit\":\"\",\"email\":\"\",\"commonname\":\"$2\",\"ocsp_uri\":\"\",\"caref\":\"\",\"crt_payload\":\"\",\"prv_payload\":\"\"}}" >/dev/null
}
cert() {
  post trust/cert/add "{\"cert\":{\"refid\":\"$1\",\"action\":\"internal\",\"descr\":\"$2\",\"caref\":\"$3\",\"cert_type\":\"$4\",\"key_type\":\"prime256v1\",\"digest\":\"sha256\",\"lifetime\":\"397\",\"private_key_location\":\"firewall\",\"country\":\"NZ\",\"state\":\"\",\"city\":\"\",\"organization\":\"\",\"organizationalunit\":\"\",\"email\":\"\",\"commonname\":\"$5\",\"ocsp_uri\":\"\",\"altnames_dns\":\"\",\"altnames_ip\":\"\",\"altnames_uri\":\"\",\"altnames_email\":\"\",\"crt_payload\":\"\",\"csr_payload\":\"\",\"prv_payload\":\"\"}}" >/dev/null
}
ca 6b10000000c01 lab_ovpn_ca
ca 6b10000000c02 lab_other_ca
post auth/user/add '{"user":{"name":"lab_ovpn_user","scrambled_password":"1","descr":"OpenVPN lab user"}}' >/dev/null
cert 6b10000000e01 lab_ovpn_server 6b10000000c01 server_cert vpn.lab.internal
cert 6b10000000e02 lab_ovpn_user 6b10000000c01 usr_cert lab_ovpn_user
cert 6b10000000e03 lab_other_cert 6b10000000c02 usr_cert other.lab.internal
key=$(curl -s -u "$auth" -X POST -H 'Content-Type: application/json' -d '{}' http://127.0.0.1:8441/api/openvpn/instances/gen_key/secret | php -r 'echo json_encode(json_decode(stream_get_contents(STDIN), true)["key"]);')
tls=$(post openvpn/instances/add_static_key "{\"statickey\":{\"mode\":\"crypt\",\"key\":$key,\"description\":\"lab_tls\"}}")
server=$(post openvpn/instances/add "{\"instance\":{\"vpnid\":\"\",\"role\":\"server\",\"description\":\"lab_server\",\"dev_type\":\"tun\",\"proto\":\"udp\",\"port\":\"1195\",\"local\":\"127.0.0.1\",\"topology\":\"subnet\",\"server\":\"203.0.113.0/24\",\"server_ipv6\":\"2001:db8:1195::/64\",\"cert\":\"6b10000000e01\",\"ca\":\"6b10000000c01\",\"verify_client_cert\":\"require\",\"tls_key\":\"$tls\"}}")
post openvpn/instances/add "{\"instance\":{\"vpnid\":\"\",\"role\":\"client\",\"description\":\"lab_client\",\"dev_type\":\"tun\",\"proto\":\"udp\",\"remote\":\"127.0.0.1:1195\",\"cert\":\"6b10000000e02\",\"ca\":\"6b10000000c01\",\"tls_key\":\"$tls\"}}" >/dev/null
post openvpn/instances/add '{"instance":{"vpnid":"","role":"server","enabled":"0","description":"lab_tap","dev_type":"tap","proto":"udp","port":"1196","local":"127.0.0.1","bridge_gateway":"198.51.100.1/24","bridge_pool":"198.51.100.100-198.51.100.150","cert":"6b10000000e01","ca":"6b10000000c01","verify_client_cert":"require"}}' >/dev/null
post openvpn/client_overwrites/add "{\"cso\":{\"enabled\":\"1\",\"servers\":\"$server\",\"common_name\":\"lab_ovpn_user\",\"dns_servers\":\"192.0.2.53\",\"description\":\"lab_cso\"}}" >/dev/null
post "openvpn/export/store_presets/$server" '{"openvpn_export":{"hostname":"vpn.lab.internal","template":"PlainOpenVPN","local_port":"1195","random_local_port":"1","validate_server_cn":"1","cryptoapi":"0","auth_nocache":"0","static_challenge":"0","plain_config":""}}' >/dev/null
GUEST
}

case "${1:-seed}" in
  seed) seed ;;
  record)
    fetch
    sections "$WORK/config.xml" write "$WORK/private.xml" "$OPENVPN_LAB"
    install -m 600 "$WORK/private.xml" "$PRIVATE"
    echo "$OPENVPN_LAB (masked), $PRIVATE"
    ;;
  lab)
    fetch
    sections "$WORK/config.xml" into "$PRIVATE"
    store
    ;;
  start)
    scp_box -P $PORT "$ROOT/tools/goldens/http_setup.php" root@127.0.0.1:/tmp/http-setup.php
    ssh_box -p $PORT root@127.0.0.1 sh <<'GUEST'
set -eu
keys=$(php /tmp/http-setup.php limited-pw-1 page-diagnostics-backup-restore)
auth=$(echo "$keys" | php -r '$k = json_decode(stream_get_contents(STDIN), true)["root"]; echo "{$k["key"]}:{$k["secret"]}";')
curl -s -u "$auth" -X POST -H 'Content-Type: application/json' -d '{}' http://127.0.0.1:8441/api/openvpn/service/reconfigure
echo
GUEST
    ;;
  combine)
    cp "$LAB" "$2"
    sections "$2" into "$OPENVPN_LAB"
    ;;
  *) echo "usage: $0 [seed|record|lab|start|combine <file>]" >&2; exit 2 ;;
esac

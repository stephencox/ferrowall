#!/bin/sh
# On the throwaway VM only (~/vm/opn-26.7/scratch.sh, SSH on 10122): makes the IPsec lab
# the VPN part-2 recordings start from, through the stock GUI's own API with root's API key
# from http_setup.php (26.7 has no page that writes legacy tunnels, so those are written
# into config.xml first):
#   - a loopback device lo1 assigned as LABIPSEC, with IP alias VIPs 192.0.2.1/32 and
#     192.0.2.2/32 (TEST-NET-1) and nothing else;
#   - lab_ipsec_a: IKEv2 192.0.2.1 -> 192.0.2.2, PSK both ways, child lab_child_a
#     198.51.100.1/32 <-> 198.51.100.2/32 (start action none); lab_ipsec_b its mirror
#     (child trapped), so charon connects to itself. Only the IKE SAs come up (`start`
#     initiates lab_ipsec_a's alone): a child SA can't, as both ends' SAs are the same
#     entry in the one kernel's SAD ("File exists");
#   - a pass rule lab_ipsec_pass on LABIPSEC, which has none of its own;
#   - lab_ipsec_cert, disabled: a local pubkey with lab_ipsec_cert, a remote matching the
#     CA lab_ipsec_ca;
#   - a pool lab_pool (198.51.100.128/28), a manual SPD lab_spd on lab_child_a, a disabled
#     VTI lab_vti (reqid 20), key pairs lab_rsa and lab_ecdsa (the API's own gen_key_pair),
#     the PSK lab_psk for 192.0.2.1 / 192.0.2.2;
#   - legacy: phase 1 ikeid 1 (disabled) with a tunnel phase 2 and one with an spd, and
#     phase 1 ikeid 2 (to 192.0.2.99, nobody there) with a route-based phase 2;
#   - IPsec enabled.
# Each secret (the PSK, the legacy pre-shared keys) is random and listed in
# ~/vm/opn-26.7/ipsec_lab.secrets (0600, outside the repository), which record.sh's
# no_keys refuses to see in anything recorded.
# Nothing starts: `start` runs the API's reconfigure, then lab_ipsec_a's IKE SA.
#   sh tools/goldens/ipsec_seed.sh           # seed, as the lab was made
#   sh tools/goldens/ipsec_seed.sh record    # the guest's sections into ipsec_lab.xml
#   sh tools/goldens/ipsec_seed.sh lab       # the recorded sections back into the guest
#   sh tools/goldens/ipsec_seed.sh start     # reconfigure: lab_ipsec_a comes up
#   sh tools/goldens/ipsec_seed.sh combine <file>  # lab.in.xml with them, for recorders
#   sh tools/goldens/ipsec_seed.sh status    # kernel SAs, and child SAs and leases on demand
# The sections are the lab's <ca> and <cert>, <ipsec>, <virtualip>, the LABIPSEC
# interface, and OPNsense's IPsec, Swanctl and Interfaces/loopbacks. `record` writes them
# twice:
#   - crates/ferrowall-model/testdata/xml/ipsec_lab.xml, each secret masked (`masked-key`
#     for a <prv> or <privateKey>, `masked-psk` for a PSK or pre-shared key);
#   - ~/vm/opn-26.7/ipsec_lab.private.xml (0600), unmasked, which `lab` puts back.
# `scratch.sh reset` undoes all of it.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
LAB=$ROOT/crates/ferrowall-model/testdata/xml/lab.in.xml
IPSEC_LAB=$ROOT/crates/ferrowall-model/testdata/xml/ipsec_lab.xml
PRIVATE=$HOME/vm/opn-26.7/ipsec_lab.private.xml
SECRETS=$HOME/vm/opn-26.7/ipsec_lab.secrets
PORT=10122
ssh_box() { sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
scp_box() { sshpass -e scp -q -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
fetch() { scp_box -P $PORT root@127.0.0.1:/conf/config.xml "$WORK/config.xml"; }
store() { scp_box -P $PORT "$WORK/config.xml" root@127.0.0.1:/conf/config.xml; }

# The sections in argv[1]'s config. With argv[2] = "write", they go to argv[3] unmasked
# and argv[4] masked; with "into", argv[3]'s sections replace theirs in argv[1]; with
# "legacy", the legacy tunnels go into argv[1] with the secrets of argv[3].
sections() {
  python3 -I - "$@" <<'PY'
import re, sys
REFIDS = ["6b10000000c11", "6b10000000e11"]
KEY, PSK = "masked-key", "masked-psk"

def block(tag, indent):
    pad = " " * indent
    return re.compile(rf"\n{pad}<{tag}\b[^>]*?(?:/>|>.*?\n{pad}</{tag}>)", re.S)

def items(source):
    found = []
    for tag in ("ca", "cert"):
        for refid in REFIDS:
            pattern = re.compile(
                rf"\n  <{tag}\b[^>]*>(?:(?!\n  </{tag}>).)*?<refid>{refid}</refid>.*?\n  </{tag}>", re.S)
            match = pattern.search(source)
            if match:
                found.append((pattern, match.group(0)))
    for tag, indent in (("ipsec", 2), ("virtualip", 2), ("IPsec", 4), ("Swanctl", 4)):
        pattern = block(tag, indent)
        match = pattern.search(source)
        assert match, tag
        found.append((pattern, match.group(0)))
    interface = re.compile(r"\n    <(opt\d+)>(?:(?!\n    </opt\d+>).)*?<descr>LABIPSEC</descr>.*?\n    </\1>", re.S)
    match = interface.search(source)
    assert match, "LABIPSEC"
    found.append((interface, match.group(0)))
    loopbacks = block("loopbacks", 6)
    match = loopbacks.search(source)
    assert match, "loopbacks"
    found.append((loopbacks, match.group(0)))
    assert len(found) == 8, [text[:60] for _, text in found]
    return found

def masked(text):
    text = re.sub(r"<prv>[^<]*</prv>", f"<prv>{KEY}</prv>", text)
    text = re.sub(r"<privateKey>[^<]*</privateKey>", f"<privateKey>{KEY}</privateKey>", text)
    text = re.sub(r"<Key>[^<]*</Key>", f"<Key>{PSK}</Key>", text)
    text = re.sub(r"<pre-shared-key>[^<]*</pre-shared-key>", f"<pre-shared-key>{PSK}</pre-shared-key>", text)
    return text

def refuse(text):
    for tag, mask in (("prv", KEY), ("privateKey", KEY), ("Key", PSK), ("pre-shared-key", PSK)):
        for value in re.findall(rf"<{tag}>([^<]*)</{tag}>", text):
            assert value == mask, f"a {tag} is left"
    assert "PRIVATE KEY" not in text, "a private key is left"

LEGACY = """
    <phase1>
      <ikeid>1</ikeid>
      <iketype>ikev2</iketype>
      <interface>192.0.2.1</interface>
      <remote-gateway>192.0.2.98</remote-gateway>
      <protocol>inet</protocol>
      <myid_type>myaddress</myid_type>
      <peerid_type>peeraddress</peerid_type>
      <encryption-algorithm>
        <name>aes</name>
        <keylen>256</keylen>
      </encryption-algorithm>
      <hash-algorithm>sha256</hash-algorithm>
      <dhgroup>14</dhgroup>
      <lifetime>28800</lifetime>
      <pre-shared-key>{psk1}</pre-shared-key>
      <authentication_method>pre_shared_key</authentication_method>
      <descr>lab_legacy_off</descr>
      <disabled>1</disabled>
    </phase1>
    <phase1>
      <ikeid>2</ikeid>
      <iketype>ikev1</iketype>
      <mode>main</mode>
      <interface>192.0.2.1</interface>
      <remote-gateway>192.0.2.99</remote-gateway>
      <protocol>inet</protocol>
      <myid_type>myaddress</myid_type>
      <peerid_type>peeraddress</peerid_type>
      <encryption-algorithm>
        <name>aes128gcm16</name>
        <keylen>128</keylen>
      </encryption-algorithm>
      <hash-algorithm>sha512</hash-algorithm>
      <dhgroup>14,19</dhgroup>
      <lifetime>28800</lifetime>
      <pre-shared-key>{psk2}</pre-shared-key>
      <authentication_method>pre_shared_key</authentication_method>
      <descr>lab_legacy_vti</descr>
    </phase1>
    <phase2>
      <ikeid>1</ikeid>
      <uniqid>6b1000000aa01</uniqid>
      <mode>tunnel</mode>
      <reqid>11</reqid>
      <localid>
        <type>network</type>
        <address>198.51.100.16</address>
        <netbits>28</netbits>
      </localid>
      <remoteid>
        <type>address</type>
        <address>198.51.100.40</address>
      </remoteid>
      <protocol>esp</protocol>
      <encryption-algorithm-option>
        <name>aes</name>
        <keylen>auto</keylen>
      </encryption-algorithm-option>
      <encryption-algorithm-option>
        <name>aes256gcm16</name>
      </encryption-algorithm-option>
      <encryption-algorithm-option>
        <name>blowfish</name>
      </encryption-algorithm-option>
      <hash-algorithm-option>hmac_sha256</hash-algorithm-option>
      <hash-algorithm-option>aesxcbc</hash-algorithm-option>
      <pfsgroup>14</pfsgroup>
      <lifetime>3600</lifetime>
      <descr>lab_legacy_tunnel</descr>
    </phase2>
    <phase2>
      <ikeid>1</ikeid>
      <uniqid>6b1000000aa02</uniqid>
      <mode>tunnel</mode>
      <reqid>12</reqid>
      <localid>
        <type>lan</type>
      </localid>
      <remoteid>
        <type>network</type>
        <address>198.51.100.48</address>
        <netbits>28</netbits>
      </remoteid>
      <protocol>esp</protocol>
      <encryption-algorithm-option>
        <name>aes</name>
        <keylen>256</keylen>
      </encryption-algorithm-option>
      <hash-algorithm-option>hmac_sha1</hash-algorithm-option>
      <spd>198.51.100.17/32,198.51.100.18/32</spd>
      <lifetime>3600</lifetime>
      <descr>lab_legacy_spd</descr>
      <disabled>1</disabled>
    </phase2>
    <phase2>
      <ikeid>2</ikeid>
      <uniqid>6b1000000aa03</uniqid>
      <mode>route-based</mode>
      <reqid>13</reqid>
      <tunnel_local>198.51.100.65</tunnel_local>
      <tunnel_remote>198.51.100.66</tunnel_remote>
      <protocol>ah</protocol>
      <encryption-algorithm-option>
        <name>null</name>
      </encryption-algorithm-option>
      <hash-algorithm-option>hmac_sha512</hash-algorithm-option>
      <lifetime>3600</lifetime>
      <descr>lab_legacy_route</descr>
    </phase2>"""

source = open(sys.argv[1]).read()
if sys.argv[2] == "write":
    found = items(source)
    body = "".join(text for _, text in found)
    header = ("<!-- The IPsec lab ipsec_seed.sh made through the stock GUI on the throwaway VM\n"
              "     (26.7), as its config.xml has it; recorders and tests put each section into\n"
              "     lab.in.xml in its place. -->\n")
    with open(sys.argv[3], "w") as private:
        private.write(header + "<lab>" + body + "\n</lab>\n")
    public = header.replace("as its config.xml has it", "every secret masked") + "<lab>" + masked(body) + "\n</lab>\n"
    refuse(public)
    open(sys.argv[4], "w").write(public)
elif sys.argv[2] == "legacy":
    secrets = open(sys.argv[3]).read().split()
    legacy = LEGACY.replace("{psk1}", secrets[1]).replace("{psk2}", secrets[2])
    ipsec = block("ipsec", 2)
    match = ipsec.search(source)
    if match is None:
        source = source.replace("\n</opnsense>", "\n  <ipsec>" + legacy + "\n  </ipsec>\n</opnsense>", 1)
    elif match.group(0).rstrip().endswith("/>"):
        source = ipsec.sub(lambda _: "\n  <ipsec>" + legacy + "\n  </ipsec>", source, count=1)
    else:
        source = source.replace(match.group(0), match.group(0).replace("\n  </ipsec>", legacy + "\n  </ipsec>"), 1)
    open(sys.argv[1], "w").write(source)
else:
    lab = open(sys.argv[3]).read()
    for pattern, text in items(lab):
        tag = re.match(r"\n *<([A-Za-z0-9]+)", text).group(1)
        if pattern.search(source):
            source = pattern.sub(lambda _: text, source, count=1)
        elif tag in ("ca", "cert", "ipsec", "virtualip"):
            source = source.replace("\n</opnsense>", text + "\n</opnsense>", 1)
        elif tag.startswith("opt"):
            source = source.replace("\n  </interfaces>", text + "\n  </interfaces>", 1)
        elif tag == "loopbacks":
            interfaces = re.compile(r"\n    <Interfaces\b[^>]*?(?:/>|>.*?\n    </Interfaces>)", re.S)
            match = interfaces.search(source)
            if match is None:
                source = source.replace("\n  </OPNsense>", "\n    <Interfaces>" + text + "\n    </Interfaces>\n  </OPNsense>", 1)
            elif match.group(0).rstrip().endswith("/>"):
                source = interfaces.sub(lambda _: "\n    <Interfaces>" + text + "\n    </Interfaces>", source, count=1)
            else:
                source = source.replace(match.group(0), match.group(0).replace("\n    </Interfaces>", text + "\n    </Interfaces>"), 1)
        else:
            empty = re.compile(rf"\n    <{tag}\b[^>]*/>")
            if empty.search(source):
                source = empty.sub(lambda _: text, source, count=1)
            else:
                source = source.replace("\n  </OPNsense>", text + "\n  </OPNsense>", 1)
    open(sys.argv[1], "w").write(source)
PY
}

guest_api() {
  scp_box -P $PORT "$ROOT/tools/goldens/http_setup.php" root@127.0.0.1:/tmp/http-setup.php
  ssh_box -p $PORT root@127.0.0.1 sh
}

seed() {
  umask 077
  if [ ! -s "$SECRETS" ]; then
    for _ in 1 2 3; do
      python3 -I -c 'import secrets; print(secrets.token_urlsafe(24))'
    done >"$SECRETS"
  fi
  chmod 600 "$SECRETS"
  fetch
  sections "$WORK/config.xml" legacy "$SECRETS"
  store
  psk=$(sed -n 1p "$SECRETS")
  { echo "psk='$psk'"; cat <<'GUEST'
set -eu
keys=$(php /tmp/http-setup.php limited-pw-1 page-diagnostics-backup-restore)
auth=$(echo "$keys" | php -r '$k = json_decode(stream_get_contents(STDIN), true)["root"]; echo "{$k["key"]}:{$k["secret"]}";')
call() {
  curl -s -u "$auth" -H 'Content-Type: application/json' -d "$2" "http://127.0.0.1:8441/api/$1"
}
post() {
  answer=$(call "$1" "$2")
  case "$answer" in *'"result":"saved"'*|*'"result":"ok"'*|*'"status":"ok"'*) ;; *) echo "$1: $answer" >&2; exit 1 ;; esac
  echo "$1: saved" >&2
  echo "$answer" | php -r 'echo json_decode(stream_get_contents(STDIN), true)["uuid"] ?? "";'
}
post trust/ca/add '{"ca":{"refid":"6b10000000c11","action":"internal","descr":"lab_ipsec_ca","key_type":"prime256v1","digest":"sha256","lifetime":"3650","country":"NZ","state":"","city":"","organization":"ferrowall lab","organizationalunit":"","email":"","commonname":"lab_ipsec_ca","ocsp_uri":"","caref":"","crt_payload":"","prv_payload":""}}' >/dev/null
post trust/cert/add '{"cert":{"refid":"6b10000000e11","action":"internal","descr":"lab_ipsec_cert","caref":"6b10000000c11","cert_type":"server_cert","key_type":"prime256v1","digest":"sha256","lifetime":"397","private_key_location":"firewall","country":"NZ","state":"","city":"","organization":"","organizationalunit":"","email":"","commonname":"ipsec.lab.internal","ocsp_uri":"","altnames_dns":"","altnames_ip":"","altnames_uri":"","altnames_email":"","crt_payload":"","csr_payload":"","prv_payload":""}}' >/dev/null
post interfaces/loopback_settings/add_item '{"loopback":{"description":"lab_ipsec_loopback"}}' >/dev/null
post interfaces/loopback_settings/reconfigure '{}' >/dev/null
# configd keeps assign-opts for 30 seconds (cache_ttl): the new device shows after.
sleep 31
post interfaces/assignment/add_item '{"interface":{"if":"lo1","descr":"LABIPSEC","lock":"0"}}' >/dev/null
opt=$(php -r 'require_once "config.inc"; foreach ($config["interfaces"] as $k => $v) { if (($v["descr"] ?? "") == "LABIPSEC") echo $k; }')
# An assignment starts disabled, and a disabled interface takes no VIP.
php -r 'require_once "config.inc"; require_once "util.inc"; $config["interfaces"][$argv[1]]["enable"] = "1"; write_config("LABIPSEC enabled");' "$opt"
configctl interface reconfigure "$opt" >/dev/null
post interfaces/vip_settings/add_item "{\"vip\":{\"interface\":\"$opt\",\"mode\":\"ipalias\",\"network\":\"192.0.2.1/32\",\"descr\":\"lab_ipsec_local\"}}" >/dev/null
post interfaces/vip_settings/add_item "{\"vip\":{\"interface\":\"$opt\",\"mode\":\"ipalias\",\"network\":\"192.0.2.2/32\",\"descr\":\"lab_ipsec_remote\"}}" >/dev/null
post interfaces/vip_settings/reconfigure '{}' >/dev/null
# LABIPSEC has no rules of its own: IKE between its two addresses needs one.
post firewall/filter/add_rule "{\"rule\":{\"enabled\":\"1\",\"action\":\"pass\",\"quick\":\"1\",\"interface\":\"$opt\",\"direction\":\"in\",\"ipprotocol\":\"inet\",\"protocol\":\"any\",\"source_net\":\"any\",\"destination_net\":\"any\",\"description\":\"lab_ipsec_pass\"}}" >/dev/null
call firewall/filter/apply '{}' >/dev/null
pair() {
  generated=$(curl -s -u "$auth" "http://127.0.0.1:8441/api/ipsec/key_pairs/gen_key_pair/$1/$2")
  body=$(echo "$generated" | php -r '$g = json_decode(stream_get_contents(STDIN), true); echo json_encode(["keyPair" => ["name" => $argv[1], "keyType" => $argv[2], "publicKey" => $g["pubkey"], "privateKey" => $g["privkey"]]]);' "$3" "$1")
  post ipsec/key_pairs/add_item "$body" >/dev/null
}
pair rsa 2048 lab_rsa
pair ecdsa 384 lab_ecdsa
post ipsec/pre_shared_keys/add_item "{\"preSharedKey\":{\"ident\":\"192.0.2.1\",\"remote_ident\":\"192.0.2.2\",\"keyType\":\"PSK\",\"Key\":\"$psk\",\"description\":\"lab_psk\"}}" >/dev/null
post ipsec/pools/add '{"pool":{"enabled":"1","name":"lab_pool","addrs":"198.51.100.128/28","dns":""}}' >/dev/null
connection() {
  post ipsec/connections/add_connection "{\"connection\":{\"enabled\":\"$4\",\"version\":\"2\",\"local_addrs\":\"$2\",\"remote_addrs\":\"$3\",\"description\":\"$1\"}}"
}
side() {
  post "ipsec/connections/add_$1" "{\"$1\":{\"enabled\":\"1\",\"connection\":\"$2\",\"round\":\"0\",\"auth\":\"$3\",\"id\":\"$4\",$5\"description\":\"$6\"}}" >/dev/null
}
child() {
  post ipsec/connections/add_child "{\"child\":{\"enabled\":\"1\",\"connection\":\"$1\",\"start_action\":\"$2\",\"mode\":\"tunnel\",\"local_ts\":\"$3\",\"remote_ts\":\"$4\",\"description\":\"$5\"}}"
}
a=$(connection lab_ipsec_a 192.0.2.1 192.0.2.2 1)
side local "$a" psk 192.0.2.1 "" lab_local_a
side remote "$a" psk 192.0.2.2 "" lab_remote_a
child_a=$(child "$a" none 198.51.100.1/32 198.51.100.2/32 lab_child_a)
b=$(connection lab_ipsec_b 192.0.2.2 192.0.2.1 1)
side local "$b" psk 192.0.2.2 "" lab_local_b
side remote "$b" psk 192.0.2.1 "" lab_remote_b
child "$b" trap 198.51.100.2/32 198.51.100.1/32 lab_child_b >/dev/null
c=$(connection lab_ipsec_cert ipsec.lab.internal 192.0.2.97 0)
side local "$c" pubkey ipsec.lab.internal '"certs":"6b10000000e11",' lab_local_cert
side remote "$c" pubkey "" '"cacerts":"6b10000000c11",' lab_remote_cert
post ipsec/vti/add '{"vti":{"enabled":"0","reqid":"20","local":"192.0.2.1","remote":"192.0.2.2","tunnel_local":"198.51.100.81","tunnel_remote":"198.51.100.82","description":"lab_vti"}}' >/dev/null
post ipsec/manual_spd/add "{\"spd\":{\"enabled\":\"1\",\"protocol\":\"esp\",\"reqid\":\"\",\"connection_child\":\"$child_a\",\"source\":\"198.51.100.1/32\",\"destination\":\"\",\"description\":\"lab_spd\"}}" >/dev/null
post ipsec/connections/toggle/1 '{}' >/dev/null
GUEST
  } | guest_api
}

case "${1:-seed}" in
  seed) seed ;;
  record)
    fetch
    sections "$WORK/config.xml" write "$WORK/private.xml" "$IPSEC_LAB"
    install -m 600 "$WORK/private.xml" "$PRIVATE"
    echo "$IPSEC_LAB (masked), $PRIVATE"
    ;;
  lab)
    fetch
    sections "$WORK/config.xml" into "$PRIVATE"
    store
    ;;
  start)
    guest_api <<'GUEST'
set -eu
keys=$(php /tmp/http-setup.php limited-pw-1 page-diagnostics-backup-restore)
auth=$(echo "$keys" | php -r '$k = json_decode(stream_get_contents(STDIN), true)["root"]; echo "{$k["key"]}:{$k["secret"]}";')
curl -s -u "$auth" -X POST -H 'Content-Type: application/json' -d '{}' http://127.0.0.1:8441/api/interfaces/vip_settings/reconfigure
curl -s -u "$auth" -X POST -H 'Content-Type: application/json' -d '{}' http://127.0.0.1:8441/api/ipsec/service/reconfigure
echo
sleep 5
a=$(php -r 'require_once "config.inc"; foreach ($config["OPNsense"]["Swanctl"]["Connections"]["Connection"] as $c) { if ($c["description"] == "lab_ipsec_a") echo $c["@attributes"]["uuid"]; }')
swanctl --initiate --ike "$a" 2>&1 | tail -n 1
GUEST
    ;;
  combine)
    cp "$LAB" "$2"
    sections "$2" into "$IPSEC_LAB"
    ;;
  status)
    # What one box can't show of its own: a child SA (both ends would be the same SAD
    # entry) and an online lease (no mobile client). The kernel gets two real SAs of its own
    # (AH with an all-zero placeholder key, nothing secret; reqid 11 is a legacy phase 2's,
    # 1 nobody's);
    # list_status.py and list_leases.py are wrapped to print /tmp/ferrowall-lab/*.json while
    # it exists: the live answers with child SAs and leases added, for PHP's controllers to
    # work over. `/tmp/ferrowall-status.sh on|off` switches them; http.sh's guest cases do.
    guest_api <<'GUEST'
set -eu
echo 'delete 192.0.2.1 192.0.2.2 ah 0x00001001;' | setkey -c >/dev/null 2>&1 || true
echo 'delete 192.0.2.2 192.0.2.1 ah 0x00001002;' | setkey -c >/dev/null 2>&1 || true
setkey -c <<'KEYS'
add 192.0.2.1 192.0.2.2 ah 0x00001001 -m tunnel -u 11 -A hmac-sha2-256 0x0000000000000000000000000000000000000000000000000000000000000000;
add 192.0.2.2 192.0.2.1 ah 0x00001002 -m tunnel -u 1 -A hmac-sha2-256 0x0000000000000000000000000000000000000000000000000000000000000000;
KEYS
cd /usr/local/opnsense/scripts/ipsec
for script in list_status list_leases; do
  [ -f "$script.py.lab-orig" ] || cp "$script.py" "$script.py.lab-orig"
  cat > "$script.py" <<WRAP
#!/usr/local/bin/python3
import os, sys
name = 'leases' if '--leases' in sys.argv else ('pools' if '$script' == 'list_leases' else 'status')
crafted = '/tmp/ferrowall-lab/%s.json' % name
if os.path.exists(crafted):
    print(open(crafted).read().strip())
else:
    os.execv('/usr/local/bin/python3', ['python3', '/usr/local/opnsense/scripts/ipsec/$script.py.lab-orig'] + sys.argv[1:])
WRAP
  chmod 755 "$script.py"
done
cat > /tmp/ferrowall-status.sh <<'SWITCH'
#!/bin/sh
# on: the kernel's two lab SAs, and the crafted answers from the live ones; off: the live
# answers again; flush: no SAs in the kernel at all.
set -eu
if [ "$1" = off ]; then rm -rf /tmp/ferrowall-lab; exit 0; fi
if [ "$1" = flush ]; then setkey -F; exit 0; fi
echo 'delete 192.0.2.1 192.0.2.2 ah 0x00001001;' | setkey -c >/dev/null 2>&1 || true
echo 'delete 192.0.2.2 192.0.2.1 ah 0x00001002;' | setkey -c >/dev/null 2>&1 || true
setkey -c <<'KEYS'
add 192.0.2.1 192.0.2.2 ah 0x00001001 -m tunnel -u 11 -A hmac-sha2-256 0x0000000000000000000000000000000000000000000000000000000000000000;
add 192.0.2.2 192.0.2.1 ah 0x00001002 -m tunnel -u 1 -A hmac-sha2-256 0x0000000000000000000000000000000000000000000000000000000000000000;
KEYS
rm -rf /tmp/ferrowall-lab
live=$(configctl ipsec list status)
mkdir -p /tmp/ferrowall-lab
echo "$live" | /usr/local/bin/python3 -c '
import json, sys
status = json.load(sys.stdin)
child = lambda name, reqid, uid, bytes_in, bytes_out, installed: {
    "name": name, "uniqueid": uid, "reqid": reqid, "state": "INSTALLED", "mode": "TUNNEL",
    "protocol": "ESP", "spi-in": "c0000%s01" % uid, "spi-out": "c0000%s02" % uid,
    "encr-alg": "AES_GCM_16", "encr-keysize": "128", "dh-group": "CURVE_25519",
    "bytes-in": bytes_in, "packets-in": "3", "bytes-out": bytes_out, "packets-out": "4",
    "rekey-time": "3000", "life-time": "3400", "install-time": installed,
    "local-ts": ["198.51.100.1/32"], "remote-ts": ["198.51.100.2/32", "198.51.100.3/32"]}
for conn, payload in status.items():
    for sa in payload.get("sas", []):
        if conn.startswith("55fc29b4"):
            sa["child-sas"] = {
                "lab_child_a-1": child("8e1f45c6-52fb-4af5-8733-d6bac3a2bdbd", "1", "1", "100", "200", "60"),
                "lab_legacy-2": child("con1", "11", "2", "1000", "2000", "30"),
            }
        else:
            sa["child-sas"] = {}
json.dump(status, open("/tmp/ferrowall-lab/status.json", "w"))
pools = {"lab_pool": {"name": "lab_pool", "net": "198.51.100.129", "online": 1, "offline": 1, "size": 14}}
json.dump({"pools": pools}, open("/tmp/ferrowall-lab/pools.json", "w"))
json.dump({"pools": pools, "leases": [
    {"pool": "lab_pool", "address": "198.51.100.129", "online": True, "user": "user@lab.internal"},
    {"pool": "lab_pool", "address": "198.51.100.130", "online": False, "user": "other@lab.internal"}]},
    open("/tmp/ferrowall-lab/leases.json", "w"))
'
SWITCH
chmod 755 /tmp/ferrowall-status.sh
setkey -D | head -4
GUEST
    ;;
  *) echo "usage: $0 [seed|record|lab|start|combine <file>|status]" >&2; exit 2 ;;
esac

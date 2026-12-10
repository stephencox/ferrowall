#!/bin/sh
# On the throwaway VM only (~/vm/opn-26.7/scratch.sh, SSH on 10122): makes the WireGuard
# lab the VPN part-3 recordings start from, through the stock GUI's own API with root's API
# key from http_setup.php. Nothing touches LAN or vtnet0; the tunnels run over 127.0.0.1:
#   - lab_wg_a: port 51830, 203.0.113.1/25 and 2001:db8:a::1/64, routes off, peer
#     lab_peer_b;
#   - lab_wg_b: port 51831, 203.0.113.129/25, routes off, peer lab_peer_a;
#   - lab_wg_off (disabled): port 51832, 203.0.113.253/30, routes off with gateway
#     203.0.113.254, debug on;
#   - lab_peer_a (A's public key, 127.0.0.1:51830, 203.0.113.1/32, keepalive 25) and
#     lab_peer_b (B's, 127.0.0.1:51831, 203.0.113.129/32, keepalive 25), sharing a PSK, so
#     wg0 and wg1 shake hands with each other;
#   - lab_peer_spare (disabled, on lab_wg_a and lab_wg_off, the all-zero test PSK,
#     203.0.113.2/32 and 2001:db8:a::2/128) and lab_peer_none (on no instance);
#   - WireGuard enabled.
# The keys are made once by the guest's `wg genkey`. The private keys and the PSK are listed
# in ~/vm/opn-26.7/wireguard_lab.secrets (0600, outside the repository); the public keys,
# with the all-zero test key, in tools/goldens/wireguard_lab.public. record.sh's no_keys
# refuses every WireGuard-form key in anything recorded unless that file lists it.
#   sh tools/goldens/wireguard_seed.sh           # seed, as the lab was made
#   sh tools/goldens/wireguard_seed.sh record    # the guest's section into wireguard_lab.xml
#   sh tools/goldens/wireguard_seed.sh lab       # the recorded section back into the guest
#   sh tools/goldens/wireguard_seed.sh start     # reconfigure, and wait for both handshakes
#   sh tools/goldens/wireguard_seed.sh combine <file>  # lab.in.xml with it, for recorders
#   sh tools/goldens/wireguard_seed.sh status    # Status answers on demand (see below)
# The sections are OPNsense's <wireguard> (client, general, server) and the WireGuard
# interface group in <interfaces>. `record` writes them twice:
#   - crates/ferrowall-model/testdata/xml/wireguard_lab.xml, each private key and real PSK
#     masked as `masked-key`;
#   - ~/vm/opn-26.7/wireguard_lab.private.xml (0600), unmasked, which `lab` puts back.
# `scratch.sh reset` undoes all of it.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
LAB=$ROOT/crates/ferrowall-model/testdata/xml/lab.in.xml
WIREGUARD_LAB=$ROOT/crates/ferrowall-model/testdata/xml/wireguard_lab.xml
PUBLIC=$ROOT/tools/goldens/wireguard_lab.public
PRIVATE=$HOME/vm/opn-26.7/wireguard_lab.private.xml
SECRETS=$HOME/vm/opn-26.7/wireguard_lab.secrets
ZERO=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=
PORT=10122
ssh_box() { sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
scp_box() { sshpass -e scp -q -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
fetch() { scp_box -P $PORT root@127.0.0.1:/conf/config.xml "$WORK/config.xml"; }
store() { scp_box -P $PORT "$WORK/config.xml" root@127.0.0.1:/conf/config.xml; }

# The WireGuard sections of argv[1]'s config: OPNsense's <wireguard> and the interface
# group. With argv[2] = "write", they go to argv[3] unmasked and argv[4] masked; with
# "into", argv[3]'s sections replace theirs in argv[1] (the group added if missing).
sections() {
  python3 -I - "$@" <<'PY'
import re, sys
KEY, ZERO = "masked-key", "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="
MODEL = re.compile(r"\n    <wireguard>\s*?\n      <client\b.*?\n    </wireguard>", re.S)
GROUP = re.compile(r"\n    <wireguard>\s*?\n      <internal_dynamic>.*?\n    </wireguard>", re.S)

def sections(source):
    found = []
    for name, pattern in (("model", MODEL), ("group", GROUP)):
        match = pattern.search(source)
        assert match, name
        found.append(match.group(0))
    return found

def masked(text):
    text = re.sub(r"<privkey>[^<]+</privkey>", f"<privkey>{KEY}</privkey>", text)
    return re.sub(r"<psk>([^<]+)</psk>", lambda m: m.group(0) if m.group(1) == ZERO else f"<psk>{KEY}</psk>", text)

source = open(sys.argv[1]).read()
if sys.argv[2] == "write":
    body = "".join(sections(source))
    header = ("<!-- The WireGuard lab wireguard_seed.sh made through the stock GUI on the throwaway\n"
              "     VM (26.7), as its config.xml has it: OPNsense's <wireguard> and the WireGuard\n"
              "     interface group reconfigure registers; recorders and tests put each into\n"
              "     lab.in.xml in its place. -->\n")
    with open(sys.argv[3], "w") as private:
        private.write(header + "<lab>" + body + "\n</lab>\n")
    public = masked(body)
    for tag in ("privkey", "psk"):
        for value in re.findall(rf"<{tag}>([^<]*)</{tag}>", public):
            assert value in (KEY, ZERO), f"a {tag} is left"
    open(sys.argv[4], "w").write(header.replace("as its config.xml has it", "every secret masked") + "<lab>" + public + "\n</lab>\n")
else:
    model, group = sections(open(sys.argv[3]).read())
    source = MODEL.sub(lambda _: model, source, count=1) if MODEL.search(source) else source.replace("\n  </OPNsense>", model + "\n  </OPNsense>", 1)
    source = GROUP.sub(lambda _: group, source, count=1) if GROUP.search(source) else source.replace("\n  </interfaces>", group + "\n  </interfaces>", 1)
    open(sys.argv[1], "w").write(source)
PY
}

guest_api() {
  scp_box -P $PORT "$ROOT/tools/goldens/http_setup.php" root@127.0.0.1:/tmp/http-setup.php
  ssh_box -p $PORT root@127.0.0.1 sh
}

# Five key pairs (A, B, off, spare, none) and a PSK, made once on the guest: the secrets
# file gets the private keys and the PSK, the public file the public keys and the zero key.
keys() {
  umask 077
  if [ ! -s "$SECRETS" ]; then
    ssh_box -p $PORT root@127.0.0.1 sh >"$WORK/keys" <<'GUEST'
for _ in 1 2 3 4 5; do k=$(wg genkey); echo "$k $(echo "$k" | wg pubkey)"; done
wg genpsk
GUEST
    { head -n 5 "$WORK/keys" | cut -d' ' -f1; sed -n 6p "$WORK/keys"; } >"$SECRETS"
    { head -n 5 "$WORK/keys" | cut -d' ' -f2; echo "$ZERO"; } >"$PUBLIC"
  fi
  chmod 600 "$SECRETS"
}

seed() {
  keys
  {
    i=1
    for name in a b off spare none; do
      echo "priv_$name='$(sed -n "${i}p" "$SECRETS")'"
      echo "pub_$name='$(sed -n "${i}p" "$PUBLIC")'"
      i=$((i + 1))
    done
    echo "psk='$(sed -n 6p "$SECRETS")'"
    echo "zero='$ZERO'"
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
server() {
  post wireguard/server/add_server "{\"server\":{\"enabled\":\"$2\",\"name\":\"$1\",\"pubkey\":\"$3\",\"privkey\":\"$4\",\"port\":\"$5\",\"mtu\":\"\",\"dns\":\"\",\"tunneladdress\":\"$6\",\"carp_depend_on\":\"\",\"peers\":\"\",\"disableroutes\":\"1\",\"gateway\":\"$7\",\"debug\":\"$8\"}}"
}
client() {
  post wireguard/client/add_client "{\"client\":{\"enabled\":\"$2\",\"name\":\"$1\",\"pubkey\":\"$3\",\"psk\":\"$4\",\"tunneladdress\":\"$5\",\"serveraddress\":\"$6\",\"serverport\":\"$7\",\"servers\":\"$8\",\"keepalive\":\"$9\"}}" >/dev/null
}
a=$(server lab_wg_a 1 "$pub_a" "$priv_a" 51830 203.0.113.1/25,2001:db8:a::1/64 "" 0)
b=$(server lab_wg_b 1 "$pub_b" "$priv_b" 51831 203.0.113.129/25 "" 0)
off=$(server lab_wg_off 0 "$pub_off" "$priv_off" 51832 203.0.113.253/30 203.0.113.254 1)
client lab_peer_a 1 "$pub_a" "$psk" 203.0.113.1/32 127.0.0.1 51830 "$b" 25
client lab_peer_b 1 "$pub_b" "$psk" 203.0.113.129/32 127.0.0.1 51831 "$a" 25
client lab_peer_spare 0 "$pub_spare" "$zero" 203.0.113.2/32,2001:db8:a::2/128 "" "" "$a,$off" ""
client lab_peer_none 1 "$pub_none" "" 203.0.113.3/32 "" "" "" ""
post wireguard/general/set '{"general":{"enabled":"1"}}' >/dev/null
GUEST
  } | guest_api
}

case "${1:-seed}" in
  seed) seed ;;
  record)
    fetch
    sections "$WORK/config.xml" write "$WORK/private.xml" "$WIREGUARD_LAB"
    install -m 600 "$WORK/private.xml" "$PRIVATE"
    echo "$WIREGUARD_LAB (masked), $PRIVATE"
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
curl -s -u "$auth" -X POST -H 'Content-Type: application/json' -d '{}' http://127.0.0.1:8441/api/wireguard/service/reconfigure
echo
n=0
until [ "$(wg show all latest-handshakes | awk '$3 > 0' | wc -l)" -ge 2 ]; do
  n=$((n + 1))
  [ $n -lt 30 ] || { echo "no handshakes" >&2; wg show all latest-handshakes >&2; exit 1; }
  sleep 2
done
wg show all latest-handshakes | awk '{print $1, ($3 > 0 ? "handshake" : "none")}'
GUEST
    ;;
  combine)
    cp "$LAB" "$2"
    sections "$2" into "$WIREGUARD_LAB"
    ;;
  status)
    # What one box shows of its own is two devices up with fresh handshakes. For the rest of
    # what ServiceController::showAction() handles, wg_show.py is wrapped to print
    # /tmp/ferrowall-lab/wg.txt while it exists, `{ago:N}` in it read as the time N seconds
    # ago: a device no instance owns, a device down, peers last seen 10 and 1000 seconds
    # ago and never, a peer key two devices share; or an empty, failed or missing answer.
    # PHP's controller works over it as over the real one. `/tmp/ferrowall-wg.sh
    # lab|empty|failed|nothing|off` switches it; http.sh's guest cases do.
    guest_api <<'GUEST'
set -eu
cd /usr/local/opnsense/scripts/wireguard
[ -f wg_show.py.lab-orig ] || cp wg_show.py wg_show.py.lab-orig
cat > wg_show.py <<'WRAP'
#!/usr/local/bin/python3
import os, re, sys, time
crafted = '/tmp/ferrowall-lab/wg.txt'
if os.path.exists(crafted):
    now = int(time.time())
    print(re.sub(r'\{ago:(\d+)\}', lambda m: str(now - int(m.group(1))), open(crafted).read()), end='')
    sys.exit(0)
os.execv(sys.executable, [sys.executable, __file__ + '.lab-orig'] + sys.argv[1:])
WRAP
chmod 755 wg_show.py
cat > /tmp/ferrowall-wg.sh <<'SWITCH'
#!/bin/sh
# lab|empty|failed|nothing: wg_show.py prints that answer; off: the real one again.
A=uMq+8r/suFx8ZZSFZvMJcBhqm0IXwnP3G9QVJyqXBFM=
B=PTZNLf1WWovvdQCzBZgETVXumzy5jckGTNMCVekj4zA=
SPARE=wlmyoKYtYZpmd3zdZuFAaLomai3rOEX7NOgtCME56AM=
NONE=mWoZxeJNDOGtZLjmSukFrJCWFWjgArTEfdQ7anIQ3Hg=
mkdir -p /tmp/ferrowall-lab
case "$1" in
  lab) cat > /tmp/ferrowall-lab/wg.txt <<EOF
{"records":[{"if":"wg0","type":"interface","public-key":"$A","listen-port":"51830","fwmark":"off","endpoint":"51830","status":"up"},{"if":"wg0","type":"peer","public-key":"$B","endpoint":"127.0.0.1:51831","allowed-ips":"203.0.113.129/32","latest-handshake":{ago:10},"transfer-rx":1234,"transfer-tx":567890,"persistent-keepalive":"25"},{"if":"wg0","type":"peer","public-key":"$SPARE","endpoint":"(none)","allowed-ips":"203.0.113.2/32,2001:db8:a::2/128","latest-handshake":{ago:1000},"transfer-rx":0,"transfer-tx":92,"persistent-keepalive":"off"},{"if":"wg0","type":"peer","public-key":"$NONE","endpoint":"(none)","allowed-ips":"203.0.113.3/32","latest-handshake":0,"transfer-rx":0,"transfer-tx":0,"persistent-keepalive":"off"},{"if":"wg1","type":"interface","public-key":"$B","listen-port":"51831","fwmark":"off","endpoint":"51831","status":"down"},{"if":"wg1","type":"peer","public-key":"$A","endpoint":"127.0.0.1:51830","allowed-ips":"203.0.113.1/32","latest-handshake":{ago:10},"transfer-rx":2048,"transfer-tx":1099511627776,"persistent-keepalive":"25"},{"if":"wg7","type":"interface","public-key":"","listen-port":"51899","fwmark":"off","endpoint":"51899","status":"up"},{"if":"wg7","type":"peer","public-key":"$A","endpoint":"(none)","allowed-ips":"(none)","latest-handshake":0,"transfer-rx":0,"transfer-tx":0,"persistent-keepalive":"off"}],"status":"ok"}
EOF
  ;;
  empty) echo '{"records":[],"status":"ok"}' > /tmp/ferrowall-lab/wg.txt ;;
  failed) echo '{"status":"failed"}' > /tmp/ferrowall-lab/wg.txt ;;
  nothing) : > /tmp/ferrowall-lab/wg.txt ;;
  off) rm -f /tmp/ferrowall-lab/wg.txt ;;
esac
SWITCH
chmod 755 /tmp/ferrowall-wg.sh
echo wrapped
GUEST
    ;;
  *) echo "usage: $0 [seed|record|lab|start|combine <file>|status]" >&2; exit 2 ;;
esac

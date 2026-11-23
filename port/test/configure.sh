#!/bin/sh
# On the throwaway VM: the helpers are valid PHP, refuse an unknown step, and configd runs
# them; the Trust helper's every step with a lab CA (test/trust-check.php). The crash helper's `upload` is never run: it sends to crash.opnsense.org.
# The backup helper's providers (none on a core box) and rrd_export. The interfaces helper
# on the wtap radio the seed makes (tools/goldens/interfaces_seed.sh wireless, run first):
# its ifconfig list and clone steps, and `destroy` refusing what isn't a configured clone.
# The firewall helper's steps. The OpenVPN helper's, with the OpenVPN lab in place
# (tools/goldens/openvpn_seed.sh lab; skipped without it, test/openvpn-check.php). The IPsec
# helper's key and generate steps (keys made and parsed in place, nothing of the lab needed).
#   sh port/test/configure.sh      (from the repository root, with the VM running)
set -eu
O="-o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR"
export SSHPASS="${PARITY_PASS:-opnsense}"
cd "$(dirname "$0")/.."
sh ../tools/goldens/interfaces_seed.sh wireless >/dev/null
sshpass -e scp $O -P 10122 files/ferrowall-configure.php root@127.0.0.1:/tmp/ferrowall-configure.php >/dev/null
sshpass -e scp $O -P 10122 files/ferrowall-crash.php root@127.0.0.1:/tmp/ferrowall-crash.php >/dev/null
sshpass -e scp $O -P 10122 files/ferrowall-trust.php root@127.0.0.1:/tmp/ferrowall-trust.php >/dev/null
sshpass -e scp $O -P 10122 files/ferrowall-backup.php root@127.0.0.1:/tmp/ferrowall-backup.php >/dev/null
sshpass -e scp $O -P 10122 files/ferrowall-interfaces.php root@127.0.0.1:/tmp/ferrowall-interfaces.php >/dev/null
sshpass -e scp $O -P 10122 files/ferrowall-firewall.php root@127.0.0.1:/tmp/ferrowall-firewall.php >/dev/null
sshpass -e scp $O -P 10122 files/ferrowall-openvpn.php root@127.0.0.1:/tmp/ferrowall-openvpn.php >/dev/null
sshpass -e scp $O -P 10122 files/ferrowall-ipsec.php root@127.0.0.1:/tmp/ferrowall-ipsec.php >/dev/null
sshpass -e scp $O -P 10122 test/openvpn-check.php root@127.0.0.1:/tmp/ferrowall-openvpn-check.php >/dev/null
sshpass -e scp $O -P 10122 test/trust-check.php root@127.0.0.1:/tmp/ferrowall-trust-check.php >/dev/null
sshpass -e scp $O -P 10122 files/actions_ferrowall.conf root@127.0.0.1:/tmp/actions_ferrowall.conf >/dev/null
sshpass -e ssh $O -p 10122 root@127.0.0.1 sh <<'GUEST'
set -eu
mkdir -p /usr/local/ferrowall/libexec
install -m 0755 /tmp/ferrowall-configure.php /usr/local/ferrowall/libexec/ferrowall-configure.php
install -m 0755 /tmp/ferrowall-crash.php /usr/local/ferrowall/libexec/ferrowall-crash.php
install -m 0755 /tmp/ferrowall-trust.php /usr/local/ferrowall/libexec/ferrowall-trust.php
install -m 0755 /tmp/ferrowall-backup.php /usr/local/ferrowall/libexec/ferrowall-backup.php
install -m 0755 /tmp/ferrowall-interfaces.php /usr/local/ferrowall/libexec/ferrowall-interfaces.php
install -m 0755 /tmp/ferrowall-firewall.php /usr/local/ferrowall/libexec/ferrowall-firewall.php
install -m 0755 /tmp/ferrowall-openvpn.php /usr/local/ferrowall/libexec/ferrowall-openvpn.php
install -m 0755 /tmp/ferrowall-ipsec.php /usr/local/ferrowall/libexec/ferrowall-ipsec.php
install -m 0644 /tmp/actions_ferrowall.conf /usr/local/opnsense/service/conf/actions.d/actions_ferrowall.conf
service configd restart >/dev/null
php -l /usr/local/ferrowall/libexec/ferrowall-configure.php
php -l /usr/local/ferrowall/libexec/ferrowall-crash.php
php -l /usr/local/ferrowall/libexec/ferrowall-trust.php
php -l /usr/local/ferrowall/libexec/ferrowall-backup.php
php -l /usr/local/ferrowall/libexec/ferrowall-interfaces.php
php -l /usr/local/ferrowall/libexec/ferrowall-firewall.php
php -l /usr/local/ferrowall/libexec/ferrowall-openvpn.php
php -l /usr/local/ferrowall/libexec/ferrowall-ipsec.php
# configd answers a failed script with its own "Execute error" (the reason goes to its log).
test "$(configctl ferrowall configure nosuchstep | head -1)" = "Execute error"
# Every step the helper offers runs through configd.
for step in timezone hostname login kernel powerd; do
  test "$(configctl ferrowall configure $step)" = "OK" || { echo "step $step failed"; exit 1; }
done
test "$(configctl ferrowall crash nosuchstep | head -1)" = "Execute error"
# info: the header's program output, as JSON with the four values.
configctl ferrowall crash info | php -r '$i = json_decode(stream_get_contents(STDIN), true);
  foreach (["plugins", "openssl", "python", "php"] as $k) { if (!isset($i[$k])) { echo "no $k\n"; exit(1); } }
  if (strpos($i["openssl"], "OpenSSL") !== 0 || strpos($i["python"], "Python 3") !== 0) { exit(1); }'
echo "configure helper: ok"
echo "crash helper: ok"
test "$(configctl ferrowall trust nosuchstep /nonexistent | head -1)" = "Execute error"
(cd /usr/local/etc/inc && php /tmp/ferrowall-trust-check.php)
# The backup helper: an unknown step refused; providers listed (JSON); the RRD data exported
# (rrd_import runs in a restore with RRD data, checked there).
test "$(configctl ferrowall backup nosuchstep /nonexistent | head -1)" = "Execute error"
echo '{}' > /tmp/ferrowall-backup-input.json
configctl ferrowall backup providers /tmp/ferrowall-backup-input.json | php -r 'if (!is_array(json_decode(stream_get_contents(STDIN), true))) { exit(1); }'
configctl ferrowall backup rrd_export /tmp/ferrowall-backup-input.json | php -r '$r = json_decode(stream_get_contents(STDIN), true);
  if (strpos($r["xml"] ?? "", "<rrddata>") === false) { echo "no rrddata\n"; exit(1); }'
configctl ferrowall backup mismatch /tmp/ferrowall-backup-input.json | php -r '$r = json_decode(stream_get_contents(STDIN), true);
  if (($r["mismatch"] ?? null) !== false) { echo "mismatch on the VM config\n"; exit(1); }'
rm -f /tmp/ferrowall-backup-input.json
echo "backup helper: ok"
# The interfaces helper: unknown steps and lists refused, LAN never destroyed.
test "$(configctl ferrowall interfaces nosuchstep | head -1)" = "Execute error"
test "$(configctl ferrowall interfaces list wtap0_wlan1 nosuchlist | head -1)" = "Execute error"
test "$(configctl ferrowall interfaces destroy vtnet0 | head -1)" = "Execute error"
# clone remakes a device in another mode by destroying it first: only a wireless clone of
# the named radio, never another device (a loopback made for the check, then removed).
ifconfig lo9 create
test "$(configctl ferrowall interfaces clone lo9 wtap0 adhoc | head -1)" = "Execute error"
ifconfig lo9 >/dev/null || { echo "lo9 destroyed"; exit 1; }
ifconfig lo9 destroy
ifconfig vtnet0 | head -1 | grep -q '<UP,' || { echo "vtnet0 is down"; exit 1; }
configctl ferrowall interfaces list wtap0_wlan1 caps | grep -q '^drivercaps=' || { echo "no caps"; exit 1; }
configctl ferrowall interfaces list wtap0_wlan1 chan | grep -q '^Channel' || { echo "no channels"; exit 1; }
# A clone wtap supports (ad-hoc) is made and named; one it doesn't (bss) answers nothing.
test "$(configctl ferrowall interfaces clone wtap0_wlan7 wtap0 adhoc)" = "wtap0_wlan7"
ifconfig wtap0_wlan7 destroy
# interfaces.php names the interface's own device as the parent ($wlcfg['if']), its radio
# the base of that, and its mode test's clone ends in "_".
test "$(configctl ferrowall interfaces clone wtap0_wlan1_ wtap0_wlan1 adhoc)" = "wtap0_wlan1_"
ifconfig wtap0_wlan1_ destroy
test -z "$(configctl ferrowall interfaces clone wtap0_wlan8 wtap0 bss)"
if ifconfig wtap0_wlan8 >/dev/null 2>&1; then echo "a bss clone was made"; exit 1; fi
echo "interfaces helper: ok"
# The firewall helper: an unknown step refused; Outbound NAT's automatic rules as JSON, the
# loopback's network and the default 127.0.0.0/8 among them.
test "$(configctl ferrowall firewall nosuchstep | head -1)" = "Execute error"
configctl ferrowall firewall outbound | php -r '$r = json_decode(stream_get_contents(STDIN), true);
  if (!in_array("127.0.0.0/8", $r["networks"] ?? []) || !is_array($r["uplinks"] ?? null)) { echo "no outbound\n"; exit(1); }'
# lookup: nothing for an unknown rid or none; the anti-lockout rule's page for its label.
test -z "$(configctl ferrowall firewall lookup nope)"
test -z "$(configctl ferrowall firewall lookup)"
label=$(configctl filter list non_mvc_rules | php -r 'foreach (json_decode(stream_get_contents(STDIN), true) as $r) {
  if (($r["ref"] ?? "") == "system_advanced_firewall.php#noantilockout") { echo $r["uuid"]; break; } }')
if [ -n "$label" ]; then
  test "$(configctl ferrowall firewall lookup "$label")" = "/system_advanced_firewall.php#search=$label"
fi
echo "firewall helper: ok"
# The OpenVPN helper: an unknown step and input that isn't JSON refused; the rest with the lab.
test "$(configctl ferrowall openvpn nosuchstep /nonexistent | head -1)" = "Execute error"
echo 'not json' > /tmp/ferrowall-openvpn-bad.json
test "$(configctl ferrowall openvpn export /tmp/ferrowall-openvpn-bad.json | head -1)" = "Execute error"
rm -f /tmp/ferrowall-openvpn-bad.json
# Only wheel may run it: `certificates` answers stored private keys. A user outside wheel
# (nobody) gets no answer, whatever the input.
printf '{"server":"","client":"nope"}' > /tmp/ferrowall-openvpn-nobody.json
chmod 644 /tmp/ferrowall-openvpn-nobody.json
if su -m nobody -c "configctl ferrowall openvpn certificates /tmp/ferrowall-openvpn-nobody.json" | grep -q '"client"'; then
  echo "openvpn helper: answered nobody"; exit 1
fi
rm -f /tmp/ferrowall-openvpn-nobody.json
if grep -q '<refid>6b10000000e01</refid>' /conf/config.xml; then
  (cd /usr/local/etc/inc && php /tmp/ferrowall-openvpn-check.php)
else
  echo "openvpn helper: lab steps skipped (no OpenVPN lab)"
fi
# The IPsec helper: an unknown step, input that isn't JSON and an unknown key type refused;
# a generated RSA and EC pair parse back with their sizes and one fingerprint per pair; a
# broken key answers PHP's message. Only wheel may run it (its input holds private keys).
test "$(configctl ferrowall ipsec nosuchstep /nonexistent | head -1)" = "Execute error"
echo 'not json' > /tmp/ferrowall-ipsec-bad.json
test "$(configctl ferrowall ipsec key /tmp/ferrowall-ipsec-bad.json | head -1)" = "Execute error"
printf '{"type":"dsa","size":null}' > /tmp/ferrowall-ipsec-bad.json
test "$(configctl ferrowall ipsec generate /tmp/ferrowall-ipsec-bad.json | head -1)" = "Execute error"
rm -f /tmp/ferrowall-ipsec-bad.json
umask 077
for pair in rsa:2048 ecdsa:256 ecdsa:521; do
  type=${pair%:*}; size=${pair#*:}
  printf '{"type":"%s","size":"%s"}' "$type" "$size" > /tmp/ferrowall-ipsec-gen.json
  configctl ferrowall ipsec generate /tmp/ferrowall-ipsec-gen.json > /tmp/ferrowall-ipsec-pair.json
  php -r '$p = json_decode(file_get_contents("/tmp/ferrowall-ipsec-pair.json"), true);
    echo json_encode(["keys" => [["type" => "public", "key" => $p["pubkey"]], ["type" => "private", "key" => $p["privkey"]]]]);' > /tmp/ferrowall-ipsec-keys.json
  configctl ferrowall ipsec key /tmp/ferrowall-ipsec-keys.json > /tmp/ferrowall-ipsec-parsed.json
  php -r '[$a, $b] = json_decode(file_get_contents("/tmp/ferrowall-ipsec-parsed.json"), true)["keys"];
    if ($a["size"] != $argv[1] || $a != $b || strlen($a["fingerprint"]) != 59) { echo "ipsec helper: $argv[1] parsed as ", json_encode([$a, $b]), "\n"; exit(1); }' "$size"
done
printf '{"keys":[{"type":"public","key":"not a key"}]}' > /tmp/ferrowall-ipsec-keys.json
configctl ferrowall ipsec key /tmp/ferrowall-ipsec-keys.json | grep -q '"message":"Could not load potentially invalid public key: error:1E08010C:DECODER routines::unsupported"'
chmod 644 /tmp/ferrowall-ipsec-gen.json
if su -m nobody -c "configctl ferrowall ipsec generate /tmp/ferrowall-ipsec-gen.json" | grep -q 'privkey'; then
  echo "ipsec helper: answered nobody"; exit 1
fi
rm -f /tmp/ferrowall-ipsec-*.json
echo "ipsec helper: ok"
GUEST

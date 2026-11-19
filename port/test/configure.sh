#!/bin/sh
# On the throwaway VM: the helper is valid PHP, refuses an unknown step, and configd runs it.
#   sh port/test/configure.sh      (from the repository root, with the VM running)
set -eu
O="-o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR"
export SSHPASS="${PARITY_PASS:-opnsense}"
cd "$(dirname "$0")/.."
sshpass -e scp $O -P 10122 files/ferrowall-configure.php root@127.0.0.1:/tmp/ferrowall-configure.php >/dev/null
sshpass -e scp $O -P 10122 files/actions_ferrowall.conf root@127.0.0.1:/tmp/actions_ferrowall.conf >/dev/null
sshpass -e ssh $O -p 10122 root@127.0.0.1 sh <<'GUEST'
set -eu
mkdir -p /usr/local/ferrowall/libexec
install -m 0755 /tmp/ferrowall-configure.php /usr/local/ferrowall/libexec/ferrowall-configure.php
install -m 0644 /tmp/actions_ferrowall.conf /usr/local/opnsense/service/conf/actions.d/actions_ferrowall.conf
service configd restart >/dev/null
php -l /usr/local/ferrowall/libexec/ferrowall-configure.php
# configd answers a failed script with its own "Execute error" (the reason goes to its log).
test "$(configctl ferrowall configure nosuchstep | head -1)" = "Execute error"
# Every step the helper offers runs through configd.
for step in timezone hostname login kernel powerd; do
  test "$(configctl ferrowall configure $step)" = "OK" || { echo "step $step failed"; exit 1; }
done
echo "configure helper: ok"
GUEST

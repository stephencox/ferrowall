#!/bin/sh
# On the throwaway VM only (~/vm/opn-26.7/scratch.sh, SSH on 10122): makes the Monit lab the
# Services part-3 recordings start from, through the stock GUI's own API with root's API key
# from http_setup.php, over the defaults the install migrated (kept, uuids and all):
#   - Monit on (no start delay, so its httpd answers at once), mail to 192.0.2.25, the httpd on with user `lab` and the lab password, M/Monit
#     at https://192.0.2.50:8443/collector;
#   - two alerts to @example.invalid: one for every event, one inverted (`noton`) on two;
#   - tests: a link up and a link down test, a ping test, a system memory test (percent), a
#     process memory test and a custom one;
#   - services: a network service on lan with the link up test, a remote host 198.51.100.1
#     with the ping test, a process service by match, and a disabled file service.
# Nothing it checks answers: the addresses are TEST-NET, and the httpd listens on localhost.
# The password is random, made once, kept in ~/vm/opn-26.7/services3_lab.secrets (0600), sent
# to the guest in a 0600 file (never an argument), and recorded as masked-password.
#   sh tools/goldens/monit_seed.sh          # seed, as the lab was made
#   sh tools/goldens/monit_seed.sh record   # the guest's <monit> into monit_lab.xml
#   sh tools/goldens/monit_seed.sh lab      # the recorded section back into the guest
#   sh tools/goldens/monit_seed.sh start    # Monit's template applied and Monit (re)started
# `record` writes crates/ferrowall-model/testdata/xml/monit_lab.xml (masked) and
# ~/vm/opn-26.7/monit_lab.private.xml (0600, unmasked), which `lab` puts back.
# `scratch.sh reset` undoes all of it.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
MONIT_LAB=$ROOT/crates/ferrowall-model/testdata/xml/monit_lab.xml
PRIVATE=$HOME/vm/opn-26.7/monit_lab.private.xml
SECRETS=$HOME/vm/opn-26.7/services3_lab.secrets
PORT=10122
ssh_box() { sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
scp_box() { sshpass -e scp -q -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
fetch() { scp_box -P $PORT root@127.0.0.1:/conf/config.xml "$WORK/config.xml"; }
store() { scp_box -P $PORT "$WORK/config.xml" root@127.0.0.1:/conf/config.xml; }
guest() { ssh_box -p $PORT root@127.0.0.1 sh; }

# The lab password: the first line of the secrets file, made once.
secret() {
  umask 077
  [ -s "$SECRETS" ] || openssl rand -hex 12 >"$SECRETS"
  chmod 600 "$SECRETS"
  head -n 1 "$SECRETS"
}

seed() {
  umask 077
  printf '{"monit":{"general":{"enabled":"1","startdelay":"0","mailserver":"192.0.2.25","httpdEnabled":"1","httpdUsername":"lab","httpdPassword":"%s","mmonitUrl":"https://192.0.2.50:8443/collector"}}}' \
    "$(secret)" >"$WORK/general.json"
  scp_box -P $PORT "$WORK/general.json" root@127.0.0.1:/tmp/monit-general.json
  scp_box -P $PORT "$ROOT/tools/goldens/http_setup.php" root@127.0.0.1:/tmp/http-setup.php
  guest <<'GUEST'
set -eu
chmod 600 /tmp/monit-general.json
keys=$(php /tmp/http-setup.php limited-pw-1 page-diagnostics-backup-restore)
auth=$(echo "$keys" | php -r '$k = json_decode(stream_get_contents(STDIN), true)["root"]; echo "{$k["key"]}:{$k["secret"]}";')
post() {
  answer=$(curl -s -u "$auth" -H 'Content-Type: application/json' -d "$2" "http://127.0.0.1:8441/api/$1")
  case "$answer" in *'"result":"saved"'*) ;; *) echo "$1: $answer" >&2; exit 1 ;; esac
  echo "$1: saved" >&2
  echo "$answer" | php -r 'echo json_decode(stream_get_contents(STDIN), true)["uuid"] ?? "";'
}
post monit/settings/set @/tmp/monit-general.json >/dev/null
rm -f /tmp/monit-general.json
post monit/settings/add_alert '{"alert":{"enabled":"1","recipient":"lab@example.invalid","description":"lab every event"}}' >/dev/null
post monit/settings/add_alert '{"alert":{"enabled":"1","recipient":"ops@example.invalid","noton":"1","events":"instance,pid","reminder":"10","description":"lab inverted"}}' >/dev/null
up=$(post monit/settings/add_test '{"test":{"name":"LabLinkUp","condition":"link up","action":"alert"}}')
post monit/settings/add_test '{"test":{"name":"LabLinkDown","condition":"link down","action":"alert"}}' >/dev/null
ping=$(post monit/settings/add_test '{"test":{"name":"LabPing","condition":"failed ping","action":"alert"}}')
post monit/settings/add_test '{"test":{"name":"LabMemory","condition":"memory usage is greater than 75 percent","action":"alert"}}' >/dev/null
process=$(post monit/settings/add_test '{"test":{"name":"LabProcessMemory","condition":"memory usage is greater than 200 MB","action":"alert"}}')
post monit/settings/add_test '{"test":{"name":"LabCustom","condition":"lab custom condition","action":"alert"}}' >/dev/null
post monit/settings/add_service "{\"service\":{\"enabled\":\"1\",\"name\":\"LabNet\",\"type\":\"network\",\"interface\":\"lan\",\"tests\":\"$up\",\"description\":\"lab network\"}}" >/dev/null
post monit/settings/add_service "{\"service\":{\"enabled\":\"1\",\"name\":\"LabHost\",\"type\":\"host\",\"address\":\"198.51.100.1\",\"tests\":\"$ping\",\"description\":\"lab host\"}}" >/dev/null
post monit/settings/add_service "{\"service\":{\"enabled\":\"1\",\"name\":\"LabProcess\",\"type\":\"process\",\"match\":\"syslog-ng\",\"tests\":\"$process\",\"description\":\"lab process\"}}" >/dev/null
post monit/settings/add_service '{"service":{"enabled":"0","name":"LabFile","type":"file","path":"/var/log/lab.log","description":"lab file"}}' >/dev/null
echo seeded
GUEST
}

case "${1:-seed}" in
  seed) seed ;;
  record)
    fetch
    umask 077
    python3 -I "$ROOT/tools/goldens/monit_lab.py" record "$WORK/config.xml" "$MONIT_LAB" "$PRIVATE" "$(secret)"
    chmod 600 "$PRIVATE"
    chmod 644 "$MONIT_LAB"
    ;;
  lab)
    fetch
    python3 -I "$ROOT/tools/goldens/monit_lab.py" into "$WORK/config.xml" "$PRIVATE"
    store
    ;;
  start)
    guest <<'GUEST'
set -eu
configctl template reload OPNsense/Monit >/dev/null
configctl monit restart >/dev/null
n=0
until [ -S /var/run/monit.sock ] || [ $n -ge 60 ]; do sleep 1; n=$((n + 1)); done
[ -S /var/run/monit.sock ] || { echo 'monit httpd is not up' >&2; exit 1; }
GUEST
    ;;
  *)
    echo "usage: $0 [seed|record|lab|start]" >&2
    exit 2
    ;;
esac

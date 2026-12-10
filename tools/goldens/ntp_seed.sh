#!/bin/sh
# On the throwaway VM only (~/vm/opn-26.7/scratch.sh, SSH on 10122): makes the Network Time
# lab the Services part-3 recordings start from, through the stock pages themselves
# (ntp_seed.cases.json, posted by legacy.sh): the General page's servers 192.0.2.123
# (prefer, iburst), 198.51.100.123 (iburst, do not use) and the pool 0.lab.pool.ntp.org, on
# lan, orphan 12, maxclock 10, the graphs, syslog and statistics switches, rate limiting and
# state modifications unticked (stored inverted), queries off, a leap-second table and an
# advanced option; GPS as U-Blox (RMC and GLL, an init command, no port: the guest's only
# serial port, cuau0, is its console); PPS with a fudge, stratum and refid, no port.
# Nothing here reaches out: the servers are TEST-NET, and `start` makes the pool name resolve
# from /etc/hosts to 192.0.2.124 before ntpd starts.
#   sh tools/goldens/ntp_seed.sh          # seed through the stock pages, as the lab was made
#   sh tools/goldens/ntp_seed.sh record   # the guest's sections into ntp_lab.xml
#   sh tools/goldens/ntp_seed.sh lab      # the recorded sections back into the guest
#   sh tools/goldens/ntp_seed.sh start    # ntpd restarted on them
# The sections are <system><timeservers> and the root <ntpd>, in
# crates/ferrowall-model/testdata/xml/ntp_lab.xml (no secrets). `scratch.sh reset` undoes it.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
NTP_LAB=$ROOT/crates/ferrowall-model/testdata/xml/ntp_lab.xml
PORT=10122
ssh_box() { sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
scp_box() { sshpass -e scp -q -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
fetch() { scp_box -P $PORT root@127.0.0.1:/conf/config.xml "$WORK/config.xml"; }
store() { scp_box -P $PORT "$WORK/config.xml" root@127.0.0.1:/conf/config.xml; }

case "${1:-seed}" in
  seed)
    LEGACY_CASES="$ROOT/tools/goldens/ntp_seed.cases.json" LEGACY_OUT="$WORK" LEGACY_KEEP=1 \
      sh "$ROOT/tools/goldens/legacy.sh"
    ;;
  record)
    fetch
    python3 -I "$ROOT/tools/goldens/ntp_lab.py" record "$WORK/config.xml" "$NTP_LAB"
    ;;
  lab)
    fetch
    python3 -I "$ROOT/tools/goldens/ntp_lab.py" into "$WORK/config.xml" "$NTP_LAB"
    store
    ;;
  start)
    ssh_box -p $PORT root@127.0.0.1 sh <<'GUEST'
set -eu
grep -q ' 0.lab.pool.ntp.org$' /etc/hosts || echo '192.0.2.124 0.lab.pool.ntp.org' >> /etc/hosts
configctl service restart ntpd >/dev/null
GUEST
    ;;
  *)
    echo "usage: $0 [seed|record|lab|start]" >&2
    exit 2
    ;;
esac

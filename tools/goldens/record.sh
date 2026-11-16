#!/bin/sh
# Records golden files for crates/ferrowall-model/testdata from OPNsense's own PHP classes,
# on the throwaway VM only (~/vm/opn-26.7/scratch.sh, SSH on 10122). It overwrites that
# VM's /conf/config.xml; `scratch.sh reset` puts it back.
#   sh tools/goldens/record.sh xml
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
TESTDATA=$ROOT/crates/ferrowall-model/testdata
PORT=10122
SSH_OPTS="-o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR"
export SSHPASS="${PARITY_PASS:-opnsense}"

guest() {
  sshpass -e ssh $SSH_OPTS -p $PORT root@127.0.0.1 sh
}

to_guest() {
  sshpass -e scp $SSH_OPTS -P $PORT "$1" "root@127.0.0.1:$2" >/dev/null
}

from_guest() {
  sshpass -e scp $SSH_OPTS -P $PORT "root@127.0.0.1:$1" "$2" >/dev/null
}

# Each input becomes /conf/config.xml and is printed back by Config::__toString(), the way
# every save writes the file. The VM's own config is put back in the same session: sshd
# authenticates root against config.xml, so an input without that user would lock us out.
record_xml() {
  for input in "$TESTDATA"/xml/*.in.xml; do
    name=$(basename "$input" .in.xml)
    to_guest "$input" /tmp/golden-in.xml
    guest <<'EOF'
cp /conf/config.xml /tmp/golden-saved.xml
trap 'cp /tmp/golden-saved.xml /conf/config.xml' EXIT
cp /tmp/golden-in.xml /conf/config.xml
php -r 'require_once "/usr/local/opnsense/mvc/script/load_phalcon.php";
  echo (string)OPNsense\Core\Config::getInstance();' > /tmp/golden-out.xml
EOF
    from_guest /tmp/golden-out.xml "$TESTDATA/xml/$name.php.xml"
    echo "xml/$name.php.xml"
  done
}

case "${1:-}" in
  xml) record_xml ;;
  *) echo "usage: $0 xml" >&2; exit 2 ;;
esac

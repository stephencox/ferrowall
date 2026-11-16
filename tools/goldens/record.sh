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

# Each case builds a one-off model from OPNsense's own BaseModel; see fields.php.
record_fields() {
  to_guest "$ROOT/tools/goldens/fields.php" /tmp/golden-fields.php
  to_guest "$TESTDATA/goldens/fields.cases.json" /tmp/golden-cases.json
  count=$(python3 -c "import json, sys; print(len(json.load(open(sys.argv[1]))))" "$TESTDATA/goldens/fields.cases.json")
  guest <<EOF
cd /tmp && rm -f golden-out.json
n=0
while [ \$n -lt $count ]; do php golden-fields.php golden-cases.json \$n >> golden-lines.json; n=\$((n + 1)); done
{ echo '['; sed '\$!s/\$/,/' golden-lines.json; echo ']'; } > golden-out.json
rm golden-lines.json
EOF
  from_guest /tmp/golden-out.json "$TESTDATA/goldens/fields.php.json"
  echo "goldens/fields.php.json"
}

# What configd answers for each action the field cases use, for the tests' Backend.
record_configd() {
  for action in "configd actions json" "system list shells"; do
    file=$(echo "$action" | tr ' ' '_').json
    echo "configctl $action" | guest > "$TESTDATA/configd/$file"
    echo "configd/$file"
  done
}

# strnatcasecmp() of each pair, as -1, 0 or 1.
record_php() {
  to_guest "$TESTDATA/goldens/strnatcasecmp.cases.json" /tmp/golden-pairs.json
  guest <<'EOF'
php -r '$pairs = json_decode(file_get_contents("/tmp/golden-pairs.json"));
  echo json_encode(array_map(fn($p) => strnatcasecmp($p[0], $p[1]) <=> 0, $pairs)), "\n";' > /tmp/golden-out.json
EOF
  from_guest /tmp/golden-out.json "$TESTDATA/goldens/strnatcasecmp.php.json"
  echo "goldens/strnatcasecmp.php.json"
}

case "${1:-}" in
  xml) record_xml ;;
  fields) record_fields ;;
  php) record_php ;;
  configd) record_configd ;;
  *) echo "usage: $0 xml|fields|php|configd" >&2; exit 2 ;;
esac

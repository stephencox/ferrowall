#!/bin/sh
# On the throwaway VM only, after `interfaces_seed.sh wireless`: records interfaces_inc.php
# over lab.in.xml with interfaces_lab.xml's sections in place (as the model tests put them
# together), into crates/ferrowall-model/testdata/goldens/interfaces_inc.json.
#   sh tools/goldens/interfaces_inc.sh
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
PORT=10122
ssh_box() { sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
scp_box() { sshpass -e scp -q -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
python3 -I - "$ROOT/crates/ferrowall-model/testdata/xml/lab.in.xml" \
  "$ROOT/crates/ferrowall-api/testdata/legacy/interfaces_lab.xml" "$WORK/config.xml" <<'PY'
import re, sys
config, lab = open(sys.argv[1]).read(), open(sys.argv[2]).read()
for tag in ("interfaces", "ppps", "wireless"):
    pattern = re.compile(rf"\n  <{tag}\b[^>]*?(?:/>|>.*?\n  </{tag}>)", re.S)
    section = pattern.search(lab).group(0)
    if pattern.search(config):
        config = pattern.sub(lambda _: section, config, count=1)
    else:
        config = config.replace("\n</opnsense>", f"{section}\n</opnsense>", 1)
open(sys.argv[3], "w").write(config)
PY
scp_box -P $PORT "$ROOT/tools/goldens/interfaces_inc.php" "$WORK/config.xml" root@127.0.0.1:/tmp/
ssh_box -p $PORT root@127.0.0.1 \
  "sh -c 'cd /tmp && php interfaces_inc.php config.xml; rm -f interfaces_inc.php config.xml'" \
  > "$ROOT/crates/ferrowall-model/testdata/goldens/interfaces_inc.json"
echo "goldens/interfaces_inc.json"

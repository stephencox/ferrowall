#!/bin/sh
# On the throwaway VM only (~/vm/opn-26.7/scratch.sh, SSH on 10122): the NetFlow lab.
#   - lab: crates/ferrowall-model/testdata/xml/netflow_lab.xml's sections put into the box's
#     config.xml in their places (vtnet2, a spare NIC that can't reach out, assigned as opt2;
#     <Netflow> capturing on it with local collection, the local collector its only target).
#     Nothing is started: `netflow status` answers inactive until a reconfigure.
#   - data: tools/goldens/netflow_lab.py run on the box, the lab's four flows fed to stock's
#     own aggregators at fixed times (2026-01-01 00:00 UTC) and in the last two hours.
# Every address is TEST-NET or 10.0.3.0/24, and vtnet0 is never a capture interface.
# `scratch.sh reset` undoes it all.
#   sh tools/goldens/netflow_seed.sh lab
#   sh tools/goldens/netflow_seed.sh data
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
PORT=10122
ssh_box() { sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
scp_box() { sshpass -e scp -q -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"
copy() {
  scp_box -P $PORT "$1" "root@127.0.0.1:$2"
}
guest() {
  ssh_box -p $PORT root@127.0.0.1 sh
}

case "${1:-lab}" in
  lab)
    copy "$ROOT/crates/ferrowall-model/testdata/xml/netflow_lab.xml" /tmp/netflow_lab.xml
    guest <<'GUEST'
set -eu
php -r '
require_once "/usr/local/opnsense/mvc/script/load_phalcon.php";
$config = OPNsense\Core\Config::getInstance();
$root = dom_import_simplexml($config->object());
$lab = new DOMDocument();
$lab->load("/tmp/netflow_lab.xml");
// Each section of the lab replaces its namesake under the same parent, or is added there.
foreach (["interfaces" => "opt2", "OPNsense" => "Netflow"] as $parent => $name) {
    $section = $root->ownerDocument->importNode(
        $lab->getElementsByTagName($parent)->item(0)->getElementsByTagName($name)->item(0),
        true
    );
    $home = $root->getElementsByTagName($parent)->item(0);
    $old = null;
    foreach ($home->childNodes as $child) {
        if ($child->nodeName === $name) {
            $old = $child;
        }
    }
    $old ? $home->replaceChild($section, $old) : $home->appendChild($section);
}
$config->save();
'
GUEST
    ;;
  data)
    copy "$ROOT/tools/goldens/netflow_lab.py" /tmp/netflow_lab.py
    echo 'python3 /tmp/netflow_lab.py' | guest
    ;;
  *) echo "usage: netflow_seed.sh lab|data" >&2; exit 2 ;;
esac

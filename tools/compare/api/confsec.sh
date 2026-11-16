#!/bin/sh
# print the named top-level sections of the guest's /conf/config.xml
mkdir -p ${WORK:-/tmp/opn-compare}
CM="-o ControlMaster=auto -o ControlPath=/tmp/opn-ssh-%C -o ControlPersist=30m -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR"
sshpass -p opnsense scp $CM -P 10022 root@127.0.0.1:/conf/config.xml ${WORK:-/tmp/opn-compare}/config.xml
CONFIG=${WORK:-/tmp/opn-compare}/config.xml python3 - "$@" <<'PY'
import os, sys, xml.etree.ElementTree as ET
root = ET.parse(os.environ['CONFIG']).getroot()
for path in sys.argv[1:]:
    for node in root.findall(path):
        print(ET.tostring(node, encoding='unicode').strip())
PY

#!/usr/local/bin/python3
"""
On the throwaway VM (dhcp_seed.sh leases): the DHCP lab's leases, added to the running Kea
through its own control sockets (lease4-add, lease6-add), as get_kea_leases.py reads them back
(lease4-get-all). Each is for a TEST-NET client on opt1's isolated network.
"""
import sys
import time

sys.path.insert(0, "/usr/local/opnsense/scripts/kea")
from lib.kea_ctrl import KeaCtrl

LEASES = [
    ("lease4-add", "dhcp4", {"ip-address": "192.0.2.100", "hw-address": "02:00:00:00:01:00",
                             "hostname": "lab-client-a", "valid-lft": 86400, "subnet-id": 1}),
    ("lease4-add", "dhcp4", {"ip-address": "192.0.2.10", "hw-address": "02:00:00:00:00:10",
                             "hostname": "lab-res", "valid-lft": 86400, "subnet-id": 1}),
    ("lease6-add", "dhcp6", {"ip-address": "2001:db8:1::150",
                             "duid": "00:01:00:01:aa:bb:cc:dd:02:00:00:00:01:50",
                             "iaid": 1, "hostname": "lab-client-6", "valid-lft": 86400,
                             "subnet-id": 1}),
]

for _ in range(30):
    if all(KeaCtrl.send_command("list-commands", None, service).get("result") == 0
           for service in ("dhcp4", "dhcp6")):
        break
    time.sleep(1)

for command, service, args in LEASES:
    answer = KeaCtrl.send_command(command, args, service)
    print(command, args["ip-address"], answer.get("result"), answer.get("text", ""))
    if answer.get("result") != 0:
        sys.exit(1)

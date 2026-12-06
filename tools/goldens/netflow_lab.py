#!/usr/local/bin/python3
"""
On the throwaway VM only, run by netflow_seed.sh data: the NetFlow lab's flows fed to every
aggregator of OPNsense's own scripts/netflow/lib.aggregates at every resolution, committed,
and the sync time set, as flowd_aggregate.py's aggregate_flowd() does with flowd's log. No
daemon runs, so nothing expires them. Each flow runs 10 minutes, once from 1767225600
(2026-01-01 00:00 UTC, the block the recordings ask by fixed times) and once from the start
of the hour two hours before now (the block the pages show under "Last 2 hours").
"""
import copy
import importlib
import os
import sys
import time

NETFLOW_SCRIPTS = '/usr/local/opnsense/scripts/netflow'
DATABASE_DIR = '/var/netflow'
FIXED = 1767225600
DURATION = 600

# (source, source port, destination, destination port, protocol, octets, packets, in, out)
FLOWS = [
    ('10.0.3.10', 50000, '192.0.2.80', 443, 6, 600000, 400, 'vtnet2', 'vtnet0'),
    ('192.0.2.80', 443, '10.0.3.10', 50000, 6, 1200000, 800, 'vtnet0', 'vtnet2'),
    ('10.0.3.11', 50001, '198.51.100.53', 53, 17, 30000, 200, 'vtnet2', 'vtnet0'),
    ('10.0.3.10', 50002, '203.0.113.25', 25, 6, 90000, 60, 'vtnet2', 'vtnet0'),
]


def records(start):
    for src, sport, dst, dport, proto, octets, packets, if_in, if_out in FLOWS:
        yield {
            'flow_start': start, 'flow_end': start + DURATION, 'duration_ms': DURATION * 1000,
            'recv': start + DURATION, 'src_addr': src, 'src_port': sport, 'dst_addr': dst,
            'dst_port': dport, 'protocol': proto, 'octets': octets, 'packets': packets,
            'if_in': if_in, 'if_out': if_out,
        }


def main():
    # OPNsense's netflow library, as its own scripts find it (their directory on the path).
    sys.path.insert(0, NETFLOW_SCRIPTS)
    aggregates = importlib.import_module('lib.aggregates')
    metadata = importlib.import_module('lib.aggregate').AggMetadata
    os.makedirs(DATABASE_DIR, exist_ok=True)
    recent = (int(time.time()) // 3600) * 3600 - 7200
    aggregators = [
        agg_class(resolution, DATABASE_DIR)
        for agg_class in aggregates.get_aggregators()
        for resolution in agg_class.resolutions()
    ]
    for start in (FIXED, recent):
        for flow in records(start):
            for aggregator in aggregators:
                aggregator.add(copy.copy(flow))
    for aggregator in aggregators:
        aggregator.commit()
    metadata(DATABASE_DIR).update_sync_time(recent + DURATION)


main()

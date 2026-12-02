<?php

/*
 * Records what OPNsense's `Util::cidrRangeIterator()` yields (the peer generator's next free
 * address walks it), for crates/ferrowall-api's `cidr_range` test:
 *
 *     php cidr_range.php > out.json
 *         by CIDR, the first eight addresses it yields, or the error it throws, and how many
 *         it yields in all when that is small. For a large IPv6 range, entries 65534 to
 *         65537 (where `dechex($i)` grows a fifth digit).
 */

require_once 'config.inc';
require_once '/usr/local/opnsense/mvc/script/load_phalcon.php';

use OPNsense\Firewall\Util;

function walk($cidr, $from, $count)
{
    $found = [];
    $index = 0;
    try {
        foreach (Util::cidrRangeIterator($cidr) as $address) {
            if ($index >= $from && $index < $from + $count) {
                $found[] = $address;
            }
            if (++$index >= $from + $count) {
                break;
            }
        }
    } catch (\Throwable $e) {
        $found[] = ['error' => get_class($e), 'at' => $index];
    }
    return $found;
}

$result = [];
foreach (['203.0.113.0/24', '203.0.113.1/25', '198.18.11.0/31', '198.18.10.1/32',
          '203.0.113.253/30', '2001:db8:c::1/126', '2001:db8:a::1/64', '2001:db8::1/128',
          '2001:db8::1/127', 'not-a-cidr', '10.0.0.0/33', '2001:DB8:A::1/120'] as $cidr) {
    $all = walk($cidr, 0, 300);
    $result[$cidr] = ['first' => array_slice($all, 0, 8), 'count' => count($all)];
}
$result['2001:db8:a::1/64']['at_65534'] = walk('2001:db8:a::1/64', 65534, 4);
echo json_encode($result, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES) . "\n";

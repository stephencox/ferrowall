<?php

/*
 * On the throwaway VM: the interfaces.inc, util.inc and config.inc functions ferrowall
 * ports (crates/ferrowall-model/src/interfaces_inc.rs, legacy_config.rs and php.rs's
 * serialize()), over the config file given (lab.in.xml with interfaces_lab.xml's sections,
 * which interfaces_inc.sh puts together), recorded in
 * crates/ferrowall-model/testdata/goldens/interfaces_inc.json. `$config` is replaced in
 * memory only; nothing is saved. The addresses come from the guest's own interfaces, so
 * the answer of legacy_interfaces_details() is recorded with them.
 *   php interfaces_inc.php config.xml > interfaces_inc.json
 */

require_once 'config.inc';
require_once 'util.inc';
require_once 'interfaces.inc';

use OPNsense\Core\Config;

$config = Config::getInstance()->toArrayFromFile($argv[1], listtags());
$calls = [];

function record($fn, $args)
{
    global $calls;
    $calls[] = ['fn' => $fn, 'args' => $args, 'result' => call_user_func_array($fn, $args)];
}

$keys = array_merge(array_keys($config['interfaces']), ['nope']);
foreach ($keys as $if) {
    foreach (['all', 'inet6', 'both'] as $family) {
        record('get_real_interface', [$if, $family]);
    }
    record('interface_ppps_capable', [$config['interfaces'][$if] ?? null, $config['ppps']['ppp'] ?? null]);
    record('interface_dhcpv6_id', [$if]);
    record('link_interface_to_track6', [$if]);
    record('convert_friendly_interface_to_friendly_descr', [$if]);
}
foreach (['wtap0_wlan1', 'wtap0', 'ath0_wlan12', 'vtnet1_wlan'] as $device) {
    record('interface_get_wireless_base', [$device]);
}
record('legacy_config_get_interfaces', [[]]);
record('legacy_config_get_interfaces', [['virtual' => false]]);
record('get_configured_interface_with_descr', []);
foreach (['vlan01', 'vlan02', 'qinq01', 'bridge0', 'lagg0', 'vtnet1', 'vlan99'] as $device) {
    record('interface_parent_devices', [$device]);
}
foreach (['pppoe', 'l2tp', 'pptp', 'enc0', 'IPsec', 'openvpn', 'LABWIFI', 'lan_vip1', 'nope'] as $name) {
    record('convert_friendly_interface_to_friendly_descr', [$name]);
}
$ifconfig = legacy_interfaces_details();
$wlan = legacy_interface_listget('wlan');
record('get_interface_list', []);
foreach (get_configured_ip_addresses() as $address => $device) {
    foreach (['', 'lan', 'opt1'] as $ignore) {
        record('is_ipaddr_configured', [$address, $ignore]);
    }
}
record('is_ipaddr_configured', ['192.0.2.99', '']);

/* the same calls over interfaces the lab lacks: an empty one, a 6rd and a 6to4 one */
$base = $config;
$variant = $config['interfaces'];
$variant['opt5'] = '';
$variant['opt6'] = ['if' => 'vtnet2', 'enable' => '1', 'ipaddr' => 'dhcp', 'ipaddrv6' => '6rd', 'descr' => 'six'];
$variant['opt7'] = ['if' => 'vtnet1', 'ipaddrv6' => '6to4', 'descr' => '0'];
/* lower case sorts after upper case in strnatcmp(), before it in strnatcasecmp() */
$variant['opt8'] = ['if' => 'vtnet2', 'enable' => '1', 'descr' => 'alpha'];
$config['interfaces'] = $variant;
$plain = $calls;
$calls = [];
foreach (['opt5', 'opt6', 'opt7'] as $if) {
    foreach (['all', 'inet6', 'both'] as $family) {
        record('get_real_interface', [$if, $family]);
    }
    record('interface_dhcpv6_id', [$if]);
    record('convert_friendly_interface_to_friendly_descr', [$if]);
}
record('legacy_config_get_interfaces', [[]]);
record('legacy_config_get_interfaces', [['virtual' => false]]);
$variants = [['interfaces' => $variant, 'calls' => $calls]];
$calls = $plain;
$config = $base;

/* interface_sync_wireless_clones(): each case's arrays in, what the call made of them out */
$sync = [];
$base = $config;
$cases = [
    'read from the clone' => [$config['interfaces']['opt3'], false, []],
    'read the shared settings' => [$config['interfaces']['opt3'], false, [
        'wireless' => ['interfaces' => ['wtap0' => ['channel' => '1', 'regdomain' => 'ETSI']]],
    ]],
    'read a sibling clone' => [$config['interfaces']['opt3'], false, [
        'opt9' => ['if' => 'wtap0_wlan2', 'wireless' => ['standard' => '11b', 'channel' => '3', 'mode' => 'adhoc']],
    ]],
    'write past a sibling without a standard' => [
        array_merge($config['interfaces']['opt3'], ['wireless' => ['mode' => 'adhoc', 'channel' => '11']]),
        true,
        ['opt9' => ['if' => 'wtap0_wlan2', 'wireless' => ['channel' => '3']]],
    ],
    'write to the clone and siblings' => [
        array_merge($config['interfaces']['opt3'], ['wireless' => ['mode' => 'hostap', 'channel' => '6', 'standard' => '11g']]),
        true,
        [
            'opt9' => ['if' => 'wtap0_wlan2', 'wireless' => ['standard' => '11b', 'txpower' => '5']],
            'wireless' => ['interfaces' => ['wtap0' => ['channel' => '1']]],
        ],
    ],
];
foreach ($cases as $name => [$ifcfg, $sync_changes, $extra]) {
    $config = $base;
    if (isset($extra['opt9'])) {
        $config['interfaces']['opt9'] = $extra['opt9'];
    }
    if (isset($extra['wireless'])) {
        $config['wireless'] = array_merge($config['wireless'], $extra['wireless']);
    }
    $before = ['interfaces' => $config['interfaces'], 'wireless' => $config['wireless'], 'ifcfg' => $ifcfg];
    interface_sync_wireless_clones($ifcfg, $sync_changes);
    $sync[] = [
        'name' => $name,
        'sync_changes' => $sync_changes,
        'before' => $before,
        'after' => ['interfaces' => $config['interfaces'], 'wireless' => $config['wireless'], 'ifcfg' => $ifcfg],
    ];
}
$config = $base;

/* serialize(): what interfaces.php stores in /tmp/.interfaces.apply, and the odd cases */
$serialize = [];
foreach ([
    $config['interfaces'],
    $config['ppps'],
    $config['wireless'],
    ['opt2' => [
        'ifcfg' => array_merge($config['interfaces']['opt2'], ['devices' => get_real_interface('opt2', 'both')]),
        'ppps' => $config['ppps']['ppp'],
    ]],
    ['wireless' => ['wep' => ['key' => [['value' => 'k', 'txkey' => true]]], 'mode' => ''],
        7 => 'int key', '07' => 'string key', 'off' => false, 'none' => null, 'half' => 1.5, 'fé' => 'é'],
] as $value) {
    $serialize[] = ['value' => $value, 'serialized' => serialize($value)];
}

echo json_encode([
    'arrays' => [
        'interfaces' => $config['interfaces'],
        'ppps' => $config['ppps'],
        'wireless' => $config['wireless'],
        'vlans' => $config['vlans'] ?? null,
        'bridges' => $config['bridges'] ?? null,
        'laggs' => $config['laggs'] ?? null,
    ],
    'ifconfig' => $ifconfig,
    'wlan' => $wlan,
    'calls' => $calls,
    'variants' => $variants,
    'sync' => $sync,
    'serialize' => $serialize,
], JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE) . "\n";

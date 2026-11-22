<?php

/*
 * On the throwaway VM: the legacy_bindings.inc, util.inc, filter.inc and guiconfig.inc
 * helpers the legacy firewall pages call, which crates/ferrowall-model/src/filter_inc.rs
 * ports, over the rules lab (lab.in.xml with rules_lab.xml's sections, installed as
 * /conf/config.xml by record.sh filter_inc and put back after), recorded in
 * crates/ferrowall-model/testdata/goldens/filter_inc.json. Nothing is saved.
 *
 * guiconfig.inc starts a session and checks the sign-in, so its is_specialnet() and
 * get_specialnets() are taken from the file's text and evaluated as they are written there.
 *   php filter_inc.php > filter_inc.json
 */

require_once 'config.inc';
require_once 'util.inc';
require_once 'interfaces.inc';
require_once 'filter.inc';
require_once 'legacy_bindings.inc';

foreach (['is_specialnet', 'get_specialnets'] as $fn) {
    $source = file_get_contents('/usr/local/www/guiconfig.inc');
    if (!preg_match('/\nfunction ' . $fn . '\(.*?\n}\n/s', $source, $match)) {
        fwrite(STDERR, "no $fn in guiconfig.inc\n");
        exit(1);
    }
    eval($match[0]);
}

$calls = [];

function record($fn, $args)
{
    global $calls;
    $calls[] = ['fn' => $fn, 'args' => $args, 'result' => call_user_func_array($fn, $args)];
}

/* legacy_move_config_list_items(): five rules (their indices as their values), a target as
 * a page posts it (a string, or none) and the selected indices as posted. */
$five = ['r0', 'r1', 'r2', 'r3', 'r4'];
$moves = [
    ['3', ['0', '1']],
    ['0', ['3', '4']],
    ['2', ['2']],
    ['2', ['1', '2', '3']],
    ['5', ['0', '2']],
    [5, ['1']],
    ['9', ['1']],
    ['1', []],
    ['1', ['7']],
    ['1', ['abc']],
    ['1', ['01']],
    ['1', [' 2']],
    ['1', ['2.0']],
    ['x', ['1']],
    ['1.5', ['1']],
    ['-1', ['1']],
    ['', ['1']],
    ['01', ['3']],
];
foreach ($moves as [$id, $items]) {
    record('legacy_move_config_list_items', [$five, $id, $items]);
}
record('legacy_move_config_list_items', [$five, '1', 'notalist']);
record('legacy_move_config_list_items', ['notalist', '1', ['1']]);
record('legacy_move_config_list_items', [[], '0', ['0']]);

foreach (['port', 'network', 'host', ''] as $type) {
    record('legacy_list_aliases', [$type]);
}

$names = ['any', '(self)', 'lan', 'lanip', 'lab_group', 'lab_groupip', 'lo0', 'opt1', 'wan',
          'LAN', '', 'nope', '192.0.2.1', 'bogons', 'lab_hosts', 'lab_ports', 'lab_nets',
          'lab_macs', 'virusprot', 'sshlockout', 'lab_table', 'Lab_Hosts'];
foreach (legacy_list_aliases('') as $alias) {
    $names[] = $alias['name'];
}
foreach (legacy_list_aliases('port') as $alias) {
    $names[] = $alias['name'];
}
$names = array_values(array_unique($names));
foreach ($names as $name) {
    record('is_specialnet', [$name]);
    record('is_alias', [$name]);
    record('get_alias_description', [$name]);
    record('is_ipaddroralias', [$name]);
    record('is_portoralias', [$name]);
}
record('get_specialnets', []);
record('get_specialnets', [true]);

$ports = ['', '0', '1', '80', '65535', '65536', '-1', '08', '8 0', ' 80', '80 ', 'http', 'HTTP',
          'www', 'ssh', 'nope', '80:90', '90:80', '80:80', '0:5', '65535:1', 'a:b',
          'http:https', '80:', ':80', '80:90:100', '80-90', '1.5', '0x50', '1e2', '80;ls',
          '$(id)', '80:9999999'];
foreach ($ports as $port) {
    record('is_port', [$port]);
    record('is_portrange', [$port]);
    record('is_portoralias', [$port]);
}

foreach (['192.0.2.1', '192.0.2.0/24', '2001:db8::1', '2001:db8::/32', '192.0.2.256',
          '192.0.2.1 ', 'fe80::1%vtnet0', '::ffff:192.0.2.1', '1.2.3', ''] as $address) {
    record('is_ipaddroralias', [$address]);
}

record('get_tos_values', ['']);
record('get_tos_values', ['Do not change']);
record('get_protocols', []);

echo json_encode(['calls' => $calls], JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES) . "\n";

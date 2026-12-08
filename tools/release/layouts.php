<?php
/* Run on the throwaway by tools/release/state.sh, before any browser signs in: root and
 * readonly (page-all, so Announcements) are saved dashboard layouts without Announcements,
 * whose feed reaches opnsense.org. Through the User model's JsonField, as
 * DashboardController::saveWidgetsAction() stores a layout. Root gets every widget ferrowall
 * draws but Announcements (metadata ids as Core.xml spells them: `Wireguard`); readonly the
 * default layout less Announcements. WireGuard's widget only in the vpn state (the first
 * argument), where WireGuard is on: off, stock still asks service/show ("0" is true in
 * JavaScript, bug row 139) and the port says it is off, so no dashboard would match. */
require_once '/usr/local/opnsense/mvc/script/load_phalcon.php';
$u = new OPNsense\Auth\User();
$default = [
    ['id' => 'systeminformation', 'x' => 0, 'y' => 0, 'w' => 2],
    ['id' => 'memory', 'x' => 2, 'y' => 0],
    ['id' => 'disk', 'x' => 3, 'y' => 0],
    ['id' => 'interfacestatistics', 'x' => 4, 'y' => 0, 'w' => 4],
    ['id' => 'firewall', 'x' => 8, 'y' => 0, 'w' => 4],
    ['id' => 'gateways', 'x' => 2, 'y' => 1, 'w' => 2],
    ['id' => 'interfaces', 'x' => 4, 'y' => 1, 'w' => 4],
    ['id' => 'services', 'x' => 4, 'y' => 2, 'w' => '4'],
    ['id' => 'traffic', 'x' => 8, 'y' => 1, 'w' => 4],
    ['id' => 'cpu', 'x' => 0, 'y' => 1, 'w' => 2],
];
$seven = [
    ['id' => 'systeminformation', 'type' => 'systeminformation', 'x' => 0, 'y' => 0, 'w' => 4, 'widget' => []],
    ['id' => 'memory', 'type' => 'memory', 'x' => 4, 'y' => 0, 'w' => 2, 'widget' => []],
    ['id' => 'disk', 'type' => 'disk', 'x' => 6, 'y' => 0, 'w' => 2, 'widget' => []],
    ['id' => 'swap', 'type' => 'swap', 'x' => 8, 'y' => 0, 'w' => 2, 'widget' => []],
    ['id' => 'mbuf', 'type' => 'mbuf', 'x' => 10, 'y' => 0, 'w' => 2, 'widget' => []],
    ['id' => 'picture', 'type' => 'picture', 'x' => 4, 'y' => 1, 'w' => 4, 'widget' => []],
    ['id' => 'notes', 'type' => 'notes', 'x' => 8, 'y' => 1, 'w' => 4, 'widget' => ['note' => "Lab note\nsecond line"]],
    // Lobby part 2: the default dashboard's other widgets, never Announcements.
    ['id' => 'cpu', 'type' => 'cpu', 'x' => 0, 'y' => 2, 'w' => 4, 'widget' => []],
    ['id' => 'interfaces', 'type' => 'interfaces', 'x' => 4, 'y' => 2, 'w' => 4, 'widget' => []],
    ['id' => 'gateways', 'type' => 'gateways', 'x' => 8, 'y' => 2, 'w' => 4, 'widget' => []],
    ['id' => 'services', 'type' => 'services', 'x' => 0, 'y' => 3, 'w' => 4, 'widget' => []],
    ['id' => 'interfacestatistics', 'type' => 'interfacestatistics', 'x' => 4, 'y' => 3, 'w' => 8, 'widget' => []],
    ['id' => 'firewall', 'type' => 'firewall', 'x' => 0, 'y' => 4, 'w' => 12, 'widget' => []],
    ['id' => 'traffic', 'type' => 'traffic', 'x' => 0, 'y' => 5, 'w' => 12, 'widget' => []],
    // Lobby part 3: the rest Core.xml offers.
    ['id' => 'carp', 'type' => 'carp', 'x' => 0, 'y' => 6, 'w' => 4, 'widget' => []],
    ['id' => 'firewallstates', 'type' => 'firewallstates', 'x' => 4, 'y' => 6, 'w' => 2, 'widget' => []],
    ['id' => 'thermalsensors', 'type' => 'thermalsensors', 'x' => 6, 'y' => 6, 'w' => 6, 'widget' => []],
    ['id' => 'monit', 'type' => 'monit', 'x' => 0, 'y' => 7, 'w' => 4, 'widget' => []],
    ['id' => 'certificates', 'type' => 'certificates', 'x' => 4, 'y' => 7, 'w' => 8, 'widget' => []],
    ['id' => 'ipsecleases', 'type' => 'ipsecleases', 'x' => 0, 'y' => 8, 'w' => 4, 'widget' => []],
    ['id' => 'ipsectunnels', 'type' => 'ipsectunnels', 'x' => 4, 'y' => 8, 'w' => 4, 'widget' => []],
    ['id' => 'Wireguard', 'type' => 'Wireguard', 'x' => 8, 'y' => 8, 'w' => 4, 'widget' => []],
    ['id' => 'openvpnclients', 'type' => 'openvpnclients', 'x' => 0, 'y' => 9, 'w' => 6, 'widget' => []],
    ['id' => 'openvpnservers', 'type' => 'openvpnservers', 'x' => 6, 'y' => 9, 'w' => 6, 'widget' => []],
    ['id' => 'dnsmasqleases', 'type' => 'dnsmasqleases', 'x' => 0, 'y' => 10, 'w' => 4, 'widget' => []],
    ['id' => 'kealeases', 'type' => 'kealeases', 'x' => 4, 'y' => 10, 'w' => 4, 'widget' => []],
    ['id' => 'livelog', 'type' => 'livelog', 'x' => 8, 'y' => 10, 'w' => 4, 'widget' => []],
    ['id' => 'healthgraph', 'type' => 'healthgraph', 'x' => 0, 'y' => 11, 'w' => 6, 'widget' => []],
];
$state = $argv[1] ?? '';
if ($state !== 'vpn') {
    $seven = array_values(array_filter($seven, fn($widget) => $widget['id'] !== 'Wireguard'));
}
$u->getUserByName('root')->dashboard->serialize(['options' => [], 'widgets' => $seven]);
$u->getUserByName('readonly')->dashboard->serialize(['options' => [], 'widgets' => $default]);
$u->serializeToConfig(false, true);
OPNsense\Core\Config::getInstance()->save();
echo "layouts saved\n";

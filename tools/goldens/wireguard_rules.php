<?php

/*
 * Records what OPNsense's own WireGuard models do over the WireGuard lab (lab.in.xml with
 * wireguard_lab.xml's sections, every secret masked, installed as /conf/config.xml by
 * record.sh):
 *
 *     php wireguard_rules.php facts > out.json
 *         getNodes() and getNodeContent() of Client, Server and General over the lab, by
 *         model: each peer's `servers` as ClientField fills it, each instance's virtuals as
 *         ServerField sets them.
 *
 * Nothing is saved.
 */

require_once 'config.inc';
require_once '/usr/local/opnsense/mvc/script/load_phalcon.php';

use OPNsense\Wireguard\Client;
use OPNsense\Wireguard\General;
use OPNsense\Wireguard\Server;

$result = [];
foreach (['client' => new Client(), 'server' => new Server(), 'general' => new General()] as $name => $model) {
    $result[$name] = ['nodes' => $model->getNodes(), 'content' => $model->getNodeContent()];
}
echo json_encode($result, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES) . "\n";

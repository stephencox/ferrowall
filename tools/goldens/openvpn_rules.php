<?php

/*
 * Records what OPNsense's own OpenVPN model does over the OpenVPN lab (lab.in.xml with
 * openvpn_lab.xml's sections, every secret masked, installed as /conf/config.xml by
 * record.sh):
 *
 *     php openvpn_rules.php facts > out.json
 *         getInstanceById() for each instance of the lab, by uuid and by vpnid, with and
 *         without a role, and for the legacy sections LEGACY adds in place of <openvpn>;
 *     php openvpn_rules.php validate cases.json <index>
 *         one case of openvpn_rules.cases.json: with the case's `remove` refids (CAs and
 *         certificates) taken out of the config and its `legacy` section in place of
 *         <openvpn>, either a new instance or the case's `uuid`, given the case's values,
 *         then performValidation() (of the whole model with `full`). Its messages, and the
 *         instance's vpnid after the values were set.
 *
 * One case per process: VPNIdField and OpenVPNServerField keep their lists in statics.
 * Nothing is saved. A new instance's uuid is written as "{new}".
 */

require_once 'config.inc';
require_once '/usr/local/opnsense/mvc/script/load_phalcon.php';

use OPNsense\Core\Config;
use OPNsense\OpenVPN\OpenVPN;

const LEGACY = '<openvpn><openvpn-server><vpnid>7</vpnid><description>legacy server</description>'
    . '<local_port>1194</local_port><protocol>UDP4</protocol><mode>server_tls_user</mode>'
    . '<dev_mode>tun</dev_mode><caref>6b10000000c01</caref><certref>6b10000000e01</certref>'
    . '<interface>lan</interface><disable>1</disable></openvpn-server>'
    . '<openvpn-client><vpnid>8</vpnid><description>legacy client</description></openvpn-client></openvpn>';

/* The config's <openvpn> replaced by $xml's. */
function install_legacy($xml)
{
    $root = Config::getInstance()->object();
    unset($root->openvpn);
    $target = dom_import_simplexml($root);
    $source = dom_import_simplexml(simplexml_load_string($xml));
    $target->appendChild($target->ownerDocument->importNode($source, true));
}

/* Every <ca> and <cert> whose refid is listed, taken out. */
function remove_refids($refids)
{
    $root = dom_import_simplexml(Config::getInstance()->object());
    foreach (['ca', 'cert'] as $tag) {
        foreach (iterator_to_array($root->getElementsByTagName($tag)) as $item) {
            foreach ($item->getElementsByTagName('refid') as $refid) {
                if ($item->parentNode === $root && in_array($refid->textContent, $refids)) {
                    $root->removeChild($item);
                    break;
                }
            }
        }
    }
}

function uuids($model)
{
    $result = [];
    foreach ($model->Instances->Instance->iterateItems() as $uuid => $node) {
        $result[(string)$node->description] = $uuid;
    }
    return $result;
}

function facts()
{
    install_legacy(LEGACY);
    $model = new OpenVPN();
    $ids = uuids($model);
    $calls = [
        [$ids['lab_server'], null], ['1', null], ['1', 'client'], ['2', 'client'],
        [$ids['lab_client'], 'server'], [$ids['lab_tap'], null], ['3', null], ['7', null],
        ['7', 'client'], ['07', null], ['8', 'client'], ['99', null], ['', null],
    ];
    $result = [];
    foreach ($calls as [$id, $role]) {
        $result[] = [$id, $role, $model->getInstanceById($id, $role)];
    }
    return ['instance_by_id' => $result];
}

function validate_case($case)
{
    remove_refids($case['remove'] ?? []);
    if (!empty($case['legacy'])) {
        install_legacy($case['legacy']);
    }
    $model = new OpenVPN();
    if (!empty($case['instance'])) {
        $uuid = uuids($model)[$case['instance']];
        $node = $model->getNodeByReference("Instances.Instance.{$uuid}");
        $mask = null;
    } else {
        $node = $model->Instances->Instance->Add();
        $mask = $node->getAttribute('uuid');
    }
    $node->setNodes($case['set']);
    $messages = [];
    foreach ($model->performValidation(!empty($case['full'])) as $message) {
        $field = $mask === null ? $message->getField() : str_replace($mask, '{new}', $message->getField());
        $messages[] = [$field, $message->getMessage()];
    }
    return ['name' => $case['name'], 'messages' => $messages, 'vpnid' => (string)$node->vpnid];
}

if ($argv[1] == 'facts') {
    echo json_encode(facts(), JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES) . "\n";
} else {
    $cases = json_decode(file_get_contents($argv[2]), true);
    echo json_encode(validate_case($cases[(int)$argv[3]]), JSON_UNESCAPED_SLASHES) . "\n";
}

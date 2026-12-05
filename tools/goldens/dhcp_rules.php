<?php

/*
 * Records what OPNsense's own DHCP models do over the DHCP lab (lab.in.xml with
 * dhcp_lab.xml's sections, installed as /conf/config.xml by record.sh):
 *
 *     php dhcp_rules.php facts > out.json
 *         each model's getNodes() and getNodeContent() over the lab, by class, and
 *         configd's `service list` answer;
 *     php dhcp_rules.php validate cases.json <index>
 *         one case of dhcp_rules.cases.json: the class `model`, with the case's `virtualip`
 *         (an XML <virtualip> section) in place of the config's first; then the case's
 *         `set` given to a new item of the array at `add`, or to the item of the array at
 *         `item` whose field `match` has the value `value`, or (`model`-wide) its `set_model`
 *         to the whole model's setNodes(); then performValidation() (in full with `full`).
 *         Its messages, a new item's uuid written "{new}".
 *
 * One case per process: field types keep their lists in statics. Nothing is saved.
 */

require_once 'config.inc';
require_once '/usr/local/opnsense/mvc/script/load_phalcon.php';

use OPNsense\Core\Backend;
use OPNsense\Core\Config;

const MODELS = [
    'OPNsense\Kea\KeaDhcpv4', 'OPNsense\Kea\KeaDhcpv6', 'OPNsense\Kea\KeaCtrlAgent',
    'OPNsense\Kea\KeaDdns', 'OPNsense\DHCRelay\DHCRelay', 'OPNsense\Radvd\Radvd',
];

function facts()
{
    $result = ['service_list' => (new Backend())->configdRun('service list')];
    foreach (MODELS as $class) {
        try {
            $model = new $class();
            $result[$class] = ['nodes' => $model->getNodes(), 'content' => $model->getNodeContent()];
        } catch (\Throwable $e) {
            $result[$class] = ['error' => $e->getMessage()];
        }
    }
    return $result;
}

function install_virtualip($xml)
{
    $root = Config::getInstance()->object();
    unset($root->virtualip);
    $target = dom_import_simplexml($root);
    $source = dom_import_simplexml(simplexml_load_string($xml));
    $target->appendChild($target->ownerDocument->importNode($source, true));
}

function validate_case($case)
{
    if (!empty($case['virtualip'])) {
        install_virtualip($case['virtualip']);
    }
    $class = $case['model'];
    $model = new $class();
    $mask = null;
    if (isset($case['set_model'])) {
        $model->setNodes($case['set_model']);
    } elseif (!empty($case['add'])) {
        $node = $model->getNodeByReference($case['add'])->Add();
        $mask = $node->getAttribute('uuid');
        $node->setNodes($case['set']);
    } else {
        $found = null;
        foreach ($model->getNodeByReference($case['item'])->iterateItems() as $uuid => $node) {
            if ((string)$node->{$case['match']} === $case['value']) {
                $found = $node;
                break;
            }
        }
        $found->setNodes($case['set']);
    }
    $messages = [];
    foreach ($model->performValidation(!empty($case['full'])) as $message) {
        $field = $mask === null ? $message->getField() : str_replace($mask, '{new}', $message->getField());
        $messages[] = [$field, $message->getMessage()];
    }
    return ['name' => $case['name'], 'messages' => $messages];
}

if ($argv[1] == 'facts') {
    echo json_encode(facts(), JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES) . "\n";
} else {
    $cases = json_decode(file_get_contents($argv[2]), true);
    echo json_encode(validate_case($cases[(int)$argv[3]]), JSON_UNESCAPED_SLASHES) . "\n";
}

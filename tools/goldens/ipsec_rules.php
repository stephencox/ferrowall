<?php

/*
 * Records what OPNsense's own IPsec models do over the IPsec lab (lab.in.xml with
 * ipsec_lab.xml's sections, every secret masked, installed as /conf/config.xml by
 * record.sh):
 *
 *     php ipsec_rules.php facts > out.json
 *         Swanctl's getNodes() and getNodeContent() over the lab, and the configd answer
 *         VTIField reads (`ipsec list legacy_vti`), which the tests answer with;
 *     php ipsec_rules.php validate cases.json <index>
 *         one case of ipsec_rules.cases.json: in the case's `model` (Swanctl unless
 *         "ipsec"), either a new item of the case's `path` or the item whose description
 *         (`name` for a key pair) is the case's `item`, given the case's values (`set`),
 *         then performValidation() (of the whole model with `full`). Its messages, and the
 *         case's `read` fields of the item after validation.
 *
 * One case per process: ConnnectionField, PoolsField and IPsecProposalField keep their
 * lists in statics. Nothing is saved. A new item's uuid is written as "{new}".
 */

require_once 'config.inc';
require_once '/usr/local/opnsense/mvc/script/load_phalcon.php';

use OPNsense\Core\Backend;
use OPNsense\IPsec\IPsec;
use OPNsense\IPsec\Swanctl;

function facts()
{
    $model = new Swanctl();
    return [
        'nodes' => $model->getNodes(),
        'content' => $model->getNodeContent(),
        'legacy_vti' => (new Backend())->configdRun('ipsec list legacy_vti'),
    ];
}

function find_item($container, $label)
{
    foreach ($container->iterateItems() as $uuid => $node) {
        $own = isset($node->description) ? (string)$node->description : (string)$node->name;
        if ($own === $label) {
            return [$uuid, $node];
        }
    }
    throw new Exception("no item {$label}");
}

function validate_case($case)
{
    $model = ($case['model'] ?? '') == 'ipsec' ? new IPsec() : new Swanctl();
    $container = $model->getNodeByReference($case['path']);
    if (!empty($case['item'])) {
        [$uuid, $node] = find_item($container, $case['item']);
        $mask = null;
    } else {
        $node = $container->Add();
        $mask = $node->getAttribute('uuid');
    }
    $node->setNodes($case['set']);
    $messages = [];
    foreach ($model->performValidation(!empty($case['full'])) as $message) {
        $field = $mask === null ? $message->getField() : str_replace($mask, '{new}', $message->getField());
        $messages[] = [$field, $message->getMessage()];
    }
    $read = [];
    foreach ($case['read'] ?? [] as $name) {
        $read[$name] = (string)$node->$name;
    }
    return ['name' => $case['name'], 'messages' => $messages, 'read' => $read];
}

if ($argv[1] == 'facts') {
    echo json_encode(facts(), JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES) . "\n";
} else {
    $cases = json_decode(file_get_contents($argv[2]), true);
    echo json_encode(validate_case($cases[(int)$argv[3]]), JSON_UNESCAPED_SLASHES) . "\n";
}

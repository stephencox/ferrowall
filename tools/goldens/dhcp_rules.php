<?php

/*
 * Records what OPNsense's own DHCP models do over the DHCP lab (lab.in.xml with
 * dhcp_lab.xml's and dnsmasq_lab.xml's sections, installed as /conf/config.xml by record.sh):
 *
 *     php dhcp_rules.php facts > out.json
 *         each model's getNodes() and getNodeContent() over the lab, by class; configd's
 *         `service list` and `interface list ifconfig` answers; and KeaDhcpv4's content after
 *         its own setNodes([]) (`autocollect`);
 *     php dhcp_rules.php validate cases.json <index>
 *         one case of dhcp_rules.cases.json: the class `model`, with the case's `virtualip`
 *         (an XML <virtualip> section) and `sections` (whole root sections, as XML) in place
 *         of the config's own; then each of the case's `steps` (or the case itself as its one
 *         step): its `set` given to a new item of the array at `add`, or to the item of the
 *         array at `item` whose field `match` has the value `value`, or (`model`-wide) its
 *         `set_model` to the whole model's setNodes(); then performValidation() (in full with
 *         `full`). Its messages, new items' uuids written "{new}", "{new1}", ... in order.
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
    'OPNsense\Dnsmasq\Dnsmasq',
];

function facts()
{
    $result = [
        'service_list' => (new Backend())->configdRun('service list'),
        'interface_list_ifconfig' => (new Backend())->configdRun('interface list ifconfig'),
    ];
    /* KeaDhcpv4::setNodes() fills an autocollecting subnet's options from the interfaces. */
    $autocollect = new \OPNsense\Kea\KeaDhcpv4();
    $autocollect->setNodes([]);
    $result['autocollect'] = $autocollect->getNodeContent();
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

function install_sections($sections)
{
    $root = Config::getInstance()->object();
    $target = dom_import_simplexml($root);
    foreach ($sections as $xml) {
        $source = simplexml_load_string($xml);
        $name = $source->getName();
        unset($root->$name);
        $target->appendChild($target->ownerDocument->importNode(dom_import_simplexml($source), true));
    }
}

function apply_step($model, $step)
{
    if (isset($step['set_model'])) {
        $model->setNodes($step['set_model']);
        return null;
    }
    if (!empty($step['add'])) {
        $node = $model->getNodeByReference($step['add'])->Add();
        $node->setNodes($step['set']);
        return $node->getAttribute('uuid');
    }
    foreach ($model->getNodeByReference($step['item'])->iterateItems() as $node) {
        if ((string)$node->{$step['match']} === $step['value']) {
            $node->setNodes($step['set']);
            break;
        }
    }
    return null;
}

function validate_case($case)
{
    if (!empty($case['virtualip'])) {
        install_virtualip($case['virtualip']);
    }
    install_sections($case['sections'] ?? []);
    $class = $case['model'];
    $model = new $class();
    $masks = [];
    foreach ($case['steps'] ?? [$case] as $step) {
        $uuid = apply_step($model, $step);
        if ($uuid !== null) {
            $masks[$uuid] = count($masks) == 0 ? '{new}' : '{new' . count($masks) . '}';
        }
    }
    $messages = [];
    foreach ($model->performValidation(!empty($case['full'])) as $message) {
        $messages[] = [strtr($message->getField(), $masks), $message->getMessage()];
    }
    return ['name' => $case['name'], 'messages' => $messages];
}

if ($argv[1] == 'facts') {
    echo json_encode(facts(), JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES) . "\n";
} else {
    $cases = json_decode(file_get_contents($argv[2]), true);
    echo json_encode(validate_case($cases[(int)$argv[3]]), JSON_UNESCAPED_SLASHES) . "\n";
}

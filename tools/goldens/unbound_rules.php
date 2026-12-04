<?php

/*
 * Records what OPNsense's own Unbound model does over the Unbound lab (lab.in.xml with
 * unbound_lab.xml's sections, installed as /conf/config.xml by record.sh):
 *
 *     php unbound_rules.php facts > out.json
 *         getNodes() and getNodeContent() over the lab, and configd's `service list`
 *         answer the model's validation reads (the lab's Dnsmasq is enabled on 53053);
 *     php unbound_rules.php validate cases.json <index>
 *         one case of unbound_rules.cases.json: the case's `set` given to the host named
 *         `host` (a new host with "new"), or to a new blocklist with `blocklist`, or its
 *         `model` given to the whole model's setNodes(); then performValidation() (in full
 *         with `full`). Its messages, the host's `aliases` value, and every aliases.alias
 *         item as [host, hostname, domain, enabled, description], hosts named by hostname.
 *
 * One case per process: getHostAliases() keeps its cache for the model's life. Nothing is
 * saved. A new host's or blocklist's uuid is written as "{new}", a new alias's as "{alias}".
 */

require_once 'config.inc';
require_once '/usr/local/opnsense/mvc/script/load_phalcon.php';

use OPNsense\Core\Backend;
use OPNsense\Unbound\Unbound;

function facts()
{
    $model = new Unbound();
    return [
        'nodes' => $model->getNodes(),
        'content' => $model->getNodeContent(),
        'service_list' => (new Backend())->configdRun('service list'),
    ];
}

function host_names($model)
{
    $result = [];
    foreach ($model->hosts->host->iterateItems() as $uuid => $node) {
        $result[$uuid] = (string)$node->hostname;
    }
    return $result;
}

function validate_case($case)
{
    $model = new Unbound();
    $names = host_names($model);
    $known = [];
    foreach ($model->aliases->alias->iterateItems() as $uuid => $alias) {
        $known[] = $uuid;
    }
    $mask = null;
    $node = null;
    if (!empty($case['model'])) {
        $model->setNodes($case['model']);
    } elseif (!empty($case['blocklist'])) {
        $node = $model->dnsbl->blocklist->Add();
        $mask = $node->getAttribute('uuid');
        $node->setNodes($case['set']);
    } elseif (($case['host'] ?? '') == 'new') {
        $node = $model->hosts->host->Add();
        $mask = $node->getAttribute('uuid');
        $names[$mask] = '{new}';
        $node->setNodes($case['set']);
    } else {
        $uuid = array_search($case['host'], $names);
        $node = $model->getNodeByReference("hosts.host.{$uuid}");
        $node->setNodes($case['set']);
    }
    $messages = [];
    foreach ($model->performValidation(!empty($case['full'])) as $message) {
        $field = $mask === null ? $message->getField() : str_replace($mask, '{new}', $message->getField());
        $field = preg_replace_callback('/^aliases\.alias\.([0-9a-f-]{36})/', function ($m) use ($known) {
            return in_array($m[1], $known) ? $m[0] : 'aliases.alias.{alias}';
        }, $field);
        $messages[] = [$field, $message->getMessage()];
    }
    $aliases = [];
    foreach ($model->aliases->alias->iterateItems() as $alias) {
        $host = (string)$alias->host;
        $aliases[] = [
            $names[$host] ?? $host,
            (string)$alias->hostname,
            (string)$alias->domain,
            (string)$alias->enabled,
            (string)$alias->description,
        ];
    }
    $result = ['name' => $case['name'], 'messages' => $messages, 'aliases' => $aliases];
    if ($node !== null && isset($node->aliases)) {
        $result['host_aliases'] = (string)$node->aliases;
    }
    return $result;
}

if ($argv[1] == 'facts') {
    echo json_encode(facts(), JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES) . "\n";
} else {
    $cases = json_decode(file_get_contents($argv[2]), true);
    echo json_encode(validate_case($cases[(int)$argv[3]]), JSON_UNESCAPED_SLASHES) . "\n";
}

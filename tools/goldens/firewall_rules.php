<?php

/*
 * Records what OPNsense's own Filter and DNat models do over the rules lab (lab.in.xml with
 * rules_lab.xml's sections, installed as /conf/config.xml by record.sh):
 *
 *     php firewall_rules.php facts legacy_forwards.xml > out.json
 *         each rule's sort_order and prio_group; the legacy port forwards of
 *         legacy_forwards.xml (put in place of <nat>) loaded and saved by DNat; where a
 *         Source NAT mode is saved; and
 *         the priority group of rules naming interfaces that don't exist (filter and
 *         Source NAT rules);
 *     php firewall_rules.php validate cases.json <index>
 *         one case of firewall_rules.cases.json: a new item at the case's path given the
 *         case's values, then the model's performValidation() of the changed fields.
 *
 * One case per process: DNatSequenceField counts in a static property. Nothing is saved; the
 * config changes in memory only. A uuid the model makes is written as "{new}" (or "{new1}",
 * "{new2}" in load order).
 */

require_once 'config.inc';
require_once '/usr/local/opnsense/mvc/script/load_phalcon.php';

use OPNsense\Core\Config;
use OPNsense\Firewall\DNat;
use OPNsense\Firewall\Filter;
use OPNsense\Firewall\Util;

function priorities()
{
    $result = [];
    $model = new Filter();
    foreach (['rules.rule', 'snatrules.rule', 'npt.rule', 'onetoone.rule'] as $path) {
        foreach ($model->getNodeByReference($path)->iterateItems() as $uuid => $rule) {
            $result[] = [$path, $uuid, (string)$rule->sort_order, (string)$rule->prio_group];
        }
    }
    return $result;
}

/* The priority group of a rule whose interface or received-on names an interface that
 * doesn't exist, each case a rule of its own added to a fresh config. */
function missing_interfaces()
{
    $cases = [
        ['nope', ''],
        ['lan,nope', ''],
        ['lan', 'nope'],
        ['lan', 'nope,lan'],
        ['', 'nope'],
    ];
    $result = [];
    foreach ($cases as [$interface, $received_on]) {
        Config::getInstance()->forceReload();
        $rules = Config::getInstance()->object()->OPNsense->Firewall->Filter->rules;
        $rule = $rules->addChild('rule');
        $rule->addAttribute('uuid', '00000000-0000-4000-8000-0000000000aa');
        $rule->addChild('interface', $interface);
        $rule->addChild('received-on', $received_on);
        $model = new Filter();
        $added = $model->getNodeByReference('rules.rule.00000000-0000-4000-8000-0000000000aa');
        $result[] = [$interface, $received_on, (string)$added->prio_group];
    }
    Config::getInstance()->forceReload();
    return $result;
}

/* 26.7.10's SourceNatRuleField::getPriority(): a Source NAT rule naming only interfaces that
 * don't exist sorts into 600000. */
function missing_snat_interfaces()
{
    $result = [];
    foreach (['nope', 'lan,nope', 'lan', ''] as $interface) {
        Config::getInstance()->forceReload();
        $rules = Config::getInstance()->object()->OPNsense->Firewall->Filter->snatrules;
        $rule = $rules->addChild('rule');
        $rule->addAttribute('uuid', '00000000-0000-4000-8000-0000000000ab');
        $rule->addChild('interface', $interface);
        $model = new Filter();
        $added = $model->getNodeByReference('snatrules.rule.00000000-0000-4000-8000-0000000000ab');
        $result[] = [$interface, (string)$added->prio_group];
    }
    Config::getInstance()->forceReload();
    return $result;
}

/* The config's <nat> replaced by the file's. */
function install_nat($file)
{
    $root = Config::getInstance()->object();
    unset($root->nat);
    $target = dom_import_simplexml($root);
    $source = dom_import_simplexml(simplexml_load_file($file));
    $target->appendChild($target->ownerDocument->importNode($source, true));
}

/* Every uuid the model made in $text, in order of appearance, as {new1}, {new2}, ... */
function mask_new($text, $known)
{
    $found = [];
    return preg_replace_callback(
        '/[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}/',
        function ($match) use (&$found, $known) {
            if (in_array($match[0], $known)) {
                return $match[0];
            }
            if (!isset($found[$match[0]])) {
                $found[$match[0]] = '{new' . (count($found) + 1) . '}';
            }
            return $found[$match[0]];
        },
        $text
    );
}

function legacy_forwards($file)
{
    Config::getInstance()->forceReload();
    install_nat($file);
    $model = new DNat();
    $nodes = json_encode($model->getNodes(), JSON_UNESCAPED_SLASHES);
    $model->serializeToConfig(false, true);
    $nat = json_encode(Config::getInstance()->toArray(listtags())['nat'], JSON_UNESCAPED_SLASHES);
    $known = ['cccccccc-cccc-4ccc-8ccc-cccccccccccc'];
    return [
        'nodes' => json_decode(mask_new($nodes, $known), true),
        'nat' => json_decode(mask_new($nat, $known), true),
    ];
}

/* Where a mode is saved: [stored mode (null: none), mode set, nat.outbound.mode after]. */
function snat_modes()
{
    $result = [];
    foreach ([['hybrid', 'advanced'], ['hybrid', 'hybrid'], [null, 'automatic'], ['bogus', 'hybrid']] as [$stored, $mode]) {
        Config::getInstance()->forceReload();
        $outbound = Config::getInstance()->object()->nat->outbound;
        unset($outbound->mode);
        if ($stored !== null) {
            $outbound->mode = $stored;
        }
        $model = new Filter();
        $loaded = (string)$model->general->snat_mode;
        $model->general->snat_mode = $mode;
        $model->serializeToConfig(false, true);
        $after = Config::getInstance()->object()->nat->outbound;
        $result[] = [
            'stored' => $stored,
            'loaded' => $loaded,
            'set' => $mode,
            'saved' => isset($after->mode) ? (string)$after->mode : null,
        ];
    }
    return $result;
}

function validate_case($case)
{
    $class = $case['model'] == 'DNat' ? DNat::class : Filter::class;
    $model = new $class();
    $node = $model->getNodeByReference($case['path'])->Add();
    $node->setNodes($case['set']);
    $uuid = $node->getAttribute('uuid');
    $messages = [];
    foreach ($model->performValidation(false) as $message) {
        $messages[] = [str_replace($uuid, '{new}', $message->getField()), $message->getMessage()];
    }
    return ['name' => $case['name'], 'messages' => $messages];
}

if ($argv[1] == 'facts') {
    $result = ['priorities' => priorities()];
    $result['legacy_forwards'] = legacy_forwards($argv[2]);
    $result['snat_modes'] = snat_modes();
    $result['missing_interfaces'] = missing_interfaces();
    $result['missing_snat_interfaces'] = missing_snat_interfaces();
    echo json_encode($result, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES) . "\n";
} else {
    $cases = json_decode(file_get_contents($argv[2]), true);
    echo json_encode(validate_case($cases[(int)$argv[3]]), JSON_UNESCAPED_SLASHES) . "\n";
}

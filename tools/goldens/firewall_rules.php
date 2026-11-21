<?php

/*
 * Records what OPNsense's own Filter and DNat models do over the rules lab (lab.in.xml with
 * rules_lab.xml's sections, installed as /conf/config.xml by record.sh):
 *
 *     php firewall_rules.php facts legacy_forwards.xml > out.json
 *         each rule's sort_order and prio_group; the legacy port forwards of
 *         legacy_forwards.xml (put in place of <nat>) loaded and saved by DNat; where a
 *         Source NAT mode is saved; Util::getAntiLockout() over web GUI and SSH settings;
 *         and Source NAT's automatic rules (the controller's private
 *         getAutomaticOutboundNatRules(), through Reflection) over interface layouts;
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

/* Util::getAntiLockout() after each change of the lab's settings, on a fresh config. */
function anti_lockout()
{
    $cases = [
        'lab' => function ($cfg) {
        },
        'https, redirect on' => function ($cfg) {
            $cfg->system->webgui->protocol = 'https';
            unset($cfg->system->webgui->port);
        },
        'https on a port, no redirect' => function ($cfg) {
            $cfg->system->webgui->protocol = 'https';
            $cfg->system->webgui->port = '4443';
            $cfg->system->webgui->disablehttpredirect = '1';
        },
        'ssh on its own port' => function ($cfg) {
            $cfg->system->ssh->port = '2222';
        },
        'ssh off' => function ($cfg) {
            unset($cfg->system->ssh->enabled);
        },
        'noantilockout' => function ($cfg) {
            $cfg->system->webgui->noantilockout = '1';
        },
        'no lan, opt2 and wan' => function ($cfg) {
            $lan = $cfg->interfaces->lan;
            $cfg->interfaces->addChild('wan')->addChild('if', 'vtnet1');
            $cfg->interfaces->addChild('opt2')->addChild('if', 'vtnet2');
            unset($lan[0]);
        },
        'only lo0' => function ($cfg) {
            $lan = $cfg->interfaces->lan;
            unset($lan[0]);
        },
    ];
    $result = [];
    foreach ($cases as $name => $change) {
        Config::getInstance()->forceReload();
        $change(Config::getInstance()->object());
        $result[] = [$name, Util::getAntiLockout()];
    }
    return $result;
}

/* SourceNatController::getAutomaticOutboundNatRules() over interface layouts. */
function automatic_outbound()
{
    $layouts = [
        'lab' => '',
        'dhcp wan' => '<wan><enable>1</enable><if>vtnet1</if><ipaddr>dhcp</ipaddr></wan>',
        'static wan with a gateway, an opt' => '<wan><enable>1</enable><if>vtnet1</if><descr>Uplink</descr><ipaddr>198.51.100.2</ipaddr><gateway>WAN_GW</gateway></wan><opt1><if>vtnet2</if><ipaddr>192.0.2.1</ipaddr></opt1>',
        'pppoe and an OpenVPN with a gateway' => '<wan><if>pppoe0</if><ipaddr>pppoe</ipaddr></wan><opt3><if>ovpns1</if><ipaddr>10.8.0.1</ipaddr><gateway>VPN_GW</gateway></opt3><opt4><if>vtnet3</if><ipaddr>dhcp6</ipaddr></opt4><opt5><if>vtnet4</if><ipaddr>none</ipaddr><gateway>none</gateway></opt5>',
    ];
    $method = new ReflectionMethod(\OPNsense\Firewall\Api\SourceNatController::class, 'getAutomaticOutboundNatRules');
    $controller = (new ReflectionClass(\OPNsense\Firewall\Api\SourceNatController::class))->newInstanceWithoutConstructor();
    $result = [];
    foreach ($layouts as $name => $xml) {
        Config::getInstance()->forceReload();
        if ($xml !== '') {
            $target = dom_import_simplexml(Config::getInstance()->object()->interfaces);
            $fragment = dom_import_simplexml(simplexml_load_string("<x>$xml</x>"));
            foreach ($fragment->childNodes as $child) {
                $target->appendChild($target->ownerDocument->importNode($child, true));
            }
        }
        $result[] = [$name, $method->invoke($controller)];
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
    $result['anti_lockout'] = anti_lockout();
    $result['automatic_outbound'] = automatic_outbound();
    echo json_encode($result, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES) . "\n";
} else {
    $cases = json_decode(file_get_contents($argv[2]), true);
    echo json_encode(validate_case($cases[(int)$argv[3]]), JSON_UNESCAPED_SLASHES) . "\n";
}

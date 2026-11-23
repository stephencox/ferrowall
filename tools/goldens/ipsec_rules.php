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
 *         case's `read` fields of the item after validation;
 *     php ipsec_rules.php keys cases.json > keys.json
 *         parseCryptographicKey() of every key the cases set and the lab's key pairs hold,
 *         as each type, by "<type>|<key as the case or the lab has it>": what the IPsec
 *         helper's `key` step answers, for the tests' configd.
 *
 * A case's key may be a placeholder: `{lab_rsa.publicKey}` and the like, which
 * /tmp/golden-ipsec-keys.json (record.sh writes it from the unmasked lab, and removes it)
 * maps to the key, and `{dsa.publicKey}` / `{dsa.privateKey}`, a DSA pair made here.
 *
 * One case per process: ConnnectionField, PoolsField and IPsecProposalField keep their
 * lists in statics. Nothing is saved. A new item's uuid is written as "{new}".
 */

require_once 'config.inc';
require_once '/usr/local/opnsense/mvc/script/load_phalcon.php';

use OPNsense\Core\Backend;
use OPNsense\IPsec\IPsec;
use OPNsense\IPsec\Swanctl;

function placeholders()
{
    static $keys = null;
    if ($keys === null) {
        $file = '/tmp/golden-ipsec-keys.json';
        $keys = is_file($file) ? json_decode(file_get_contents($file), true) : [];
        $dsa = openssl_pkey_new(['private_key_type' => OPENSSL_KEYTYPE_DSA, 'private_key_bits' => 1024]);
        openssl_pkey_export($dsa, $private);
        $keys['{dsa.privateKey}'] = $private;
        $keys['{dsa.publicKey}'] = openssl_pkey_get_details($dsa)['key'];
    }
    return $keys;
}

function substitute($set)
{
    foreach ($set as $name => $value) {
        if (is_string($value) && isset(placeholders()[$value])) {
            $set[$name] = placeholders()[$value];
        }
    }
    return $set;
}

/* openssl_error_string() pops the oldest error queued: emptied, as the IPsec helper does. */
function clear_openssl_errors()
{
    while (openssl_error_string() !== false) {
    }
}

function parsed($key, $type)
{
    placeholders();
    clear_openssl_errors();
    try {
        $found = (new IPsec())->parseCryptographicKey(placeholders()[$key] ?? $key, $type);
        return ['size' => $found['size'], 'fingerprint' => $found['fingerprint']];
    } catch (\Exception $e) {
        return ['message' => $e->getMessage()];
    }
}

function keys($cases)
{
    $values = [];
    foreach ($cases as $case) {
        foreach (['publicKey', 'privateKey'] as $name) {
            if (!empty($case['set'][$name])) {
                $values[] = $case['set'][$name];
            }
        }
    }
    foreach ((new IPsec())->keyPairs->keyPair->iterateItems() as $node) {
        foreach (['publicKey', 'privateKey'] as $name) {
            if (!empty((string)$node->$name)) {
                $values[] = (string)$node->$name;
            }
        }
    }
    $result = [];
    foreach (array_unique($values) as $value) {
        foreach (['public', 'private'] as $type) {
            $result["{$type}|{$value}"] = parsed($value, $type);
        }
    }
    return $result;
}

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
    $node->setNodes(substitute($case['set']));
    clear_openssl_errors();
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
} elseif ($argv[1] == 'keys') {
    $cases = json_decode(file_get_contents($argv[2]), true);
    echo json_encode(keys($cases), JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES) . "\n";
} else {
    $cases = json_decode(file_get_contents($argv[2]), true);
    echo json_encode(validate_case($cases[(int)$argv[3]]), JSON_UNESCAPED_SLASHES) . "\n";
}

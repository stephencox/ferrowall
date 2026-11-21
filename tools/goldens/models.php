<?php

/*
 * Records what OPNsense's own model classes do with the VM's config: for one model class,
 * its getNodes(), getNodeContent() and toXML(), the section serializeToConfig() writes back
 * unchanged, and, when the model has an array, the same after setNodes() adds one item.
 * Run on the throwaway VM only, one model per process (classes cache option lists in
 * static properties):
 *
 *     php models.php 'OPNsense\Cron\Cron'
 *
 * The config is changed in memory only; nothing is saved.
 */

require_once '/usr/local/opnsense/mvc/script/load_phalcon.php';

use OPNsense\Core\Config;

const UUID = '/[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}/';
const UNIQID = '/[0-9a-f]{14}\.[0-9]{8}/';
const PERSISTED_AT = '/persisted_at="[0-9.]+"/';

/* Generated ids and save times differ on every run, so they become placeholders. */
function mask($value)
{
    if (is_array($value)) {
        $masked = [];
        foreach ($value as $key => $item) {
            $masked[is_string($key) ? mask($key) : $key] = mask($item);
        }
        return $masked;
    }
    if (!is_string($value)) {
        return $value;
    }
    return preg_replace([UUID, UNIQID, PERSISTED_AT], ['<uuid>', '<uniqid>', 'persisted_at="<now>"'], $value);
}

function messages($validation)
{
    $result = [];
    foreach ($validation as $message) {
        $result[] = [$message->getField(), $message->getMessage()];
    }
    return $result;
}

/* The mounted section as serializeToConfig() left it in the config. */
function section($model)
{
    $mount = (string)simplexml_load_file(
        preg_replace('/\.php$/', '.xml', (new ReflectionClass($model))->getFileName())
    )->mount;
    $xpath = str_starts_with($mount, '//') ? $mount : '/opnsense' . rtrim($mount, '+');
    $parts = [];
    foreach (Config::getInstance()->xpath($xpath) as $node) {
        $parts[] = simplexml_import_dom($node)->asXML();
    }
    return $parts;
}

/* The reference of the first array in the model, depth first, or null. */
function first_array($node)
{
    foreach ($node->iterateItems() as $child) {
        if ($child->isArrayType()) {
            return $child->__reference;
        }
        if ($child->isContainer()) {
            $found = first_array($child);
            if ($found !== null) {
                return $found;
            }
        }
    }
    return null;
}

$class = $argv[1];

/*
 * AliasField's table counters change with every packet pf checks against them, so PHP is
 * given the same `filter diag table_size` answer the replays use (record.sh configd), in
 * the cache AliasField keeps it in, rather than asking configd again.
 */
if (is_file('/tmp/golden-table-size.json')) {
    $stats = json_decode(file_get_contents('/tmp/golden-table-size.json'), true);
    $cache = new ReflectionProperty(\OPNsense\Firewall\FieldTypes\AliasField::class, 'current_stats');
    $cache->setValue(null, !empty($stats['details']) ? $stats['details'] : []);
}
$result = ['class' => $class];
try {
    $model = new $class();
    $result['nodes'] = $model->getNodes();
    $result['content'] = $model->getNodeContent();
    $result['xml'] = $model->toXML()->asXML();
    $result['volatile'] = $model->isVolatile();
    $result['messages_full'] = messages($model->performValidation(true));
    if (!$model->isVolatile()) {
        $model->serializeToConfig(false, true);
        $result['section'] = section($model);
        $array = first_array($model);
        if ($array !== null) {
            $result['array'] = $array;
            /* A new request: the port forwards' sequence counter (a static) starts over. */
            (new ReflectionProperty(\OPNsense\Firewall\FieldTypes\DNatSequenceField::class, 'current_max_seq'))
                ->setValue(null, null);
            $model = new $class();
            $model->getNodeByReference($array)->add();
            $result['added_messages'] = messages($model->performValidation(false));
            $model->serializeToConfig(false, true);
            $result['added_section'] = section($model);
        }
    }
} catch (\Throwable $e) {
    $result['error'] = $e->getMessage();
}
/*
 * The keys in the lab config are redacted, and a model that decodes one (Trust\Cert's prv)
 * gets bytes that aren't UTF-8; those become U+FFFD. Anything else that can't be encoded
 * stops the recording.
 */
echo json_encode(
    mask($result),
    JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_INVALID_UTF8_SUBSTITUTE | JSON_THROW_ON_ERROR
) . "\n";

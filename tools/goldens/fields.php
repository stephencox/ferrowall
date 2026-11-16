<?php

/*
 * Records what OPNsense's BaseModel does with each case of a cases file: a one-off model is
 * built from the case's <items>, loaded from the case's config section, given the case's
 * setNodes() input, and then read back. Run on the throwaway VM only:
 *
 *     php fields.php cases.json > results.json
 *
 * The config is changed in memory only; nothing is saved.
 */

require_once '/usr/local/opnsense/mvc/script/load_phalcon.php';

use OPNsense\Core\Config;

const UUID = '/[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}/';
const UNIQID = '/[0-9a-f]{14}\.[0-9]{8}/';

function install_config($section)
{
    $root = Config::getInstance()->object();
    foreach ($root->xpath('//OPNsense/golden') as $old) {
        unset($old[0]);
    }
    if ($section === null) {
        return;
    }
    if (!isset($root->OPNsense)) {
        $root->addChild('OPNsense');
    }
    $target = dom_import_simplexml($root->OPNsense);
    $source = dom_import_simplexml(simplexml_load_string("<golden>$section</golden>"));
    $target->appendChild($target->ownerDocument->importNode($source, true));
}

function messages($validation)
{
    $result = [];
    foreach ($validation as $message) {
        $result[] = [$message->getField(), $message->getMessage()];
    }
    return $result;
}

/* Generated ids differ on every run, so they are replaced by placeholders. */
function mask($value)
{
    $json = json_encode($value, JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE);
    $json = preg_replace([UUID, UNIQID], ['<uuid>', '<uniqid>'], $json);
    return json_decode($json, true);
}

function record($class, $case)
{
    install_config($case['config'] ?? null);
    $model = new $class();
    if (array_key_exists('set', $case)) {
        $model->setNodes($case['set']);
    }
    $result = ['nodes' => $model->getNodes(), 'changed' => []];
    foreach ($model->getFlatNodes() as $reference => $node) {
        $result['changed'][$reference] = $node->isFieldChanged();
    }
    $result['messages'] = messages($model->performValidation(false));
    $result['messages_full'] = messages($model->performValidation(true));
    $section = $model->toXML()->xpath('//OPNsense/golden')[0];
    foreach (['version', 'persisted_at', 'description'] as $attribute) {
        unset($section[$attribute]);
    }
    $result['xml'] = $section->asXML();
    if (isset($case['sorted_by'])) {
        $sort = $case['sorted_by'];
        $result['sorted'] = [];
        $items = $model->getNodeByReference($sort['path'])->sortedBy($sort['fields'], $sort['descending'] ?? false);
        foreach ($items as $item) {
            $result['sorted'][] = $item->getAttribute('uuid');
        }
    }
    return $result;
}

$cases = json_decode(file_get_contents($argv[1]), true);
$dir = sys_get_temp_dir() . '/goldens/OPNsense/Golden';
@mkdir($dir, 0700, true);
$results = [];
foreach ($cases as $n => $case) {
    /* One class per case: BaseModel caches field classes per model path. */
    $class = "Case$n";
    file_put_contents(
        "$dir/$class.xml",
        "<model><mount>//OPNsense/golden</mount><version>1.0.0</version>" .
        "<description>golden</description><items>{$case['items']}</items></model>"
    );
    file_put_contents("$dir/$class.php", "<?php\nnamespace OPNsense\\Golden;\nclass $class extends \\OPNsense\\Base\\BaseModel\n{\n}\n");
    require_once "$dir/$class.php";
    try {
        $result = record("OPNsense\\Golden\\$class", $case);
    } catch (\Throwable $e) {
        $result = ['error' => $e->getMessage()];
    }
    $results[] = ['name' => $case['name']] + mask($result);
}
echo json_encode($results, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE) . "\n";

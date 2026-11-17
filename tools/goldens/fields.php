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

/* With a language (argv[3]), gettext() translates as ControllerRoot::setLang() sets it up. */
if (!empty($argv[3])) {
    $locale = "{$argv[3]}.UTF-8";
    setlocale(LC_ALL, $locale);
    putenv("LANG=$locale");
    textdomain('OPNsense');
    bindtextdomain('OPNsense', '/usr/local/share/locale');
    bind_textdomain_codeset('OPNsense', $locale);
}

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

/* Replaces whole root sections (<interfaces>, <cert>...) for fields that list them. */
function install_document($sections)
{
    $root = Config::getInstance()->object();
    foreach ($sections as $section) {
        $source = simplexml_load_string($section);
        $name = $source->getName();
        foreach ($root->xpath("/opnsense/$name") as $old) {
            unset($old[0]);
        }
    }
    $target = dom_import_simplexml($root);
    foreach ($sections as $section) {
        $source = dom_import_simplexml(simplexml_load_string($section));
        $target->appendChild($target->ownerDocument->importNode($source, true));
    }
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
    install_document($case['document'] ?? []);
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

/*
 * One case per process (php fields.php cases.json <index>): field classes cache their
 * option lists in static properties, and BaseModel caches field classes per model path.
 */
$n = (int)$argv[2];
$case = json_decode(file_get_contents($argv[1]), true)[$n];
$dir = sys_get_temp_dir() . '/goldens/OPNsense/Golden';
@mkdir($dir, 0700, true);
file_put_contents(
    "$dir/Golden.xml",
    "<model><mount>//OPNsense/golden</mount><version>1.0.0</version>" .
    "<description>golden</description><items>{$case['items']}</items></model>"
);
file_put_contents("$dir/Golden.php", "<?php\nnamespace OPNsense\\Golden;\nclass Golden extends \\OPNsense\\Base\\BaseModel\n{\n}\n");
require_once "$dir/Golden.php";
/* Further one-off models a case relates to: {"class": "GoldenB", "mount": ..., "items": ...}. */
foreach ($case['models'] ?? [] as $extra) {
    $name = $extra['class'];
    $extra_dir = sys_get_temp_dir() . "/goldens/OPNsense/$name";
    @mkdir($extra_dir, 0700, true);
    file_put_contents(
        "$extra_dir/$name.xml",
        "<model><mount>{$extra['mount']}</mount><version>1.0.0</version>" .
        "<description>golden</description><items>{$extra['items']}</items></model>"
    );
    file_put_contents("$extra_dir/$name.php", "<?php\nnamespace OPNsense\\$name;\nclass $name extends \\OPNsense\\Base\\BaseModel\n{\n}\n");
    require_once "$extra_dir/$name.php";
}
try {
    $result = record('OPNsense\Golden\Golden', $case);
} catch (\Throwable $e) {
    $result = ['error' => $e->getMessage()];
}
echo json_encode(['name' => $case['name']] + mask($result), JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE) . "\n";

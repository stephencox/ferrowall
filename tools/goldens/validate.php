<?php

/*
 * Records how OPNsense's BaseModel validates each case of validate.cases.json: a one-off
 * model is built from the case's <items>, loaded from the case's config section, given
 * each of the case's setNodes() inputs in turn, and then validated: changed fields only,
 * every field, and through validate() with the case's source and target references.
 * Run on the throwaway VM only, one case per process (constraints and field classes keep
 * caches in static properties):
 *
 *     php validate.php cases.json <index>
 *
 * The config is changed in memory only; nothing is saved. The cases use fixed uuids, so
 * nothing is masked.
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

/* A case's "document": each section replaces the config's top-level one of its name. */
function install_document($sections)
{
    $root = Config::getInstance()->object();
    foreach ($sections as $section) {
        $name = simplexml_load_string($section)->getName();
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

/* validate()'s array as [field, message] pairs, in its order. */
function pairs($validated)
{
    $result = [];
    foreach ($validated as $field => $message) {
        $result[] = [(string)$field, $message];
    }
    return $result;
}

function record($class, $case)
{
    install_document($case['document'] ?? []);
    install_config($case['config'] ?? null);
    $model = new $class();
    foreach ($case['sets'] as $set) {
        $model->setNodes($set);
    }
    $result = ['changed' => []];
    foreach ($model->getFlatNodes() as $reference => $node) {
        $result['changed'][$reference] = $node->isFieldChanged();
    }
    [$source, $target] = $case['validate'] ?? [null, ''];
    $result['messages'] = messages($model->performValidation(false));
    $result['messages_full'] = messages($model->performValidation(true));
    $result['validate'] = pairs($model->validate($source, $target));
    $result['validate_full'] = pairs($model->validate($source, $target, true));
    return $result;
}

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
try {
    $result = record('OPNsense\Golden\Golden', $case);
} catch (\Throwable $e) {
    $result = ['error' => $e->getMessage()];
}
echo json_encode(['name' => $case['name']] + $result, JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE) . "\n";

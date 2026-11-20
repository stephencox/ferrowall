<?php

/*
 * On the throwaway VM only, with the config to read already at /conf/config.xml: what
 * ConfigMaintenance makes of it, for crates/ferrowall-model/testdata/goldens/defaults.php.json:
 *   - "classes": each model's PHP class declaration (namespace, use and class lines), as
 *     ferrowall reads the installed classes;
 *   - "map": getMap(), the mounts of the models whose class extends BaseModel;
 *   - "sections": traverseConfig(), sorted as getInstalledSectionsAction() sorts it;
 *   - "reset": for each section, DefaultsController::resetAction()'s change to it on its
 *     own: a model's serialized defaults at its mount, or what delItem() leaves there.
 * Nothing is saved: each reset is undone by reloading the config from disk.
 *   php defaults.php > defaults.php.json
 */

require_once 'config.inc';

use OPNsense\Core\Config;
use OPNsense\Core\ConfigMaintenance;

$model_dir = '/usr/local/opnsense/mvc/app/models/';
$classes = [];
foreach (new RecursiveIteratorIterator(new RecursiveDirectoryIterator($model_dir)) as $file) {
    if (substr($file->getFilename(), -4) !== '.php') {
        continue;
    }
    $path = $file->getPathname();
    if (!file_exists(substr($path, 0, -4) . '.xml')) {
        continue;
    }
    $kept = [];
    foreach (file($path) as $line) {
        if (preg_match('/^\s*(namespace|use)\s+[^;]+;|^\s*(abstract\s+|final\s+)?class\s+\w+(\s+extends\s+[\\\\\w]+)?/', $line)) {
            $kept[] = rtrim($line);
        }
    }
    $classes[substr($path, strlen($model_dir))] = implode("\n", $kept);
}
ksort($classes);

function section_xml($id)
{
    $nodes = Config::getInstance()->object()->xpath('/opnsense/' . str_replace('.', '/', $id));
    $out = [];
    foreach ($nodes as $node) {
        $out[] = preg_replace('/ persisted_at="[^"]*"/', ' persisted_at="<time>"', $node->asXML());
    }
    return $out;
}

$cm = new ConfigMaintenance();
$map = $cm->getMap();
ksort($map);
$sections = iterator_to_array($cm->traverseConfig(), false);
usort($sections, fn($a, $b) => strcasecmp($a['description'], $b['description']));
$reset = [];
foreach ($sections as $section) {
    $id = $section['id'];
    Config::getInstance()->forceReload();
    $cm = new ConfigMaintenance();
    if (isset($map[$id])) {
        $mdl = new $map[$id]['class'](true);
        $mdl->Default();
        $mdl->serializeToConfig(false, true);
    } else {
        $cm->delItem($id);
    }
    $reset[$id] = section_xml($id);
}
Config::getInstance()->forceReload();
foreach ($map as $mount => $entry) {
    $map[$mount] = ['description' => $entry['description'], 'class' => $entry['class']];
}
echo json_encode(['classes' => $classes, 'map' => $map, 'sections' => $sections, 'reset' => $reset],
    JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES) . "\n";

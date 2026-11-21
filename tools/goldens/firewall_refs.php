<?php

/*
 * Records where the lab's firewall objects are used, and what renaming each does to the
 * config, as OPNsense's own Alias, Category and Group models answer over the lab config
 * (installed as /conf/config.xml by record.sh). Each rename runs on a fresh copy of the
 * config in memory; nothing is saved. The configs after a rename are the sections the
 * models touch, as Config::toArray(listtags()) gives them.
 *
 *     php firewall_refs.php > firewall_refs.json
 */

require_once 'config.inc';
require_once '/usr/local/opnsense/mvc/script/load_phalcon.php';

use OPNsense\Core\Config;
use OPNsense\Firewall\Alias;
use OPNsense\Firewall\Category;
use OPNsense\Firewall\Group;

/* An ordered PHP array as a list of [key, value], so the order survives json_encode. */
function pairs($array)
{
    $result = [];
    foreach ($array as $key => $value) {
        $result[] = [(string)$key, $value];
    }
    return $result;
}

/* The sections a rename may change. */
function sections()
{
    $config = Config::getInstance()->toArray(listtags());
    return [
        'filter' => $config['filter'] ?? null,
        'nat' => $config['nat'] ?? null,
        'ifgroups' => $config['ifgroups'] ?? null,
        'Filter' => $config['OPNsense']['Firewall']['Filter'] ?? null,
        'Alias' => $config['OPNsense']['Firewall']['Alias'] ?? null,
    ];
}

$result = ['alias_where_used' => [], 'category_is_used' => [], 'group_where_used' => []];
/* whereUsed() takes any name: a group in an outbound target, and GeoIP and URL table content */
foreach (['lab_hosts', 'lab_ports', 'lab_nets', 'lab_nested', 'lab_group', 'NZ',
          'https://192.0.2.1/table.txt', 'nope'] as $name) {
    $result['alias_where_used'][] = [$name, pairs((new Alias())->whereUsed($name))];
}
foreach (['lab_cat', 'nope'] as $name) {
    $result['category_is_used'][] = [$name, (new Category())->isUsed($name)];
}
foreach (['lab_group', 'lan', 'nope'] as $name) {
    $result['group_where_used'][] = [$name, pairs((new Group())->whereUsed($name))];
}

$renames = [
    'alias' => ['lab_hosts', 'lab_renamed'],
    'category' => ['lab_cat', 'lab_renamed_cat'],
    'group' => ['lab_group', 'lab_renamed_grp'],
];
foreach ($renames as $kind => [$old, $new]) {
    Config::getInstance()->forceReload();
    if ($kind == 'alias') {
        /* as setItem() does: refactor(), then the alias's own name from the post */
        $model = new Alias();
        $model->refactor($old, $new);
        /* not getByName(): that would cache the old names Util then checks against */
        foreach ($model->aliases->alias->iterateItems() as $node) {
            if ((string)$node->name == $old) {
                $node->name = $new;
            }
        }
        $model->serializeToConfig();
        $changed = null;
    } elseif ($kind == 'category') {
        $changed = (new Category())->refactor($old, $new);
    } else {
        $changed = (new Group())->refactor($old, $new);
    }
    $result["{$kind}_refactor"] = ['changed' => $changed, 'sections' => sections()];
}

echo json_encode($result, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES) . "\n";

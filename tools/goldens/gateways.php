<?php

/*
 * On the throwaway VM: Gateways::gatewaysIndexedByName() over a fixture (interfaces, the
 * MVC gateways and /tmp router files; crates/ferrowall-model/testdata/routing/fixture.json),
 * recorded in crates/ferrowall-model/testdata/goldens/gateways.php.json. The
 * fixture replaces the config's sections in memory only; nothing is saved, and the router
 * files are removed after.
 *   php gateways.php fixture.json > gateways.php.json
 */

require_once 'config.inc';

use OPNsense\Core\Config;

$fixture = json_decode(file_get_contents($argv[1]), true);
$cfg = Config::getInstance()->object();

function replace(SimpleXMLElement $parent, string $name, string $xml)
{
    $old = $parent->$name;
    $target = dom_import_simplexml($parent);
    $fresh = $target->ownerDocument->importNode(dom_import_simplexml(simplexml_load_string($xml)), true);
    if ($old !== null && count($old) > 0) {
        $target->replaceChild($fresh, dom_import_simplexml($old[0]));
    } else {
        $target->appendChild($fresh);
    }
}

replace($cfg, 'interfaces', $fixture['interfaces']);
replace($cfg->OPNsense, 'Gateways', $fixture['gateways']);
foreach ($fixture['routers'] as $file => $content) {
    file_put_contents("/tmp/{$file}", $content . "\n");
}
$out = [];
try {
    foreach ([[false, false, false], [true, false, false], [false, false, true], [true, true, true]] as $flags) {
        $gateways = new \OPNsense\Routing\Gateways();
        $out[] = ['flags' => $flags, 'result' => $gateways->gatewaysIndexedByName(...$flags)];
    }
} finally {
    foreach (array_keys($fixture['routers']) as $file) {
        @unlink("/tmp/{$file}");
    }
}
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES) . "\n";

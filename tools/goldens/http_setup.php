<?php

/*
 * Prepares the throwaway VM for http.sh: a user `limited` (password from argv[1]) holding
 * only argv[2]'s privilege, and an API key for root and for `limited`, made with
 * OPNsense's own User model and saved to config.xml. Prints the keys as JSON. Run on the
 * throwaway VM only; `scratch.sh reset` undoes it.
 */

require_once '/usr/local/opnsense/mvc/script/load_phalcon.php';

use OPNsense\Core\Config;

$users = new OPNsense\Auth\User();
$limited = null;
foreach ($users->user->iterateItems() as $node) {
    if ((string)$node->name == 'limited') {
        $limited = $node;
    }
}
if ($limited === null) {
    $limited = $users->user->Add();
    $limited->name = 'limited';
    $limited->scope = 'user';
}
$limited->password = $users->generatePasswordHash($argv[1]);
$limited->priv = $argv[2];
$keys = [];
foreach ($users->user->iterateItems() as $node) {
    if (in_array((string)$node->name, ['root', 'limited'])) {
        $keys[(string)$node->name] = $node->apikeys->add();
    }
}
$users->serializeToConfig(false, true);
Config::getInstance()->save();
echo json_encode($keys), "\n";

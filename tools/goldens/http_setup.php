<?php

/*
 * Prepares the throwaway VM for http.sh: a user `limited` (password from argv[1]) holding
 * only argv[2]'s privilege, a user `readonly` (the same password, page-all and
 * user-config-readonly), a user `deutsch` (the same password, argv[2]'s privilege and cron's,
 * with German as their own language), and an API key for root and for `limited`, made with
 * OPNsense's own User model and saved to config.xml. Prints the keys as JSON. Run on the
 * throwaway VM only; `scratch.sh reset` undoes it.
 */

require_once '/usr/local/opnsense/mvc/script/load_phalcon.php';

use OPNsense\Core\Config;

$users = new OPNsense\Auth\User();
function user($users, $name, $password, $priv, $language = '')
{
    $found = null;
    foreach ($users->user->iterateItems() as $node) {
        if ((string)$node->name == $name) {
            $found = $node;
        }
    }
    if ($found === null) {
        $found = $users->user->Add();
        $found->name = $name;
        $found->scope = 'user';
    }
    $found->password = $users->generatePasswordHash($password);
    $found->priv = $priv;
    $found->language = $language;
}
user($users, 'limited', $argv[1], $argv[2]);
user($users, 'readonly', $argv[1], 'page-all,user-config-readonly');
user($users, 'deutsch', $argv[1], "{$argv[2]},page-system-cron", 'de_DE');
$keys = [];
foreach ($users->user->iterateItems() as $node) {
    if (in_array((string)$node->name, ['root', 'limited'])) {
        $keys[(string)$node->name] = $node->apikeys->add();
    }
}
$users->serializeToConfig(false, true);
Config::getInstance()->save();
echo json_encode($keys), "\n";

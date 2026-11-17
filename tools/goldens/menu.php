<?php

/*
 * Records OPNsense's menu API for crates/ferrowall-api: Core\Api\MenuController's
 * treeAction() and searchAction() as each case's user, on the lab config and on one with an
 * interface group, an extra and a wireless interface, and legacy filter and outbound NAT
 * rules (for the Interfaces and Firewall Menu.php collectors). Users and config changes are
 * made in memory; nothing is saved. Run on the throwaway VM only:
 *
 *     php menu.php menu.cases.json
 */

require_once '/usr/local/opnsense/mvc/script/load_phalcon.php';

use OPNsense\Core\Config;

class GoldenMenu extends \OPNsense\Core\Api\MenuController
{
    public $golden_user = '';

    public function getUserName()
    {
        return $this->golden_user;
    }
}

$cases = json_decode(file_get_contents($argv[1]), true);
$root = Config::getInstance()->object();
$system = $root->system;
foreach ($cases['users'] as $index => $user) {
    $node = $system->addChild('user');
    $node->addChild('name', $user['name']);
    $node->addChild('uid', (string)(4100 + $index));
    $node->addChild('scope', 'user');
    $node->addChild('priv', $user['priv']);
}

function record($cases)
{
    $result = [];
    foreach ($cases['calls'] as $call) {
        $controller = new GoldenMenu();
        $controller->request = new \OPNsense\Mvc\Request();
        $controller->golden_user = $call['user'];
        $_SERVER['REMOTE_ADDR'] = '127.0.0.1';
        $_SESSION = [];
        $_REQUEST = $call['query'];
        $_GET = $call['query'];
        $answer = $call['action'] == 'tree' ? $controller->treeAction() : $controller->searchAction();
        $result[] = json_encode($answer);
    }
    return $result;
}

$recorded = ['www' => [], 'lab' => record($cases)];
foreach (['firewall_rules.php', 'firewall_nat_out.php'] as $page) {
    $recorded['www'][$page] = file_exists("/usr/local/www/$page");
}

/* The collectors' inputs: a group of two interfaces, one more, a virtual and a wireless one,
   a legacy filter rule and a legacy outbound NAT rule. */
$extra = $root->interfaces->addChild('opt9');
$extra->addChild('descr', 'Extra');
$extra->addChild('if', 'vtnet9');
$extra->addChild('enable', '1');
$virtual = $root->interfaces->addChild('opt10');
$virtual->addChild('descr', 'Virtual');
$virtual->addChild('if', 'gif0');
$virtual->addChild('virtual', '1');
$virtual->addChild('enable', '1');
$wireless = $root->interfaces->addChild('opt11');
$wireless->addChild('if', 'wlan0');
$wireless->addChild('wireless');
if (!isset($root->ifgroups)) {
    $root->addChild('ifgroups');
}
$group = $root->ifgroups->addChild('ifgroupentry');
$group->addChild('ifname', 'grp1');
$group->addChild('members', 'lan opt9');
$group->addChild('sequence', '5');
$root->filter->addChild('rule')->addChild('descr', 'legacy');
if (!isset($root->nat->outbound)) {
    $root->nat->addChild('outbound');
}
$root->nat->outbound->addChild('rule')->addChild('descr', 'legacy');
$recorded['collectors'] = record($cases);

echo json_encode($recorded, JSON_UNESCAPED_SLASHES | JSON_PRETTY_PRINT), "\n";

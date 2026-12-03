<?php

/*
 * Records OPNsense's ACL for crates/ferrowall-api: isPageAccessible() for test users over
 * URIs built from every installed ACL pattern (from each remote address, for the groups that
 * limit source networks), hasPrivilege() from each remote address and from none,
 * getLandingPage() and urlMatch(). Users and groups
 * are added to the config in memory; nothing is saved. Run on the throwaway VM only:
 *
 *     php acl.php acl.cases.json
 */

require_once '/usr/local/opnsense/mvc/script/load_phalcon.php';

use OPNsense\Core\ACL;
use OPNsense\Core\Config;

$cases = json_decode(file_get_contents($argv[1]), true);
$system = Config::getInstance()->object()->system;
$uids = [];
foreach ($cases['users'] as $index => $user) {
    $node = $system->addChild('user');
    $node->addChild('name', $user['name']);
    $uid = (string)(4000 + $index);
    $uids[$user['name']] = $uid;
    $node->addChild('uid', $uid);
    $node->addChild('scope', 'user');
    $node->addChild('priv', $user['priv']);
    if (!empty($user['landing_page'])) {
        $node->addChild('landing_page', $user['landing_page']);
    }
}
foreach ($cases['groups'] as $index => $group) {
    $node = $system->addChild('group');
    $node->addChild('name', $group['name']);
    $node->addChild('gid', (string)(5000 + $index));
    $node->addChild('priv', $group['priv']);
    $node->addChild('source_networks', $group['source_networks']);
    $members = [];
    foreach ($cases['users'] as $user) {
        if (($user['group'] ?? '') == $group['name']) {
            $members[] = $uids[$user['name']];
        }
    }
    $node->addChild('member', implode(',', $members));
}
foreach ($system->group as $group) {
    foreach ($cases['users'] as $user) {
        if (($user['group'] ?? '') == (string)$group->name && (string)$group->name == 'admins') {
            $group->member = (string)$group->member . ',' . $uids[$user['name']];
        }
    }
}

$acl = new ACL();
$access = [];
$landing = [];
$privileges = [];
foreach ($cases['users'] as $user) {
    $_SESSION = !empty($user['should_change_password']) ? ['user_shouldChangePassword' => true] : [];
    foreach ($cases['remotes'] as $remote) {
        $_SERVER['REMOTE_ADDR'] = $remote;
        $bits = '';
        foreach ($cases['uris'] as $uri) {
            $bits .= $acl->isPageAccessible($user['name'], $uri) ? '1' : '0';
        }
        $access[$user['name']][$remote] = $bits;
        $landing[$user['name']][$remote] = $acl->getLandingPage($user['name']);
        foreach ($cases['privileges'] as $privilege) {
            $privileges[$user['name']][$remote][$privilege] = $acl->hasPrivilege($user['name'], $privilege);
        }
    }
    /* without a client address, as the command line asks */
    unset($_SERVER['REMOTE_ADDR']);
    foreach ($cases['privileges'] as $privilege) {
        $privileges[$user['name']]['none'][$privilege] = $acl->hasPrivilege($user['name'], $privilege);
    }
}
$_SESSION = [];
$match = [];
foreach ($cases['url_match'] as [$mask, $url]) {
    $match[] = $acl->urlMatch($url, $mask);
}
echo json_encode(
    ['access' => $access, 'landing' => $landing, 'privileges' => $privileges, 'url_match' => $match],
    JSON_UNESCAPED_SLASHES | JSON_PRETTY_PRINT
), "\n";

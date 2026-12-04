<?php

/*
 * On the throwaway VM only: the lab servers in its config (tools/lab/lab.sh's LDAP and
 * RADIUS, reached at 10.0.2.2, and a TOTP server), with a TOTP user (tess), so the area's
 * parity runs with every server type configured. The local database stays first in the
 * order: RADIUS MS-CHAPv2 crashes PHP on 26.7 (php85-pecl-mcrypt), and the parity users are
 * local.
 *   (cd /usr/local/etc/inc && php vm-fixture.php)
 */

require_once 'config.inc';
require_once 'auth.inc';

use OPNsense\Core\Config;

$config = Config::getInstance()->object();
$add = function ($fields) use ($config) {
    $server = $config->system->addChild('authserver');
    foreach ($fields as $name => $value) {
        $server->addChild($name, $value);
    }
};
$add(['refid' => 'labldap', 'type' => 'ldap', 'name' => 'Lab LDAP', 'host' => '10.0.2.2',
    'ldap_port' => '10389', 'ldap_urltype' => 'TCP - Standard', 'ldap_protver' => '3',
    'ldap_scope' => 'subtree', 'ldap_basedn' => 'dc=lab,dc=internal',
    'ldap_authcn' => 'ou=people,dc=lab,dc=internal', 'ldap_attr_user' => 'uid',
    'ldap_binddn' => 'cn=admin,dc=lab,dc=internal', 'ldap_bindpw' => 'labadmin',
    'ldap_read_properties' => '1', 'ldap_sync_memberof' => '1',
    'ldap_sync_memberof_groups' => 'admins', 'ldap_sync_create_local_users' => '1']);
$add(['refid' => 'labradius', 'type' => 'radius', 'name' => 'Lab RADIUS', 'host' => '10.0.2.2',
    'radius_auth_port' => '11812', 'radius_secret' => 'labsecret', 'radius_protocol' => 'MSCHAPv2',
    'radius_timeout' => '3', 'sync_memberof' => '1', 'sync_memberof_groups' => 'admins',
    'sync_create_local_users' => '1']);
$add(['refid' => 'labtotp', 'type' => 'totp', 'name' => 'Lab TOTP']);
$user = $config->system->addChild('user');
// a uuid of its own, as the User model gives one: without it each read makes one up
$user->addAttribute('uuid', '6b100000-0000-4000-8000-00000000e551');
$user->addChild('name', 'tess');
$user->addChild('uid', '2100');
$user->addChild('scope', 'user');
$user->addChild('password', password_hash('tesspass', PASSWORD_BCRYPT, ['cost' => 11]));
$user->addChild('otp_seed', 'GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ');
foreach ($config->system->group as $group) {
    if ((string)$group->name == 'admins') {
        $group->member = trim((string)$group->member . ',2100', ',');
    }
}
$config->system->webgui->authmode = 'Local Database,Lab LDAP,Lab RADIUS,Lab TOTP';
Config::getInstance()->save();
echo "lab fixture saved\n";

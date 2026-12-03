<?php

/*
 * On the throwaway VM, with the OpenVPN lab (tools/goldens/openvpn_seed.sh lab): the OpenVPN
 * helper's steps through configd, each input a 0600 file as ferrowall writes it.
 */

require_once 'config.inc';
require_once '/usr/local/opnsense/mvc/script/load_phalcon.php';

use OPNsense\OpenVPN\OpenVPN;

function step($name, $input)
{
    $path = tempnam('/tmp', 'ferrowall-openvpn-');
    chmod($path, 0600);
    file_put_contents($path, json_encode($input));
    $answer = shell_exec('configctl ferrowall openvpn ' . escapeshellarg($name) . ' ' . escapeshellarg($path));
    unlink($path);
    return json_decode($answer, true);
}

function check($ok, $what)
{
    if (!$ok) {
        echo "openvpn helper: {$what} failed\n";
        exit(1);
    }
}

$certs = step('certificates', ['server' => '6b10000000e01', 'client' => '6b10000000e02']);
check($certs['server']['is_server'] === true, 'server is_server');
check(strpos($certs['server']['name'], 'CN=vpn.lab.internal') !== false, 'server name');
check(strpos($certs['server']['ca_chain'], 'BEGIN CERTIFICATE') !== false, 'CA chain');
check($certs['client']['cn'] === 'lab_ovpn_user', 'client CN');
check(strpos($certs['client']['prv'], 'PRIVATE KEY') !== false, 'client key');
/* 26.7.10: the client's CA and type, for the export's "belongs to the server CA" check */
check($certs['client']['caref'] === '6b10000000c01', 'client CA');
check($certs['client']['cert_type'] === 'usr_cert', 'client type');
$other = step('certificates', ['client' => '6b10000000e03']);
check($other['client']['caref'] === '6b10000000c02', 'other CA');
$none = step('certificates', ['server' => 'nope', 'client' => 'nope']);
check($none['server'] === false && $none['client'] === false, 'unknown certificates');
$nothing = step('certificates', ['server' => '', 'client' => null]);
check($nothing['server'] === null && $nothing['client'] === null, 'nothing asked');

$uuid = null;
foreach ((new OpenVPN())->Instances->Instance->iterateItems() as $key => $node) {
    if ((string)$node->description == 'lab_server') {
        $uuid = $key;
    }
}
$config = (new OpenVPN())->getInstanceById($uuid);
$config['server_ca_chain'] = $certs['server']['ca_chain'];
$config['server_cert_is_srv'] = true;
$config['server_subject_name'] = $certs['server']['name'];
$config['client_cn'] = $certs['client']['cn'];
$config['client_crt'] = $certs['client']['crt'];
$config['client_prv'] = $certs['client']['prv'];
$config['hostname'] = 'vpn.lab.internal';
foreach (['PlainOpenVPN' => 'text/ovpn', 'ArchiveOpenVPN' => 'application/zip', 'ViscosityVisz' => 'application/gzip'] as $template => $type) {
    $config['template'] = $template;
    $config['p12_password'] = 'lab-only-p12';
    $file = step('export', ['config' => $config]);
    check(!empty($file['filename']) && !empty($file['content']), "{$template} export");
    if ($template == 'PlainOpenVPN') {
        $text = base64_decode($file['content']);
        check(strpos($text, 'remote vpn.lab.internal 1195 udp') !== false, 'plain remote');
        check(strpos($text, '<key>') !== false && strpos($text, '<tls-crypt>') !== false, 'plain inline files');
        check($file['filetype'] == $type, 'plain type');
    } else {
        // Archive is a zip, Viscosity a gzip'd tar.
        $magic = $template == 'ArchiveOpenVPN' ? 'PK' : "\x1f\x8b";
        check(substr(base64_decode($file['content']), 0, 2) == $magic, "{$template} archive");
        check($file['filetype'] == $type, "{$template} type");
    }
}
$config['template'] = 'NoSuchProvider';
check(step('export', ['config' => $config]) === [], 'unknown provider');
echo "openvpn helper: ok\n";

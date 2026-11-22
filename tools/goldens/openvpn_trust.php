<?php

/*
 * Records, on the throwaway VM with the OpenVPN lab in place (openvpn_seed.sh lab) and the
 * port's helpers installed (port/test/configure.sh), what ferrowall's helpers answer there
 * through configd, for the API tests' fake configd:
 *
 *     php openvpn_trust.php > out.json
 *         `parsed`: the Trust helper's `parse` of each <ca> and <cert> certificate, by PEM;
 *         `certificates`: the OpenVPN helper's `certificates` for the pairs Client Export's
 *         recordings ask, by "<server>|<client>" (client "null" for none).
 *
 * Every private key is written as "<private key>": nothing secret leaves the VM.
 */

require_once 'config.inc';

use OPNsense\Core\Config;

function helper($helper, $step, $input)
{
    $path = tempnam('/tmp', 'golden-openvpn-');
    chmod($path, 0600);
    file_put_contents($path, json_encode($input));
    $answer = shell_exec('configctl ferrowall ' . escapeshellarg($helper) . ' ' . escapeshellarg($step) . ' ' . escapeshellarg($path));
    unlink($path);
    return json_decode($answer, true);
}

$pems = [];
foreach (['ca', 'cert'] as $tag) {
    foreach (Config::getInstance()->object()->$tag as $item) {
        $pems[] = base64_decode((string)$item->crt);
    }
}
$answer = helper('trust', 'parse', ['x509' => $pems]);
$parsed = [];
foreach ($pems as $index => $pem) {
    $parsed[$pem] = $answer['x509'][$index];
}

$certificates = [];
foreach ([
    ['6b10000000e01', '6b10000000e02'],
    ['6b10000000e01', '6b10000000e03'],
    ['6b10000000e01', '6b10000000e01'],
    ['6b10000000e01', 'nope'],
    ['6b10000000e01', null],
] as [$server, $client]) {
    $found = helper('openvpn', 'certificates', ['server' => $server, 'client' => $client]);
    if (is_array($found['client'] ?? null) && $found['client']['prv'] !== null) {
        $found['client']['prv'] = '<private key>';
    }
    $certificates[$server . '|' . ($client ?? 'null')] = $found;
}
echo json_encode(['parsed' => $parsed, 'certificates' => $certificates], JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES) . "\n";

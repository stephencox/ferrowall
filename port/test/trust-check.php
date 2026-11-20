<?php

/*
 * On the throwaway VM, from configure.sh: every step of the Trust helper through configd
 * with a lab CA made for the check. Inputs go in a 0700 directory, as ferrowall writes them;
 * the CA is in the config only while sign and reissue run, then removed.
 */

require_once 'config.inc';

use OPNsense\Core\Config;

$dir = '/tmp/ferrowall-trust-check';
@mkdir($dir, 0700);

function step($step, $input)
{
    global $dir;
    $path = "{$dir}/{$step}.json";
    file_put_contents($path, json_encode($input));
    chmod($path, 0600);
    $answer = shell_exec('/usr/local/sbin/configctl ferrowall trust ' . escapeshellarg($step) . ' ' . escapeshellarg($path));
    unlink($path);
    $result = json_decode($answer ?? '', true);
    if ($result === null && trim($answer ?? '') !== 'null') {
        echo "{$step}: not JSON: {$answer}\n";
        exit(1);
    }
    return $result;
}

function check($ok, $what)
{
    if (!$ok) {
        echo "trust helper: {$what} failed\n";
        exit(1);
    }
}

$dn = ['commonName' => 'ferrowall lab CA', 'countryName' => 'NL', 'organizationName' => 'ferrowall'];
$ca = step('create', ['key_type' => '2048', 'lifetime' => '30', 'dn' => $dn, 'digest' => 'sha256',
    'caref' => '', 'x509_extensions' => 'v3_ca', 'extns' => []]);
check(!empty($ca['crt']) && !empty($ca['prv']), 'create (CA)');

$parsed = step('parse', ['x509' => [$ca['crt']]]);
check(($parsed['x509'][0]['parsed']['commonname'] ?? '') === 'ferrowall lab CA'
    && ($parsed['x509'][0]['subject']['CN'] ?? '') === 'ferrowall lab CA', 'parse');
$keys = step('parse', ['key' => [$ca['prv'], 'not a key']])['key'] ?? [];
check($keys === [true, false], 'parse (keys)');
$pairs = step('parse', ['pair' => [[$ca['crt'], $ca['prv']], [$ca['crt'], 'not a key']]])['pair'] ?? [];
check($pairs === [true, false], 'parse (pairs)');
check(strpos(step('dump', ['x509' => $ca['crt']])['stdout'] ?? '', 'Certificate:') !== false, 'dump');
check(is_array(step('verify', ['cert' => $ca['crt']])), 'verify');

$csr = step('create', ['key_type' => 'prime256v1', 'lifetime' => '30', 'dn' => ['commonName' => 'lab host'],
    'digest' => 'sha256', 'caref' => false, 'x509_extensions' => 'usr_cert', 'extns' => []]);
check(!empty($csr['csr']) && !empty($csr['prv']), 'create (CSR)');
check(($step = step('parse', ['csr' => [$csr['csr']]])) && ($step['csr'][0]['commonname'] ?? '') === 'lab host', 'parse (CSR)');

/* sign and reissue need the CA in the config, as Store reads it there. */
$refid = '6b1000000ffff';
$config = Config::getInstance();
$node = $config->object()->addChild('ca');
$node->refid = $refid;
$node->descr = 'ferrowall lab CA';
$node->crt = base64_encode($ca['crt']);
$node->prv = base64_encode($ca['prv']);
$node->serial = '0';
$config->save();
try {
    $signed = step('sign', ['key_type' => 'prime256v1', 'lifetime' => '30', 'csr' => $csr['csr'],
        'digest' => 'sha256', 'caref' => $refid, 'x509_extensions' => 'usr_cert', 'extns' => []]);
    check(!empty($signed['crt']) && $signed['serial'] === '1', 'sign');
    $again = step('reissue', ['key_type' => 'prime256v1', 'lifetime' => '30', 'dn' => ['commonName' => 'lab host'],
        'prv' => $csr['prv'], 'digest' => 'sha256', 'caref' => $refid, 'x509_extensions' => 'usr_cert', 'extns' => []]);
    check(!empty($again['crt']), 'reissue');
    $p12 = step('pkcs12', ['certificate' => $signed['crt'], 'private_key' => $csr['prv'],
        'friendly_name' => 'lab host', 'passphrase' => 'lab-only', 'caref' => $refid]);
    check(!empty($p12['payload']) && base64_decode($p12['payload'], true) !== false, 'pkcs12');
    $crl = step('crl', ['crlmethod' => 'internal', 'ca_crt' => $ca['crt'], 'ca_prv' => $ca['prv'],
        'revoked' => [['crt' => $signed['crt'], 'reason' => '1']], 'serial' => '1', 'lifetime' => '30']);
    check(!empty($crl['text']), 'crl');
    $dumped = step('dump', ['crl' => base64_decode($crl['text'])])['stdout'] ?? '';
    $serial = strtoupper(ltrim(openssl_x509_parse($signed['crt'])['serialNumberHex'], '0'));
    check(strpos(strtoupper($dumped), $serial) !== false && strpos($dumped, 'Key Compromise') !== false, 'crl (revoked serial)');
    $bad = step('crl', ['crlmethod' => 'existing', 'text' => 'not a crl']);
    check(isset($bad['validations']['crl.text']), 'crl (existing)');
    $index = step('ocsp', ['certs' => [['refid' => 'r1', 'crt' => $signed['crt']]], 'revoked' => ['r1' => '1700000000']]);
    check(strpos($index['payload'] ?? '', "R\t") === 0, 'ocsp');
} finally {
    $config = Config::getInstance();
    $config->forceReload();
    foreach ($config->object()->ca as $found) {
        if ((string)$found->refid === $refid) {
            $dom = dom_import_simplexml($found);
            $dom->parentNode->removeChild($dom);
            break;
        }
    }
    $config->save();
}
@rmdir($dir);
echo "trust helper: ok\n";

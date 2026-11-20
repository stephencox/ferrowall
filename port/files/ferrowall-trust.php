#!/usr/local/bin/php
<?php

/*
 * ferrowall's Trust helper: OPNsense\Trust\Store's key, certificate and PKCS#12 work for
 * ferrowall, which stores the results in config.xml itself. Each step reads its input JSON
 * from the file named by its one argument (written 0600 by ferrowall, removed by ferrowall
 * after the call) and prints its result as JSON; nothing secret is ever an argument.
 *
 *   ferrowall-trust.php <step> <input.json>
 *
 * Steps:
 *   create   Store::createCert()   {key_type, lifetime, dn, digest, caref, x509_extensions, extns}
 *   sign     Store::signCert()     {key_type, lifetime, csr, digest, caref, x509_extensions, extns}
 *   reissue  Store::reIssueCert()  {key_type, lifetime, dn, prv, digest, caref, x509_extensions, extns}
 *   verify   Store::verify()       {cert}
 *   parse    Store::parseX509() / parseCSR()   {x509: [pem...], csr: [pem...]}: each x509 as
 *            {parsed, subject, issuer} (openssl_x509_parse()'s raw subject and issuer), or false;
 *            {key: [pem...]} answers whether each private key reads, {pair: [[crt, key]...]}
 *            whether each key belongs to its certificate
 *   dump     Store::dumpX509() / dumpCSR() / dumpCRL()   {x509|csr|crl: pem}
 *   pkcs12   Store::getPKCS12()    {certificate, private_key, friendly_name, passphrase, caref}
 *
 * A step that signs with a CA (caref) also answers that CA's serial after signing, which
 * Store keeps in its own copy of the config: ferrowall writes it back.
 */

require_once 'config.inc';

use OPNsense\Core\Config;
use OPNsense\Trust\Store;

function fail($message)
{
    echo json_encode(['error' => $message]) . "\n";
    exit(1);
}

/* The CA's serial as Store left it in this process's config, for the caller to keep. */
function serial_of($caref)
{
    if (empty($caref)) {
        return null;
    }
    foreach (Config::getInstance()->object()->ca as $ca) {
        if ((string)$ca->refid === (string)$caref) {
            return (string)$ca->serial;
        }
    }
    return null;
}

$step = $argv[1] ?? '';
$path = $argv[2] ?? '';
if (!is_file($path)) {
    fail("no input for {$step}");
}
$input = json_decode(file_get_contents($path), true);
if (!is_array($input)) {
    fail("input for {$step} is not JSON");
}
$get = function ($name, $default = null) use ($input) {
    return array_key_exists($name, $input) ? $input[$name] : $default;
};

switch ($step) {
    case 'create':
        $caref = $get('caref');
        $result = Store::createCert(
            $get('key_type'),
            $get('lifetime'),
            $get('dn', []),
            $get('digest'),
            $caref === false ? false : (empty($caref) ? null : $caref),
            $get('x509_extensions', 'usr_cert'),
            $get('extns', [])
        );
        $result['serial'] = serial_of($caref);
        break;
    case 'sign':
        $result = Store::signCert(
            $get('key_type'),
            $get('lifetime'),
            $get('csr'),
            $get('digest'),
            $get('caref'),
            $get('x509_extensions', 'usr_cert'),
            $get('extns', [])
        );
        $result['serial'] = serial_of($get('caref'));
        break;
    case 'reissue':
        $result = Store::reIssueCert(
            $get('key_type'),
            $get('lifetime'),
            $get('dn', []),
            $get('prv'),
            $get('digest'),
            $get('caref'),
            $get('x509_extensions', 'usr_cert'),
            $get('extns', [])
        );
        $result['serial'] = serial_of($get('caref'));
        break;
    case 'verify':
        $result = Store::verify($get('cert'));
        break;
    case 'parse':
        /* Store's flattened fields, and the raw subject and issuer the import's issuer
         * matching compares (openssl_x509_parse()). */
        $result = ['x509' => [], 'csr' => []];
        foreach ($get('x509', []) as $pem) {
            $parsed = Store::parseX509($pem);
            $raw = @openssl_x509_parse($pem);
            $result['x509'][] = $parsed === false || $raw === false ? false : [
                'parsed' => $parsed,
                'subject' => $raw['subject'] ?? [],
                'issuer' => $raw['issuer'] ?? [],
            ];
        }
        foreach ($get('csr', []) as $pem) {
            $result['csr'][] = Store::parseCSR($pem);
        }
        /* Whether each private key reads (the import's openssl_pkey_get_private() check). */
        $result['key'] = [];
        foreach ($get('key', []) as $pem) {
            $result['key'][] = @openssl_pkey_get_private($pem) !== false;
        }
        /* Whether each [certificate, key] pair belongs together (openssl_x509_check_private_key()). */
        $result['pair'] = [];
        foreach ($get('pair', []) as $pair) {
            $result['pair'][] = @openssl_x509_check_private_key($pair[0] ?? '', $pair[1] ?? '') !== false;
        }
        break;
    case 'dump':
        if ($get('x509') !== null) {
            $result = Store::dumpX509($get('x509'));
        } elseif ($get('csr') !== null) {
            $result = Store::dumpCSR($get('csr'));
        } elseif ($get('crl') !== null) {
            $result = Store::dumpCRL($get('crl'));
        } else {
            fail('nothing to dump');
        }
        break;
    case 'pkcs12':
        $result = Store::getPKCS12(
            $get('certificate'),
            $get('private_key'),
            $get('friendly_name'),
            $get('passphrase'),
            $get('caref')
        );
        if (isset($result['payload'])) {
            $result['payload'] = base64_encode($result['payload']);
        }
        break;
    default:
        fail("unknown step: {$step}");
}

echo json_encode($result) . "\n";
exit(0);

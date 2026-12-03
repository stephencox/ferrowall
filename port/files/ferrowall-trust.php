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
 *   crl      CrlController::setAction()'s checks and signing (phpseclib, as the controller):
 *            {crlmethod, text, ca_crt, ca_prv, revoked: [{crt, reason}], serial, lifetime},
 *            answered {validations} (the controller's msgids) or {text} (base64)
 *   ocsp     CrlController::getOcspInfoDataAction()'s index: {certs: [{refid, crt}],
 *            revoked: {refid: revoke_time}}, answered {payload}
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


/* CrlController::phpseclib_autoload(), as its initialize() registers it. */
function phpseclib_autoload($namespace, $dir)
{
    $split = '\\';
    $ns = trim($namespace, DIRECTORY_SEPARATOR . $split);
    return spl_autoload_register(
        function ($class) use ($ns, $dir, $split) {
            $prefix = $ns . $split;
            $base_dir = $dir . DIRECTORY_SEPARATOR;
            $len = strlen($prefix);
            if (strncmp($prefix, $class, $len)) {
                return;
            }
            $relative_class = substr($class, $len);
            $file = $base_dir . str_replace($split, DIRECTORY_SEPARATOR, $relative_class) . '.php';
            if (file_exists($file)) {
                require_once $file;
            }
        }
    );
}

/* CrlController::$status_codes. */
const CRL_STATUS_CODES = [
    '0' => 'unspecified',
    '1' => 'keyCompromise',
    '2' => 'cACompromise',
    '3' => 'affiliationChanged',
    '4' => 'superseded',
    '5' => 'cessationOfOperation',
    '6' => 'certificateHold',
];

/* CrlController::setAction()'s checks of the method and the CA, then its signing. */
function crl($get)
{
    phpseclib_autoload('ParagonIE\\ConstantTime', '/usr/local/share/phpseclib/paragonie');
    phpseclib_autoload('phpseclib3', '/usr/local/share/phpseclib');
    $validations = [];
    if ($get('crlmethod') == 'existing') {
        $x509 = new \phpseclib3\File\X509();
        if (empty($x509->loadCRL((string)$get('text')))) {
            $validations['crl.text'] = 'Invalid CRL provided.';
        }
        return ['validations' => $validations];
    }
    $ca_crt_str = !empty($get('ca_crt')) ? $get('ca_crt') : false;
    $ca_key_str = !empty($get('ca_prv')) ? $get('ca_prv') : false;
    $ca_cert = new \phpseclib3\File\X509();
    if (!$ca_crt_str) {
        $validations['crl.caref'] = 'Certificate does not seem to exist';
    } elseif (!$ca_key_str) {
        $validations['crl.caref'] = 'Certificate private key missing';
    } else {
        $ca_cert->loadX509($ca_crt_str);
        if (!$ca_cert->validateDate()) {
            $validations['crl.caref'] = 'Cert revocation error: CA certificate invalid: invalid date';
        } else {
            try {
                $ca_key = \phpseclib3\Crypt\PublicKeyLoader::loadPrivateKey($ca_key_str);
                if (method_exists($ca_key, 'withPadding')) {
                    $ca_key = $ca_key->withPadding(
                        \phpseclib3\Crypt\RSA::ENCRYPTION_PKCS1 | \phpseclib3\Crypt\RSA::SIGNATURE_PKCS1
                    );
                }
                $ca_cert->setPrivateKey($ca_key);
            } catch (\phpseclib3\Exception\NoKeyLoadedException $e) {
                $validations['crl.caref'] = 'Cert revocation error: Unable to load CA private key';
            }
        }
    }
    $x509_crl = new \phpseclib3\File\X509();
    if (empty($validations['crl.caref'])) {
        $x509_crl->loadCA($ca_crt_str);
        $x509_crl->loadCRL($x509_crl->saveCRL($x509_crl->signCRL($ca_cert, $x509_crl)));
        try {
            if (!$x509_crl->validateSignature(false)) {
                $validations['crl.caref'] = 'Cert revocation error: CRL signature invalid';
            }
        } catch (Exception $e) {
            $validations['crl.caref'] = 'Cert revocation error: CRL signature invalid';
        }
    }
    if (!empty($validations)) {
        return ['validations' => $validations];
    }
    foreach ($get('revoked', []) as $item) {
        $tmp = @openssl_x509_parse($item['crt'] ?? '');
        if ($tmp !== false && isset($tmp['serialNumberHex'])) {
            /* as CrlController (26.7.10): serialNumber (decimal) is unreliable for serials with
               the high bit set */
            $serial = new \phpseclib3\Math\BigInteger($tmp['serialNumberHex'], 16);
            $x509_crl->setRevokedCertificateExtension(
                (string)$serial,
                'id-ce-cRLReasons',
                CRL_STATUS_CODES[(string)$item['reason']]
            );
        }
    }
    $x509_crl->setSerialNumber((string)$get('serial'), 10);
    /* consider dates after 2050 lifetime in GeneralizedTime format (rfc5280#section-4.1.2.5) */
    $date = new \DateTimeImmutable('+' . (string)$get('lifetime') . ' days', new \DateTimeZone(@date_default_timezone_get()));
    $x509_crl->setEndDate((int)$date->format("Y") < 2050 ? $date : 'lifetime');
    $new_crl = $x509_crl->signCRL($ca_cert, $x509_crl);
    return ['text' => base64_encode($x509_crl->saveCRL($new_crl) . PHP_EOL)];
}

/* CrlController::getOcspInfoDataAction()'s index of the CA's certificates. */
function ocsp($get)
{
    $revoked = [];
    foreach ($get('revoked', []) as $refid => $time) {
        $dt = new \DateTime("@" . $time);
        $revoked[(string)$refid] = $dt->format("ymdHis") . "Z";
    }
    $result = '';
    foreach ($get('certs', []) as $cert) {
        $refid = (string)$cert['refid'];
        $x509 = openssl_x509_parse($cert['crt']);
        $rev_date = '';
        if (!empty($revoked[$refid])) {
            $status = 'R';
            $rev_date = $revoked[$refid];
        } elseif ($x509['validTo_time_t'] < time()) {
            $status = 'E';
        } else {
            $status = 'V';
        }
        $result .= sprintf(
            "%s\t%s\t%s\t%s\tunknown\t%s\n",
            $status,
            $x509['validTo'],
            $rev_date,
            $x509['serialNumberHex'],
            $x509['name']
        );
    }
    return ['payload' => $result];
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
    case 'crl':
        $result = crl($get);
        break;
    case 'ocsp':
        $result = ocsp($get);
        break;
    default:
        fail("unknown step: {$step}");
}

echo json_encode($result) . "\n";
exit(0);

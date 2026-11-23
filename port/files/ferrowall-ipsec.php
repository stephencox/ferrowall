#!/usr/local/bin/php
<?php

/*
 * ferrowall's IPsec helper: what IPsec's key pairs do with OpenSSL, on an input file (JSON,
 * 0600, written and removed by ferrowall), so no private key is ever an argument configd
 * sees or logs:
 *
 *     ferrowall-ipsec.php key <input>
 *         IPsec::parseCryptographicKey() of each of `keys` ({key, type}: public or private)
 *         in order, in this one process as performValidation() parses them in its own: each
 *         key's `size` (bits) and `fingerprint`, or `message`, the text of what it throws.
 *         OpenSSL's error queue is emptied first: PHP's message is openssl_error_string(),
 *         the oldest error queued, which in a GUI process may be left from anything before.
 *     ferrowall-ipsec.php generate <input>
 *         KeyPairsController::genKeyPairAction()'s key for `type` (rsa or ecdsa) and `size`
 *         (ferrowall has checked both): `pubkey`, `privkey` and `status` ok, or its failure.
 *
 * Every other step, and input that isn't a JSON object, fails.
 */

require_once 'config.inc';
require_once '/usr/local/opnsense/mvc/script/load_phalcon.php';

use OPNsense\IPsec\IPsec;

function fail($message)
{
    echo json_encode(['error' => $message]) . "\n";
    exit(1);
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

switch ($step) {
    case 'key':
        while (openssl_error_string() !== false) {
        }
        $model = new IPsec();
        $result = ['keys' => []];
        foreach ($input['keys'] ?? [] as $item) {
            try {
                $key = $model->parseCryptographicKey((string)($item['key'] ?? ''), (string)($item['type'] ?? ''));
                $result['keys'][] = ['size' => $key['size'], 'fingerprint' => $key['fingerprint']];
            } catch (\Exception $e) {
                $result['keys'][] = ['message' => $e->getMessage()];
            }
        }
        break;
    case 'generate':
        $type = $input['type'] ?? '';
        $size = $input['size'] ?? null;
        $attrs = [];
        if ($type == 'rsa') {
            $attrs['private_key_type'] = OPENSSL_KEYTYPE_RSA;
            $attrs['private_key_bits'] = !empty($size) ? intval($size) : 2048;
        } elseif ($type == 'ecdsa') {
            $attrs['private_key_type'] = OPENSSL_KEYTYPE_EC;
            switch ($size ?? '384') {
                case '256':
                    $attrs['curve_name'] = 'prime256v1';
                    break;
                case '384':
                    $attrs['curve_name'] = 'secp384r1';
                    break;
                case '521':
                    $attrs['curve_name'] = 'secp521r1';
                    break;
            }
        } else {
            fail("unknown key type {$type}");
        }
        $pkey = openssl_pkey_new($attrs);
        if ($pkey === false) {
            $result = ['status' => 'failed', 'message' => 'unable to generate key'];
            break;
        }
        $details = openssl_pkey_get_details($pkey);
        openssl_pkey_export($pkey, $out);
        $result = ['pubkey' => $details['key'], 'privkey' => $out, 'status' => 'ok'];
        break;
    default:
        fail("unknown step: {$step}");
}

echo json_encode($result) . "\n";
exit(0);

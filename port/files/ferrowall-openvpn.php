#!/usr/local/bin/php
<?php

/*
 * ferrowall's OpenVPN helper: what Client Export's downloadAction() does with OpenSSL and
 * the export providers, on an input file (JSON, 0600, written and removed by ferrowall), so
 * no private key or PKCS#12 password is ever an argument configd sees or logs:
 *
 *     ferrowall-openvpn.php certificates <input>
 *         Store::getCertificate() of `server` (the instance's certref) and `client` (the
 *         chosen certref, or null): for the server, is_server, name, subject and the CA
 *         chain; for the client, its CN, certificate and key when it has a subject CN, else
 *         false; null where nothing was asked.
 *     ferrowall-openvpn.php export <input>
 *         ExportFactory's provider `template` given `config` (downloadAction()'s $config):
 *         filename, filetype and the content base64; {} without such a provider; an
 *         `exception` (message, title) where the provider throws a UserException.
 *
 * Every other step, and input that isn't a JSON object, fails.
 */

require_once 'config.inc';
require_once '/usr/local/opnsense/mvc/script/load_phalcon.php';

use OPNsense\Base\UserException;
use OPNsense\OpenVPN\ExportFactory;
use OPNsense\Trust\Store;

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
$get = function ($name, $default = null) use ($input) {
    return array_key_exists($name, $input) ? $input[$name] : $default;
};

switch ($step) {
    case 'certificates':
        $result = ['server' => null, 'client' => null];
        if (!empty($get('server'))) {
            $cert = (new Store())->getCertificate($get('server'));
            $result['server'] = $cert ? [
                'is_server' => $cert['is_server'],
                'name' => $cert['name'] ?? '',
                'subject' => $cert['subject'] ?? '',
                'ca_chain' => !empty($cert['ca']) ? $cert['ca']['crt'] : null,
            ] : false;
        }
        if ($get('client') !== null) {
            $cert = (new Store())->getCertificate($get('client'));
            $result['client'] = false;
            if ($cert) {
                /* 26.7.10: the CA and type first (downloadAction() refuses a certificate of
                   another CA, or not a client one), then the CN */
                $has_cn = !empty($cert['subject']) && !empty($cert['subject']['CN']);
                $result['client'] = [
                    'caref' => $cert['caref'] ?? null,
                    'cert_type' => $cert['cert_type'] ?? null,
                    'cn' => $has_cn ? $cert['subject']['CN'] : null,
                    'crt' => $has_cn ? $cert['crt'] : null,
                    'prv' => $has_cn ? ($cert['prv'] ?? null) : null,
                ];
            }
        }
        break;
    case 'export':
        $result = [];
        $config = $get('config', []);
        $provider = (new ExportFactory())->getProvider($config['template'] ?? null);
        if ($provider !== null) {
            try {
                $provider->setConfig($config);
                $result = [
                    'filename' => $provider->getFilename(),
                    'filetype' => $provider->getFileType(),
                    'content' => base64_encode($provider->getContent()),
                ];
            } catch (UserException $e) {
                $result = ['exception' => ['message' => $e->getMessage(), 'title' => $e->getTitle()]];
            }
        }
        break;
    default:
        fail("unknown step: {$step}");
}

echo json_encode($result) . "\n";
exit(0);

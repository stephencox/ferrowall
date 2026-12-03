<?php

/*
 * Records OPNsense's password checks for crates/ferrowall-api: password_verify() over hashes
 * PHP makes itself in each format, Auth\Local and Auth\API's checks for users added to the
 * config in memory, and the hashes User::generatePasswordHash() makes. Run on the throwaway
 * VM only; nothing is saved:
 *
 *     php auth.php auth.cases.json
 *
 * Expiry dates are given as day offsets from the day of the run, so the tests can rebuild
 * them for theirs.
 */

require_once '/usr/local/opnsense/mvc/script/load_phalcon.php';

use OPNsense\Core\Config;

$cases = json_decode(file_get_contents($argv[1]), true);

function make_hash($format, $password)
{
    switch ($format) {
        case 'bcrypt10':
            return password_hash($password, PASSWORD_BCRYPT, ['cost' => 10]);
        case 'bcrypt11':
            return password_hash($password, PASSWORD_BCRYPT, ['cost' => 11]);
        case 'bcrypt2a':
            return '$2a$' . substr(password_hash($password, PASSWORD_BCRYPT, ['cost' => 10]), 4);
        case 'bcrypt2b':
            return '$2b$' . substr(password_hash($password, PASSWORD_BCRYPT, ['cost' => 10]), 4);
        case 'sha512_empty_salt':
            return crypt($password, '$6$');
        case 'sha512':
            return crypt($password, '$6$saltsaltsaltsalt$');
        case 'sha512_rounds':
            return crypt($password, '$6$rounds=10000$saltsalt$');
        case 'sha256':
            return crypt($password, '$5$saltsaltsaltsalt$');
        case 'md5':
            return crypt($password, '$1$saltsalt$');
        case 'argon2id':
            return password_hash($password, PASSWORD_ARGON2ID);
        case 'argon2i':
            return password_hash($password, PASSWORD_ARGON2I);
        case 'truncated':
            return substr(password_hash($password, PASSWORD_BCRYPT, ['cost' => 10]), 0, 40);
        case 'empty':
            return '';
        case 'plain':
            return $password;
    }
    throw new Exception("unknown format $format");
}

$verify = [];
foreach ($cases['verify'] as $case) {
    $hash = make_hash($case['format'], $case['password']);
    $results = [];
    foreach ($case['try'] as $try) {
        $results[] = password_verify($try, $hash);
    }
    $verify[] = ['format' => $case['format'], 'hash' => $hash, 'results' => $results];
}

/* Test users in the config, in memory. */
$system = Config::getInstance()->object()->system;
$users = [];
foreach ($cases['users'] as $index => $user) {
    $node = $system->addChild('user');
    $node->addChild('name', $user['name']);
    $node->addChild('uid', (string)(3000 + $index));
    $node->addChild('scope', 'user');
    $node->addChild('password', password_hash($user['password'], PASSWORD_BCRYPT, ['cost' => 10]));
    if (!empty($user['disabled'])) {
        $node->addChild('disabled', '1');
    }
    if (array_key_exists('expires_days', $user)) {
        $node->addChild('expires', date('m/d/Y', strtotime(sprintf('%+d days', $user['expires_days']))));
    } elseif (array_key_exists('expires', $user)) {
        $node->addChild('expires', $user['expires']);
    }
    if (!empty($user['apikey'])) {
        $key = $user['apikey'];
        if (!empty($user['legacy_apikey'])) {
            $item = $node->addChild('apikeys')->addChild('item');
            $item->addChild('key', $key['key']);
            $item->addChild('secret', crypt($key['secret'], '$6$'));
        } else {
            /* "stored_after": what 26.7.10 stores after the hash (|created|description) */
            $node->addChild(
                'apikeys',
                sprintf("%s|%s%s", $key['key'], crypt($key['secret'], '$6$'), $user['stored_after'] ?? '')
            );
        }
    }
    $users[] = $node;
}

$authenticate = function ($object, $user, $password) {
    $method = new ReflectionMethod($object, '_authenticate');
    $method->setAccessible(true);
    return (bool)$method->invoke($object, $user, $password);
};

$local = [];
foreach ($cases['local'] as [$user, $password]) {
    $local[] = $authenticate(new OPNsense\Auth\Local(), $user, $password);
}
$api = [];
foreach ($cases['api'] as [$key, $secret]) {
    $api[] = $authenticate(new OPNsense\Auth\API(), $key, $secret);
}
$made = [
    'default' => (new OPNsense\Auth\User())->generatePasswordHash('made-by-php'),
    'sha512' => trim(shell_exec("printf %s made-by-php | /usr/local/bin/openssl passwd -6 -stdin")),
];

echo json_encode(
    ['date' => date('Y-m-d'), 'verify' => $verify, 'local' => $local, 'api' => $api, 'made' => $made],
    JSON_UNESCAPED_SLASHES | JSON_PRETTY_PRINT
), "\n";

#!/usr/local/bin/php
<?php

/*
 * Copyright (C) 2015-2025 Deciso B.V.
 * Copyright (c) 2026 Stephen Cox
 * All rights reserved.
 *
 * Redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions are met:
 *
 * 1. Redistributions of source code must retain the above copyright notice,
 *    this list of conditions and the following disclaimer.
 *
 * 2. Redistributions in binary form must reproduce the above copyright
 *    notice, this list of conditions and the following disclaimer in the
 *    documentation and/or other materials provided with the distribution.
 *
 * THIS SOFTWARE IS PROVIDED ``AS IS'' AND ANY EXPRESS OR IMPLIED WARRANTIES,
 * INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY
 * AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE
 * AUTHOR BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY,
 * OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
 * SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
 * INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
 * CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
 * ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
 * POSSIBILITY OF SUCH DAMAGE.
 */


/*
 * The Captive Portal's vouchers for ferrowall, through OPNsense's own AuthenticationFactory
 * and its Voucher provider (the databases /conf/vouchers_<refid>.db stay PHP's: the portal
 * reads them). `<op> <input>`, the input a 0600 JSON file ferrowall wrote:
 *   providers                      the voucher servers' names
 *   groups    {provider}           listVoucherGroups()
 *   vouchers  {provider, group}    listVouchers($group)
 *   drop      {provider, group}    dropVoucherGroup($group)
 *   expired   {provider, group}    dropExpired($group): how many
 *   generate  {provider, group, count, validity, expirytime}
 *                                  generateVouchers(): the vouchers, passwords included
 *   expire    {provider, username} expireVoucher($username)
 * It prints {"provider": true, "result": …}, or {"provider": false} when the provider isn't
 * a voucher server (the controller's `$auth == null || !method_exists()`). Generated passwords appear only in
 * this answer: never an argument, a log line or a file. See PORT.md.
 */

require_once 'script/load_phalcon.php';

use OPNsense\Auth\AuthenticationFactory;

$ops = [
    'groups' => 'listVoucherGroups',
    'vouchers' => 'listVouchers',
    'drop' => 'dropVoucherGroup',
    'expired' => 'dropExpired',
    'generate' => 'generateVouchers',
    'expire' => 'expireVoucher',
];

if ($argc !== 3 || ($argv[1] !== 'providers' && !isset($ops[$argv[1]]))) {
    fwrite(STDERR, "usage: ferrowall-vouchers.php providers|" . implode('|', array_keys($ops)) . " <input>\n");
    exit(1);
}

$input = json_decode((string)@file_get_contents($argv[2]), true);
if (!is_array($input)) {
    fwrite(STDERR, "ferrowall-vouchers.php: the input is not JSON\n");
    exit(1);
}

$factory = new AuthenticationFactory();
if ($argv[1] === 'providers') {
    $result = [];
    foreach ($factory->listServers() as $name => $properties) {
        if ($properties['type'] == 'voucher') {
            $result[] = $name;
        }
    }
    echo json_encode(['provider' => true, 'result' => $result]) . "\n";
    exit(0);
}

$method = $ops[$argv[1]];
$auth = $factory->get((string)($input['provider'] ?? ''));
if ($auth == null || !method_exists($auth, $method)) {
    echo json_encode(['provider' => false]) . "\n";
    exit(0);
}

$group = (string)($input['group'] ?? '');
switch ($argv[1]) {
    case 'generate':
        $result = $auth->generateVouchers(
            $group,
            (int)($input['count'] ?? 0),
            (int)($input['validity'] ?? 0),
            (int)($input['expirytime'] ?? 0)
        );
        break;
    case 'expire':
        $result = $auth->expireVoucher((string)($input['username'] ?? ''));
        break;
    default:
        $result = $auth->$method($group);
}
echo json_encode(['provider' => true, 'result' => $result]) . "\n";

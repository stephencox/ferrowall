#!/usr/local/bin/php
<?php

/*
 * Copyright (C) 2014-2021 Franco Fichtner <franco@opnsense.org>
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
 * The part of www/services_opendns.php that reaches OpenDNS, for ferrowall, which runs the
 * rest of the page itself: `register <input>` calls opendns.inc's opendns_register() with
 * the input file's username, password and host, and prints its answer as JSON
 * ({"result": <the answer, or false>}). The password stays in the 0600 input file ferrowall
 * wrote; it is never an argument or a log line. See PORT.md.
 */

require_once 'config.inc';
require_once 'plugins.inc.d/opendns.inc';

if ($argc !== 3 || $argv[1] !== 'register') {
    fwrite(STDERR, "usage: ferrowall-opendns.php register <input>\n");
    exit(1);
}

$input = json_decode((string)@file_get_contents($argv[2]), true);
if (!is_array($input)) {
    fwrite(STDERR, "ferrowall-opendns.php: the input is not JSON\n");
    exit(1);
}

$result = opendns_register([
    'username' => (string)($input['username'] ?? ''),
    'password' => (string)($input['password'] ?? ''),
    'host' => (string)($input['host'] ?? ''),
]);

echo json_encode(['result' => $result === false ? false : (string)$result]) . "\n";

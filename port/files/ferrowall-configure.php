#!/usr/local/bin/php
<?php

/*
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
 * ferrowall's settings pages save as the stock pages do, then ask OPNsense to apply the
 * change. Most steps have a configd action or a plugin hook; these five PHP functions have
 * neither, short of rc.reload_all, which reconfigures every interface. This runs one of
 * them, by name, and nothing else (see PORT.md):
 *
 *     configctl ferrowall configure timezone
 */

require_once 'config.inc';
require_once 'util.inc';
require_once 'system.inc';
/* system_login_configure() syncs the accounts with local_sync_accounts() */
require_once 'auth.inc';

$steps = [
    'timezone' => 'system_timezone_configure',
    'hostname' => 'system_hostname_configure',
    'kernel' => 'system_kernel_configure',
    'powerd' => 'system_powerd_configure',
    'login' => 'system_login_configure',
];

$step = $argv[1] ?? '';
if (!isset($steps[$step])) {
    echo "unknown step: {$step}\n";
    exit(1);
}

$steps[$step]();
echo "OK\n";

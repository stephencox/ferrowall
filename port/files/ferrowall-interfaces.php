#!/usr/local/bin/php
<?php

/*
 * Copyright (C) 2014-2026 Deciso B.V.
 * Copyright (C) 2010 Erik Fonnesbeck
 * Copyright (C) 2008-2010 Ermal Luçi
 * Copyright (C) 2004-2008 Scott Ullrich <sullrich@gmail.com>
 * Copyright (C) 2006 Daniel S. Haischt
 * Copyright (C) 2003-2004 Manuel Kasper <mk@neon1.net>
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
 * What the stock wireless status page (status_wireless.php) does in-process that 26.7.10
 * offers no configd action for: its ifconfig calls, one at a time, by name (interfaces.php's
 * Apply and interfaces_ppps_edit.php's reconfigure are configd actions since 26.7.10):
 *
 *     configctl ferrowall interfaces list wtap0_wlan1 caps
 *     configctl ferrowall interfaces scan wtap0_wlan1
 *
 * The ifconfig lines are the page's own.
 */

require_once 'config.inc';
require_once 'util.inc';
require_once 'filter.inc';
require_once 'system.inc';
require_once 'interfaces.inc';

function refuse($message)
{
    echo "{$message}\n";
    exit(1);
}

$step = $argv[1] ?? '';
$device = $argv[2] ?? '';

switch ($step) {
    case 'list':
        /* the pages' `ifconfig ... list` reads, their output as shell_safe(..., true) has it */
        $lists = [
            'caps' => '/sbin/ifconfig %s list caps',
            'chan' => '/sbin/ifconfig -v %s list chan',
            'txpower' => '/sbin/ifconfig %s list txpower',
            'scan' => '/sbin/ifconfig %s %s %s 2>&1',
            'sta' => '/sbin/ifconfig %s %s %s 2>&1',
        ];
        $what = $argv[3] ?? '';
        if (!isset($lists[$what])) {
            refuse("unknown list: {$what}");
        }
        $args = in_array($what, ['scan', 'sta']) ? [$device, 'list', $what] : [$device];
        echo implode("\n", shell_safe($lists[$what], $args, true)) . "\n";
        break;
    case 'scan':
        /* status_wireless.php's rescan */
        mwexecf('/sbin/ifconfig %s %s', [$device, 'scan']);
        echo "OK\n";
        break;
    default:
        refuse("unknown step: {$step}");
}

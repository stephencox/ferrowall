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
 * What the stock interface pages (interfaces.php, interfaces_ppps_edit.php,
 * interfaces_wireless.php, interfaces_wireless_edit.php, status_wireless.php) do in-process
 * that 26.7 offers no configd action for: Apply's reset and configure of each changed
 * interface, a PPP link's reconfigure, and the wireless clone and ifconfig calls. ferrowall
 * saves as the pages do and runs these one step at a time, by name (see PORT.md):
 *
 *     configctl ferrowall interfaces apply
 *     configctl ferrowall interfaces ppps opt2
 *     configctl ferrowall interfaces clone wtap0_wlan1 wtap0 adhoc
 *     configctl ferrowall interfaces destroy wtap0_wlan1
 *     configctl ferrowall interfaces list wtap0_wlan1 caps
 *     configctl ferrowall interfaces scan wtap0_wlan1
 *
 * Apply is interfaces.php's own block, unchanged; the ifconfig lines are the pages' own.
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
    case 'apply':
        /* interfaces.php, `if (!empty($pconfig['apply']))`, once the subsystem is dirty */
        if (file_exists('/tmp/.interfaces.apply')) {
            $toapplylist = unserialize(file_get_contents('/tmp/.interfaces.apply'), ['allowed_classes' => false]);
            foreach ($toapplylist as $ifapply => $ifcfgo) {
                interface_reset($ifapply, $ifcfgo, isset($ifcfgo['enable']));
                interface_configure(false, $ifapply, true);
            }

            system_routing_configure(false, array_keys($toapplylist));
            filter_configure();
            configd_run('webgui restart 3', true);
        }

        clear_subsystem_dirty('interfaces');
        @unlink('/tmp/.interfaces.apply');
        echo "OK\n";
        break;
    case 'ppps':
        /* interfaces_ppps_edit.php, for each assigned interface on the saved link */
        interface_ppps_configure($device);
        echo "OK\n";
        break;
    case 'clone':
        /* interfaces_wireless_edit.php and interfaces.php's mode test: the device, or nothing */
        $parent = $argv[3] ?? '';
        /*
         * _interfaces_wlan_clone() destroys a device that is in another mode to remake it, so
         * only the radio's own clones (`<radio>_wlan<n>`) or the mode test's (`..._`) are taken.
         * The parent is the radio, or (interfaces.php's $wlcfg['if']) one of its clones.
         */
        $radio = interface_get_wireless_base($parent);
        if ($radio === '' || !preg_match('/^' . preg_quote($radio, '/') . '_wlan[0-9]+_?$/', $device)) {
            refuse("not a wireless clone of {$radio}: {$device}");
        }
        $wlcfg = ['if' => $parent];
        if (($argv[4] ?? '') !== '') {
            /* without one, _interfaces_wlan_clone() takes bss, as for an interface's config */
            $wlcfg['mode'] = $argv[4];
        }
        echo _interfaces_wlan_clone($device, $wlcfg) . "\n";
        break;
    case 'destroy':
        /* only a clone the config names, or interfaces.php's test clone of it (`<clone>_`) */
        $allowed = [];
        foreach (config_read_array('wireless', 'clone', false) as $clone) {
            if (!empty($clone['cloneif'])) {
                $allowed[] = $clone['cloneif'];
                $allowed[] = "{$clone['cloneif']}_";
            }
        }
        if (!in_array($device, $allowed, true)) {
            refuse("not a wireless clone: {$device}");
        }
        legacy_interface_destroy($device);
        echo "OK\n";
        break;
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

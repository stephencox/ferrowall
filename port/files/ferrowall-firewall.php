#!/usr/local/bin/php
<?php

/*
 * Copyright (C) 2014-2026 Deciso B.V.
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
 * What the stock firewall pages work out in-process from OPNsense's filter plugin system,
 * which 26.7 offers no configd action for. ferrowall asks for it by step (see PORT.md):
 *
 *     configctl ferrowall firewall outbound
 *         firewall_nat_out.php's automatic rules, as JSON: the interfaces whose networks are
 *         their sources (an IPv4 address and no gateway; the page shows "<descr> networks",
 *         which ferrowall translates), the default outbound networks after them, and the
 *         uplinks (an interface with a gateway, not OpenVPN), each by its description.
 *     configctl ferrowall firewall lookup <rid>
 *         firewall_rule_lookup.php: the rule set built as the page builds it, and the address
 *         its redirect for the rule with that label sends the browser to; nothing when no
 *         rule with a reference has that label.
 *
 * The blocks are the pages' own, unchanged.
 */

require_once 'config.inc';
require_once 'util.inc';
require_once 'interfaces.inc';
require_once 'filter.inc';
require_once 'system.inc';

function refuse($message)
{
    echo "{$message}\n";
    exit(1);
}

$step = $argv[1] ?? '';

switch ($step) {
    case 'outbound':
        /* firewall_nat_out.php, "when automatic or hybrid, display "auto" table" */
        $fw = filter_core_get_initialized_plugin_system();
        $intfv4 = array();
        $intfnatv4 = array();
        foreach ($fw->getInterfaceMapping() as $intf => $intfcf) {
            if (!empty($intfcf['ifconfig']['ipv4']) && empty($intfcf['gateway'])) {
                /* the page's sprintf(gettext('%s networks'), …), translated by ferrowall */
                $intfv4[] = $intfcf['descr'];
            } elseif (substr($intfcf['if'], 0, 4) != 'ovpn' && !empty($intfcf['gateway'])) {
                $intfnatv4[] = $intfcf['descr'];
            }
        }
        echo json_encode([
            'interfaces' => $intfv4,
            'networks' => filter_core_get_default_nat_outbound_networks(),
            'uplinks' => $intfnatv4,
        ]) . "\n";
        break;
    case 'lookup':
        /* firewall_rule_lookup.php, its GET with a rid */
        $rid = $argv[2] ?? '';
        $fw = filter_core_get_initialized_plugin_system();
        filter_core_bootstrap($fw);
        plugins_firewall($fw);
        filter_core_rules_user($fw);
        if (!empty($rid)) {
            foreach ($fw->iterateFilterRules() as $rule) {
                if (!empty($rule->getRef()) && $rid == $rule->getLabel()) {
                    if (strpos($rule->getRef(), '?if=') !== false) {
                        $parts = parse_url($rule->getRef());
                        parse_str($parts['query'], $query);
                        if (!empty($parts['fragment'])) {
                            echo url_safe('/%s?if=%s#%s', [$parts['path'], $query['if'], $parts['fragment']]) . "\n";
                        } elseif (!empty($query['if']) && isset($query['id'])) {
                            echo url_safe('/%s?if=%s&id=%s', [$parts['path'], $query['if'], $query['id']]) . "\n";
                        }
                    } else {
                        $base = strtok($rule->getRef(), '#');
                        $hash = url_safe('search=%s', [$rid]);
                        echo "/{$base}#{$hash}\n";
                    }
                    break;
                }
            }
        }
        break;
    default:
        refuse("unknown step: {$step}");
}

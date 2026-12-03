#!/usr/local/bin/php
<?php

/*
 * ferrowall's backup helper: what System: Configuration: Backups (www/diag_backup.php) does
 * with OPNsense's own code, for ferrowall, which keeps config.xml itself. Each step reads its
 * input JSON from the file named by its one argument (written 0600 by ferrowall, removed by
 * ferrowall after the call; a provider's settings may hold its password) and prints its
 * result as JSON; nothing secret is ever an argument.
 *
 *   ferrowall-backup.php <step> <input.json>
 *
 * Steps:
 *   providers   BackupFactory::listProviders(): each provider's name and configuration
 *               fields (name, type, label, help, value, and a dropdown's options as
 *               [value, label] pairs), in the factory's order
 *   setup       the page's "Setup/Test" for {provider, fields: {name: value}}:
 *               setConfiguration(), then backup() when enabled, then configd's cron restart:
 *               {errors, enabled, files} (files: what backup() listed, or the error it threw)
 *   rrd_export  rrd_export(): the <rrddata> section the download appends
 *   rrd_import  rrd_import(): the RRD files from config.xml's <rrddata>, as a restore does
 *   mismatch    is_interface_mismatch(false): whether config.xml's interfaces name devices
 *               this system lacks, after a restore
 */

require_once 'config.inc';
require_once 'util.inc';
require_once 'system.inc';
require_once 'rrd.inc';
require_once 'interfaces.inc';
require_once 'console.inc';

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

$factory = new OPNsense\Backup\BackupFactory();

switch ($step) {
    case 'providers':
        $result = [];
        foreach ($factory->listProviders() as $id => $provider) {
            $fields = [];
            foreach ($provider['handle']->getConfigurationFields() as $field) {
                $fields[] = [
                    'name' => $field['name'],
                    'type' => $field['type'],
                    'label' => $field['label'] ?? '',
                    'help' => $field['help'] ?? '',
                    'value' => $field['value'] ?? null,
                    /* a dropdown's choices (26.7.10), as [value, label] pairs in their order */
                    'options' => array_map(
                        fn($value, $label) => [(string)$value, (string)$label],
                        array_keys($field['options'] ?? []),
                        array_values($field['options'] ?? [])
                    ),
                ];
            }
            $result[] = ['id' => $id, 'name' => $provider['handle']->getName(), 'fields' => $fields];
        }
        break;
    case 'setup':
        $provider = $factory->getProvider($input['provider'] ?? '');
        if ($provider === null) {
            fail('no such provider');
        }
        $errors = $provider['handle']->setConfiguration($input['fields'] ?? []);
        $result = ['errors' => $errors, 'enabled' => false, 'files' => null];
        if (count($errors) == 0) {
            if ($provider['handle']->isEnabled()) {
                $result['enabled'] = true;
                try {
                    $result['files'] = $provider['handle']->backup();
                } catch (Exception $e) {
                    $result['files'] = [];
                    $result['errors'][] = $e->getMessage();
                }
            }
            configd_run('cron restart'); /* 26.7.10, for system_cron_configure() */
        }
        break;
    case 'rrd_export':
        $result = ['xml' => rrd_export()];
        break;
    case 'rrd_import':
        rrd_import();
        $result = ['imported' => true];
        break;
    case 'mismatch':
        $result = ['mismatch' => is_interface_mismatch(false)];
        break;
    default:
        fail("unknown step: {$step}");
}

echo json_encode($result) . "\n";
exit(0);

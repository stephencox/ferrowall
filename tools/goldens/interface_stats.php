<?php

/*
 * Records what Diagnostics' InterfaceController makes of configd's answers for its
 * statistics (Netstat's tabs), its interface config and its interface names, on the
 * throwaway VM only: configd's answers are captured once (argv[1], a JSON object of action
 * to answer) and a stand-in Backend gives the controller exactly those, so a test can give
 * ferrowall the same answers and compare.
 *     php interface_stats.php answers.json > interface_stats.json
 */

namespace OPNsense\Core;

/* Defined before the autoloader can load the real one: the captured answers. */
class Backend
{
    public function configdRun($event, $detach = false, $timeout = 120, $connect_timeout = 10)
    {
        $answers = json_decode(file_get_contents($GLOBALS['argv'][1]), true);
        return $answers[$event] ?? '';
    }

    public function configdpRun($event, $params = [], $detach = false, $timeout = 120, $connect_timeout = 10)
    {
        foreach ((array)$params as $param) {
            $event .= ' ' . escapeshellarg($param ?? '');
        }
        return $this->configdRun($event);
    }
}

namespace Golden;

require_once '/usr/local/opnsense/mvc/script/load_phalcon.php';

$controller = new \OPNsense\Diagnostics\Api\InterfaceController();
$outputs = [];
foreach (
    [
        'getProtocolStatistics', 'getInterfaceStatistics', 'getSocketStatistics',
        'getMemoryStatistics', 'getBpfStatistics', 'getNetisrStatistics',
        'getInterfaceConfig', 'getInterfaceNames',
    ] as $action
) {
    $outputs[$action] = json_encode($controller->{$action . 'Action'}());
}
echo json_encode(['answers' => json_decode(file_get_contents($argv[1]), true), 'outputs' => $outputs]), "\n";

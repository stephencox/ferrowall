<?php

/*
 * Records what Core's FirmwareController answers, on the throwaway VM only, for
 * crates/ferrowall-api/testdata/firmware/golden.json: each case of cases.json (argv[1]) is one
 * action call on a stand-in Backend that answers from the file's `answers` (the guest's own
 * answers after a check for updates) and then the case's own `answers`, and anything else
 * with an empty string. Nothing is sent to configd, so no action runs. A case's `plugins` is
 * set as the config's firmware plugins, in memory only. Each entry is the case, the
 * controller's answer and the events sent (a detached one as `&<event>`).
 *     php firmware.php cases.json > golden.json
 */

namespace OPNsense\Core;

/* Defined before the autoloader can load the real one. */
class Backend
{
    public static $sent = [];
    public static $answers = [];

    public function configdRun($event, $detach = false, $timeout = 120, $connect_timeout = 10)
    {
        self::$sent[] = ($detach ? '&' : '') . $event;
        return self::$answers[$event] ?? '';
    }

    public function configdpRun($event, $params = [], $detach = false, $timeout = 120, $connect_timeout = 10)
    {
        foreach ((array)$params as $param) {
            $event .= ' ' . escapeshellarg($param ?? '');
        }
        return $this->configdRun($event, $detach);
    }
}

namespace Golden;

require_once '/usr/local/opnsense/mvc/script/load_phalcon.php';

$input = json_decode(file_get_contents($argv[1]), true);
$entries = [];
foreach ($input['cases'] as $case) {
    \OPNsense\Core\Backend::$sent = [];
    \OPNsense\Core\Backend::$answers = array_merge($input['answers'], $case['answers'] ?? []);
    $config = \OPNsense\Core\Config::getInstance();
    $config->forceReload();
    if (isset($case['plugins'])) {
        $config->object()->system->firmware->plugins = $case['plugins'];
    }
    $_SERVER['REQUEST_METHOD'] = $case['method'];
    $_POST = $case['post'] ?? [];
    $_GET = $case['get'] ?? [];
    $_REQUEST = array_merge($_GET, $_POST);
    $controller = new \OPNsense\Core\Api\FirmwareController();
    $controller->request = new \OPNsense\Mvc\Request();
    $answer = $controller->{$case['action']}(...($case['args'] ?? []));
    $entries[] = ['case' => $case, 'answer' => $answer, 'sent' => \OPNsense\Core\Backend::$sent];
}
echo json_encode($entries, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES) . "\n";

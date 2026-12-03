<?php

/*
 * Records what Core's ServiceController and Diagnostics' Activity, System and Interface
 * (routes) controllers answer, on the throwaway VM only, for
 * crates/ferrowall-api/testdata/diagnostics/: each case of cases.json (argv[1]) is one action
 * call. A stand-in Backend sends configd's read-only actions on to configd and keeps each
 * answer (configd.json, which the tests' configd answers with); anything that would change
 * the box (a service started, a route deleted) is answered with an empty string and never
 * sent. Also formatUptime() over `uptimes` and date("D M j G:i:s T Y") over `dates`.
 *     php diagnostics.php cases.json > recorded.json   # {"golden": ..., "configd": ...}
 */

namespace OPNsense\Core;

/* Defined before the autoloader can load the real one. */
class Backend
{
    public static $sent = [];
    public static $answers = [];

    /* the read-only actions these controllers send */
    private const LIVE = [
        'service list', 'system diag ', 'system show ', 'firmware product', 'system openssl version',
        'system sysctl values ', 'interface routes list ', 'system sensors',
    ];

    public function configdRun($event, $detach = false, $timeout = 120, $connect_timeout = 10)
    {
        self::$sent[] = $event;
        $live = false;
        foreach (self::LIVE as $prefix) {
            $live = $live || str_starts_with($event, $prefix) || $event === trim($prefix);
        }
        if (!$live) {
            return '';
        }
        if (!isset(self::$answers[$event])) {
            $socket = stream_socket_client('unix:///var/run/configd.socket');
            fwrite($socket, $event);
            $answer = '';
            while (!str_ends_with($answer, "\0\0\0") && !feof($socket)) {
                $answer .= fread($socket, 65536);
            }
            fclose($socket);
            self::$answers[$event] = substr($answer, 0, strpos($answer, "\0\0\0") ?: null);
        }
        return self::$answers[$event];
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

$input = json_decode(file_get_contents($argv[1]), true);
$cases = [];
foreach ($input['cases'] as $case) {
    \OPNsense\Core\Backend::$sent = [];
    $_SERVER['REQUEST_METHOD'] = $case['method'];
    $_POST = $case['post'] ?? [];
    $_GET = $case['get'] ?? [];
    $_REQUEST = array_merge($_GET, $_POST);
    $controller = new $case['class']();
    $controller->request = new \OPNsense\Mvc\Request();
    $answer = $controller->{$case['action']}(...($case['args'] ?? []));
    $cases[] = ['case' => $case, 'answer' => $answer, 'sent' => \OPNsense\Core\Backend::$sent];
}
$system = new \OPNsense\Diagnostics\Api\SystemController();
$format = (new \ReflectionClass($system))->getMethod('formatUptime');
$uptimes = [];
foreach ($input['uptimes'] as $uptime) {
    $uptimes[(string)$uptime] = $format->invoke($system, $uptime);
}
$dates = [];
foreach ($input['dates'] as $time) {
    $dates[(string)$time] = date('D M j G:i:s T Y', $time);
}
echo json_encode([
    'golden' => ['cases' => $cases, 'uptimes' => $uptimes, 'dates' => $dates],
    'configd' => \OPNsense\Core\Backend::$answers,
], JSON_UNESCAPED_SLASHES) . "\n";

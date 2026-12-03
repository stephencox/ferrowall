<?php

/*
 * Records what Core's SnapshotsController does, on the throwaway VM only, for
 * crates/ferrowall-api/testdata/snapshots/golden.json: each case of cases.json (argv[1]) is
 * one action call, with a stand-in Backend answering configd's `zfs snapshot` actions from
 * the case's set of answers (the throwaway's UFS disk has no boot environments). For each
 * step: the case, the controller's answer (a UserException as its message and title, any
 * other exception or warning, which api.php's handler makes one, as `__unexpected`), the
 * configd actions it sent, and the note files
 * in /conf/snapshots afterwards (none before a sequence: a new set of answers starts with
 * the directory emptied). Nothing else on the VM is touched; the directory is removed at
 * the end.
 *     php snapshots.php cases.json > golden.json
 */

namespace OPNsense\Core;

/* Defined before the autoloader can load the real one. */
class Backend
{
    public static $answers = [];
    public static $sent = [];

    public function configdRun($event, $detach = false, $timeout = 120, $connect_timeout = 10)
    {
        self::$sent[] = $event;
        return self::$answers[$event] ?? '';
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

/* As api.php: a warning is an exception, which it answers with "Unexpected error". */
set_error_handler(function ($errno, $errmsg, $errfile, $errline) {
    if (!(error_reporting() & $errno)) {
        return false;
    }
    throw new \ErrorException($errmsg, 0, $errno, $errfile, $errline);
});

$input = json_decode(file_get_contents($argv[1]), true);
$dir = '/conf/snapshots';

function empty_notes($dir)
{
    foreach (glob($dir . '/*') ?: [] as $file) {
        unlink($file);
    }
}

function notes($dir)
{
    $found = [];
    foreach (glob($dir . '/*') ?: [] as $file) {
        $found[basename($file)] = file_get_contents($file);
    }
    ksort($found);
    return $found;
}

$result = [];
$set = null;
foreach ($input['cases'] as $case) {
    if ($case['answers'] !== $set) {
        $set = $case['answers'];
        empty_notes($dir);
    }
    \OPNsense\Core\Backend::$answers = $input['answers'][$set];
    \OPNsense\Core\Backend::$sent = [];
    $_SERVER['REQUEST_METHOD'] = $case['method'];
    $_POST = $case['post'] ?? [];
    $controller = new $case['class']();
    $controller->request = new \OPNsense\Mvc\Request();
    try {
        $answer = $controller->{$case['action']}(...($case['args'] ?? []));
    } catch (\OPNsense\Base\UserException $e) {
        /* what api.php makes an errorMessage and errorTitle of */
        $answer = ['__user' => $e->getMessage(), '__title' => $e->getTitle()];
    } catch (\Error | \Exception $e) {
        /* api.php's catch-all: 500 "Unexpected error, check log for details" */
        $answer = ['__unexpected' => true];
    }
    $result[] = [
        'case' => $case,
        'answer' => $answer,
        'sent' => \OPNsense\Core\Backend::$sent,
        'notes' => notes($dir),
    ];
}
empty_notes($dir);
@rmdir($dir);
echo json_encode($result, JSON_UNESCAPED_SLASHES) . "\n";

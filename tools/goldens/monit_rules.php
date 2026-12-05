<?php

/*
 * Records what OPNsense's own Monit model does over the Monit lab (lab.in.xml with
 * monit_lab.xml's section, installed as /conf/config.xml by record.sh):
 *
 *     php monit_rules.php facts > out.json
 *         the model's getNodes() and getNodeContent() over the lab;
 *     php monit_rules.php validate cases.json <index>
 *         one case of monit_rules.cases.json: each of its `steps` (or the case itself as
 *         its one step, or none for a case without `add`, `item` or `section`): its `set`
 *         given to the container at `section`, to a new item of the array at `add`, or to the item
 *         of the array at `item` whose field `match` has the value `value`; then
 *         performValidation() (in full with `full`). Its messages (new items' uuids written
 *         "{new}", "{new1}", ... in order), and every test's name and type after it, as
 *         performValidation() leaves them (it sets a test's type from its condition).
 *
 * One case per process: field types keep their lists in statics. Nothing is saved.
 */

require_once 'config.inc';
require_once '/usr/local/opnsense/mvc/script/load_phalcon.php';

function facts()
{
    $model = new \OPNsense\Monit\Monit();
    return ['nodes' => $model->getNodes(), 'content' => $model->getNodeContent()];
}

function apply_step($model, $step)
{
    if (!empty($step['section'])) {
        /* a container such as `general` */
        $model->getNodeByReference($step['section'])->setNodes($step['set']);
        return null;
    }
    if (!empty($step['add'])) {
        $node = $model->getNodeByReference($step['add'])->Add();
        $node->setNodes($step['set']);
        return $node->getAttribute('uuid');
    }
    if (empty($step['item'])) {
        /* a case of the lab as it loads */
        return null;
    }
    foreach ($model->getNodeByReference($step['item'])->iterateItems() as $node) {
        if ((string)$node->{$step['match']} === $step['value']) {
            $node->setNodes($step['set']);
            break;
        }
    }
    return null;
}

function validate_case($case)
{
    $model = new \OPNsense\Monit\Monit();
    $masks = [];
    foreach ($case['steps'] ?? [$case] as $step) {
        $uuid = apply_step($model, $step);
        if ($uuid !== null) {
            $masks[$uuid] = count($masks) == 0 ? '{new}' : '{new' . count($masks) . '}';
        }
    }
    $messages = [];
    foreach ($model->performValidation(!empty($case['full'])) as $message) {
        $messages[] = [strtr($message->getField(), $masks), $message->getMessage()];
    }
    $types = [];
    foreach ($model->test->iterateItems() as $test) {
        $types[] = [(string)$test->name, (string)$test->type];
    }
    return ['name' => $case['name'], 'messages' => $messages, 'types' => $types];
}

if ($argv[1] == 'facts') {
    echo json_encode(facts(), JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES) . "\n";
} else {
    $cases = json_decode(file_get_contents($argv[2]), true);
    echo json_encode(validate_case($cases[(int)$argv[3]]), JSON_UNESCAPED_SLASHES) . "\n";
}

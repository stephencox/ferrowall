<?php

/*
 * Records what OPNsense's own IDS model does over the IDS lab (lab.in.xml with ids_lab.xml's
 * sections, installed as /conf/config.xml by record.sh, the lab's rules installed):
 *
 *     php ids_rules.php facts > out.json
 *         configd's `ids list rulemetadata` and `ids list rules` answers; the model's
 *         getNodes() and getNodeContent(); the policy rules' nodes after queryRuleInfo();
 *         each of `sids`' getRuleStatus() and getRuleAction() with each default, plain and
 *         not; getFileNode() of a known and an unknown file (its uuid written "{new}");
 *     php ids_rules.php validate cases.json <index>
 *         one case of ids_rules.cases.json: its `set` given to a new item of the array at
 *         `add`, or (`model`-wide) its `set_model` to setNodes(), or the rule overrides of
 *         its `overrides` ([method, sid, value?] in order); then performValidation() (in
 *         full with `full`): its messages, new items' uuids written "{new}" and any other
 *         uuid "<uuid>" (an override's new rule), and the
 *         policy rules (sid, enabled, action) after it.
 *
 * One case per process: field types keep their lists in statics. Nothing is saved.
 */

require_once 'config.inc';
require_once '/usr/local/opnsense/mvc/script/load_phalcon.php';

use OPNsense\Core\Backend;

const SIDS = ['9000001', '9000003', '9000002', '1234567', ''];

function facts()
{
    $backend = new Backend();
    $result = [
        'list_rulemetadata' => $backend->configdRun('ids list rulemetadata'),
        'list_rules' => $backend->configdRun('ids list rules'),
    ];
    $model = new \OPNsense\IDS\IDS();
    $result['nodes'] = $model->getNodes();
    $result['content'] = $model->getNodeContent();
    $overrides = [];
    foreach (SIDS as $sid) {
        foreach (['1', '0', 'x'] as $default) {
            $overrides[] = ['status', $sid, $default, $model->getRuleStatus($sid, $default)];
        }
        foreach (['alert', 'drop', 'nope'] as $default) {
            $overrides[] = ['action', $sid, $default, $model->getRuleAction($sid, $default)];
            $overrides[] = ['action_plain', $sid, $default, $model->getRuleAction($sid, $default, true)];
        }
    }
    $result['overrides'] = $overrides;
    $known = $model->getFileNode('emerging-scan.rules');
    $unknown = $model->getFileNode('lab-new.rules');
    $result['file_nodes'] = [
        [(string)$known->filename, (string)$known->enabled, $known->getAttribute('uuid')],
        [(string)$unknown->filename, (string)$unknown->enabled, '{new}'],
    ];
    $result['files_after'] = count(iterator_to_array($model->files->file->iterateItems()));
    $queried = new \OPNsense\IDS\IDS();
    $queried->rules->rule->queryRuleInfo();
    $queried = new \OPNsense\IDS\IDS();
    $result['rules_with_info'] = $queried->rules->getNodes();
    return $result;
}

function validate_case($case)
{
    $model = new \OPNsense\IDS\IDS();
    $masks = [];
    if (isset($case['set_model'])) {
        $model->setNodes($case['set_model']);
    } elseif (!empty($case['add'])) {
        $node = $model->getNodeByReference($case['add'])->Add();
        $node->setNodes($case['set']);
        $masks[$node->getAttribute('uuid')] = '{new}';
    }
    foreach ($case['overrides'] ?? [] as $step) {
        switch ($step[0]) {
            case 'enable':
                $model->enableRule($step[1]);
                break;
            case 'disable':
                $model->disableRule($step[1]);
                break;
            case 'action':
                $model->setAction($step[1], $step[2]);
                break;
        }
    }
    $messages = [];
    foreach ($model->performValidation(!empty($case['full'])) as $message) {
        /* an override's new rule has a random uuid: <uuid> */
        $field = preg_replace(
            '/[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}/',
            '<uuid>',
            strtr($message->getField(), $masks)
        );
        $messages[] = [$field, $message->getMessage()];
    }
    $rules = [];
    foreach ($model->rules->rule->iterateItems() as $rule) {
        $rules[] = [(string)$rule->sid, (string)$rule->enabled, (string)$rule->action];
    }
    return ['name' => $case['name'], 'messages' => $messages, 'rules' => $rules];
}

if ($argv[1] == 'facts') {
    echo json_encode(facts(), JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES) . "\n";
} else {
    $cases = json_decode(file_get_contents($argv[2]), true);
    echo json_encode(validate_case($cases[(int)$argv[3]]), JSON_UNESCAPED_SLASHES) . "\n";
}

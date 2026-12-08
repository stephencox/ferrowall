<?php
namespace OPNsense\Cron\Api;

abstract class BaseJobController extends \OPNsense\Base\ApiMutableModelControllerBase
{
    protected static $internalModelClass = 'OPNsense\Cron\Cron';
}

<?php
namespace OPNsense\Cron;

class IndexController extends \OPNsense\Base\IndexController
{
    public function indexAction()
    {
        $this->view->formDialogEdit = $this->getForm("dialogEdit");
        $this->view->pick('OPNsense/Cron/index');
    }
}

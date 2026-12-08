<?php
namespace OPNsense\IDS;

class IndexController extends \OPNsense\Base\IndexController
{
    public function indexAction()
    {
        $this->view->pick('OPNsense/IDS/index');
    }
}

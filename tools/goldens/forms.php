<?php

/*
 * Records OPNsense's form XML handling for crates/ferrowall-api: ControllerBase::getForm()
 * and getFormGrid() for every controllers/<vendor>/<module>/forms/*.xml installed. The
 * methods read a form beside the controller's own file, so each form is copied into a forms
 * directory beside this script and read through a one-off ControllerBase. Run on the
 * throwaway VM only:
 *
 *     php forms.php > forms.php.json
 *     php forms.php de_DE > forms.de_DE.php.json
 *
 * With a language, gettext() translates as ControllerRoot::setLang() sets it up.
 */

require_once '/usr/local/opnsense/mvc/script/load_phalcon.php';

if (!empty($argv[1])) {
    $locale = "{$argv[1]}.UTF-8";
    setlocale(LC_ALL, $locale);
    putenv("LANG=$locale");
    textdomain('OPNsense');
    bindtextdomain('OPNsense', '/usr/local/share/locale');
    bind_textdomain_codeset('OPNsense', $locale);
}

$controller = (new ReflectionClass(new class extends \OPNsense\Base\ControllerBase {
}))->newInstanceWithoutConstructor();

@mkdir(__DIR__ . '/forms', 0700, true);
$result = [];
foreach (glob('/usr/local/opnsense/mvc/app/controllers/*/*/forms/*.xml') as $file) {
    $parts = explode('/', $file);
    $name = basename($file, '.xml');
    $module = $parts[count($parts) - 4] . '/' . $parts[count($parts) - 3];
    $copy = str_replace('/', '_', $module) . '_' . $name;
    copy($file, __DIR__ . "/forms/$copy.xml");
    $entry = [];
    try {
        $entry['form'] = json_encode($controller->getForm($copy));
        $entry['grid'] = json_encode($controller->getFormGrid($copy, $name));
    } catch (\Throwable $e) {
        $entry['error'] = $e->getMessage();
    }
    $result["$module/$name"] = $entry;
}
echo json_encode($result, JSON_UNESCAPED_SLASHES | JSON_PRETTY_PRINT), "\n";

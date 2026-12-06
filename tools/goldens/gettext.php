<?php

/*
 * Records OPNsense's translations for crates/ferrowall-api: gettext() in German, set up as
 * ControllerRoot::setLang() and authgui.inc set it, for every msgid the ported code passes
 * to gettext():
 *  - menu item ids and VisibleName attributes (MenuItem);
 *  - form labels, help, hints and tab descriptions (ControllerBase::getForm());
 *  - the field types' and validators' own messages, and the models' ValidationMessage,
 *    BlankDesc and OptionValues texts (BaseField and its subclasses);
 *  - the login page's texts (authgui.inc);
 *  - the dashboard widgets' translations (www/js/widgets/Metadata, DashboardController).
 * Run on the throwaway VM only:
 *
 *     php gettext.php de_DE > gettext.php.json
 */

$lang = $argv[1];
$locale = "$lang.UTF-8";
setlocale(LC_ALL, $locale);
putenv("LANG=$locale");
textdomain('OPNsense');
bindtextdomain('OPNsense', '/usr/local/share/locale');
bind_textdomain_codeset('OPNsense', $locale);

$app = '/usr/local/opnsense/mvc/app';
$msgids = [];

function texts($xml, $names, &$msgids)
{
    foreach ($xml->xpath('//*') as $node) {
        if (in_array($node->getName(), $names) && count($node->children()) == 0) {
            $msgids[] = (string)$node;
        }
        foreach ($node->attributes() as $name => $value) {
            if (in_array($name, $names)) {
                $msgids[] = (string)$value;
            }
        }
    }
}

foreach (glob("$app/models/*/*/Menu/Menu.xml") as $file) {
    $xml = simplexml_load_file($file);
    foreach ($xml->xpath('//*') as $node) {
        $msgids[] = $node->getName();
    }
    texts($xml, ['VisibleName'], $msgids);
}
foreach (glob('/usr/local/opnsense/www/js/widgets/Metadata/*.xml') as $file) {
    foreach (simplexml_load_file($file)->xpath('/metadata/*/translations/*') as $node) {
        $msgids[] = (string)$node;
    }
}
foreach (glob("$app/controllers/*/*/forms/*.xml") as $file) {
    texts(simplexml_load_file($file), ['label', 'help', 'hint', 'description'], $msgids);
}
foreach (glob("$app/models/*/*/{,*/}*.xml", GLOB_BRACE) as $file) {
    $xml = @simplexml_load_file($file);
    if ($xml === false || $xml->getName() != 'model') {
        continue;
    }
    texts($xml, ['ValidationMessage', 'BlankDesc'], $msgids);
    foreach ($xml->xpath('//OptionValues//*[not(*)]') as $node) {
        $msgids[] = (string)$node;
    }
    foreach ($xml->xpath('//OptionValues/*[*]') as $node) {
        $msgids[] = $node->getName();
    }
}
$sources = array_merge(
    glob("$app/models/OPNsense/Base/FieldTypes/*.php"),
    /* each area's own field types, and the firewall's dynamic aliases */
    glob("$app/models/OPNsense/*/FieldTypes/*.php"),
    glob("$app/models/OPNsense/Firewall/DynamicAliases/*.php"),
    glob("$app/models/OPNsense/Base/Validators/*.php"),
    /* the system status entries, which the status action translates */
    glob("$app/library/OPNsense/System/Status/*.php"),
    /* the API controllers and legacy pages the port answers, and what they include */
    glob("$app/controllers/OPNsense/*/Api/*.php"),
    glob("$app/controllers/OPNsense/*/*.php"),
    ['/usr/local/www/authgui.inc', '/usr/local/www/guiconfig.inc', '/usr/local/www/system_general.php',
     '/usr/local/www/system_advanced_admin.php', '/usr/local/www/system_advanced_misc.php',
     '/usr/local/www/system_usermanager_passwordmg.php',
     /* the password policy's messages (Local::checkPolicy()) */
     "$app/library/OPNsense/Auth/Local.php"]
);
foreach ($sources as $file) {
    preg_match_all('/gettext\(\s*([\'"])((?:(?!\1).|\\\\.)*)\1\s*\)/', file_get_contents($file), $found);
    foreach ($found[2] as $text) {
        $msgids[] = stripcslashes($text);
    }
}

/* a msgid PHP builds from two literals, which the pattern above can't read */
$msgids[] = 'Password should contain at least 3 of the 4 different character groups' .
    ' (lowercase, uppercase, number, special)';

$result = [];
foreach (array_unique($msgids) as $msgid) {
    if ($msgid !== '') {
        $result[$msgid] = gettext($msgid);
    }
}
ksort($result, SORT_STRING);
echo json_encode($result, JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRETTY_PRINT), "\n";

<?php

/*
 * Records how PHP encodes what the API answers, for crates/ferrowall-api: json_encode() as
 * Mvc\Response uses it (flags 0, JSON_INVALID_UTF8_IGNORE) and as api.php's errors use it
 * (JSON_UNESCAPED_SLASHES), htmlspecialchars(ENT_NOQUOTES) over the result, and parse_str()
 * for request bodies. Run on the throwaway VM:
 *
 *     php json.php json.cases.json parse_str.cases.json
 */

/* Objects stay objects, as an API reply builds them; an associative array encodes the same. */
$values = json_decode(file_get_contents($argv[1]), false);
$encoded = [];
foreach ($values as $value) {
    $plain = json_encode($value, JSON_INVALID_UTF8_IGNORE);
    $encoded[] = [
        'plain' => $plain,
        'unescaped_slashes' => json_encode($value, JSON_UNESCAPED_SLASHES),
        'escaped' => htmlspecialchars($plain, ENT_NOQUOTES),
    ];
}
$bodies = [];
foreach (json_decode(file_get_contents($argv[2]), true) as $body) {
    $result = [];
    parse_str($body, $result);
    $bodies[] = json_encode($result);
}
echo json_encode(['json' => $encoded, 'parse_str' => $bodies], JSON_UNESCAPED_SLASHES | JSON_PRETTY_PRINT), "\n";

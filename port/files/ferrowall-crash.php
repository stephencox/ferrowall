#!/usr/local/bin/php
<?php

/*
 * Copyright (C) 2015-2023 Franco Fichtner <franco@opnsense.org>
 * Copyright (C) 2014 Deciso B.V.
 * Copyright (C) 2011 Scott Ullrich <sullrich@gmail.com>
 * Copyright (c) 2026 Stephen Cox
 * All rights reserved.
 *
 * Redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions are met:
 *
 * 1. Redistributions of source code must retain the above copyright notice,
 *    this list of conditions and the following disclaimer.
 *
 * 2. Redistributions in binary form must reproduce the above copyright
 *    notice, this list of conditions and the following disclaimer in the
 *    documentation and/or other materials provided with the distribution.
 *
 * THIS SOFTWARE IS PROVIDED ``AS IS'' AND ANY EXPRESS OR IMPLIED WARRANTIES,
 * INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY
 * AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE
 * AUTHOR BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY,
 * OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
 * SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
 * INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
 * CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
 * ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
 * POSSIBILITY OF SUCH DAMAGE.

/*
 * The parts of www/crash_reporter.php that run programs, for ferrowall, which runs the
 * rest of the page itself. `info` prints the header's program output as JSON; `upload`
 * runs what the page runs once it has written /var/crash/crashreport_header.txt. The code
 * is the page's own, unchanged. See PORT.md.
 */

require_once 'config.inc';
require_once 'util.inc';

/* crash_reporter.php's upload_crash_report() */
function upload_crash_report($files, $agent)
{
    $post = array();
    $counter = 0;

    foreach ($files as $filename) {
        if (is_link($filename) || $filename == '/var/crash/minfree.gz' || $filename == '/var/crash/bounds.gz'
            || filesize($filename) > 5 * 1024 * 1024) {
            continue;
        }
        $post["file{$counter}"] = curl_file_create($filename, "application/x-gzip", basename($filename));
        $counter++;
    }

    $ch = curl_init();
    curl_setopt($ch, CURLOPT_URL, 'https://crash.opnsense.org/');
    curl_setopt($ch, CURLOPT_HEADER, false);
    curl_setopt($ch, CURLOPT_VERBOSE, false);
    curl_setopt($ch, CURLOPT_RETURNTRANSFER, true);
    curl_setopt($ch, CURLOPT_USERAGENT, $agent);
    curl_setopt($ch, CURLOPT_POST, true);
    curl_setopt($ch, CURLOPT_SAFE_UPLOAD, true);
    curl_setopt($ch, CURLOPT_POSTFIELDS, $post);
    curl_setopt($ch, CURLOPT_HTTPHEADER, array('Content-type: multipart/form-data;' ));
    $response = curl_exec($ch);
    return !$response;
}

$step = $argv[1] ?? '';

if ($step === 'info') {
    echo json_encode([
        'plugins' => implode(' ', shell_safe('/usr/local/sbin/pkg-static info -g "os-*"', [], true)),
        'openssl' => shell_safe('/usr/local/bin/openssl version | cut -f -2 -d \' \''),
        'python' => shell_safe('/usr/local/bin/python3 -V'),
        'php' => PHP_VERSION,
    ]) . "\n";
    exit(0);
}

if ($step === 'upload') {
    $product = product::getInstance();
    $user_agent = "{$product->name()}/{$product->version()}";
    if (file_exists('/var/lib/php/tmp/PHP_errors.log')) {
        // limit PHP_errors to send to 1MB
        shell_safe('/usr/bin/tail -c 1048576 /var/lib/php/tmp/PHP_errors.log > /var/crash/PHP_errors.log');
        @unlink('/var/lib/php/tmp/PHP_errors.log');
    }
    @copy('/var/run/dmesg.boot', '/var/crash/dmesg.boot');
    shell_safe('/usr/bin/gzip /var/crash/*');
    $files_to_upload = glob('/var/crash/*');
    upload_crash_report($files_to_upload, $user_agent);
    foreach ($files_to_upload as $file_to_upload) {
        @unlink($file_to_upload);
    }
    echo "OK\n";
    exit(0);
}

echo "unknown step: {$step}\n";
exit(1);

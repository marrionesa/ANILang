<?php
function fallback_value() { echo '!'; return 'fallback'; }
function target_key() { echo '#'; return 'new'; }

$present = 0;
$present ??= fallback_value();
$missing ??= fallback_value();
$items = ['present' => 0, 'null' => null];
$items['present'] ??= fallback_value();
$items['null'] ??= fallback_value();
$items[target_key()] ??= 'created';
$fresh['key'] ??= 'array';

echo $present . ':' . $missing . ':' . $items['present'] . ':' . $items['null'] . ':' . $items['new'] . ':' . $fresh['key'];

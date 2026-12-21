<?php
function fallback_value() { echo '!'; return 'fallback'; }

$present = 'kept' ?? fallback_value();
$missing = null ?? fallback_value();
$false = false ?? 'wrong';
$zero = 0 ?? 'wrong';
$empty = '' ?? 'wrong';
$chain = null ?? null ?? 'chain';

echo $present . ':' . $missing . ':' . $false . ':' . $zero . ':' . $empty . ':' . $chain;

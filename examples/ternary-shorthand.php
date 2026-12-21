<?php
function fallback_marker() { echo '!'; return 'fallback'; }

$value = 'kept';
echo $value ?: fallback_marker();
$zero = 0;
echo ':' . ($zero ?: 'zero-fallback');

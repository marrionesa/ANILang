<?php
function add($left, $right) {
    return $left + $right;
}
function factorial($n) {
    if ($n < 2) {
        return 1;
    }
    return $n * factorial($n - 1);
}
$outside = 77;
function local_value($outside) {
    $outside = 3;
    return $outside;
}
echo add(4, 5) . "\n";
echo factorial(5) . "\n";
echo local_value(9) . ":" . $outside . "\n";

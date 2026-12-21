<?php
$items = ['present' => 1, 'null' => null];
$value = 4;

echo isset($items['present']) ? '1' : '0';
echo isset($items['missing']) ? '1' : '0';
echo isset($items['null']) ? '1' : '0';
echo isset($value, $items['present']) ? '1' : '0';
echo isset($value, $items['missing']) ? '1' : '0';
echo isset($missing) ? '1' : '0';

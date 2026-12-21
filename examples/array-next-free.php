<?php
$items = [5 => 'removed'];
unset($items[5]);
$push1 = array_push($items, 'after-unset');
$negative = [-3 => 'base'];
$push2 = array_push($negative, 'after-negative');
echo $items[6] . ':' . $negative[-2];

<?php
$items = [1, 2, 3];
$copy = $items;
foreach ($items as &$value) {
    $value = $value * 2;
}
echo $items[0] . $items[1] . $items[2] . ':' . $copy[0] . ':' . $value;

$assoc = ['x' => 2];
foreach ($assoc as $key => &$item) {
    $item = 9;
}
echo ':' . $assoc['x'];

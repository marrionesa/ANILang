<?php
$items = ['a' => 1, 2 => 2, 'b' => 3];
unset($items['a'], $items[2]);
$items['a'] = 4;
echo count($items) . ':' . $items['b'] . ':' . $items['a'];

$temporary = 9;
unset($temporary);
echo isset($temporary) ? 'bad' : 'ok';

unset($items);
echo isset($items) ? 'bad' : 'ok';

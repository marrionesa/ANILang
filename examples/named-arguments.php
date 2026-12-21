<?php
function combine($first, $second) { echo $first . $second; }
function pack_values($head, ...$tail) {
    echo ':' . $head . ':' . (isset($tail['tag']) ? $tail['tag'] : '-') . ':' . (isset($tail['label']) ? $tail['label'] : '-') . ':' . (isset($tail[0]) ? $tail[0] : '-');
}

$a = combine(second: 'B', first: 'A');
$b = combine('C', second: 'D');
$c = pack_values(head: 'H', tag: 'T');
$d = pack_values('X', 7, label: 'L');

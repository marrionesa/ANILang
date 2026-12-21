<?php
function greet($name = 'world', $mark = '!') {
    echo $name . $mark;
}

function mutate($items = ['seed' => 1]) {
    $items['added'] = 2;
    echo ':' . count($items);
}

$a = greet();
$b = greet('Ada');
$c = greet(mark: '?');
$d = greet(mark: '?', name: 'Zoe');
$e = mutate();
$f = mutate();

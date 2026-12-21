<?php
$items = ['first', 'name' => 'Ada', 5 => 'last'];
foreach ($items as $key => $value) {
    echo $key . '=' . $value . ';';
}

$values = [1, 2, 3, 4];
foreach ($values as $value) {
    if ($value == 2) { continue; }
    if ($value == 4) { break; }
    echo $value;
}

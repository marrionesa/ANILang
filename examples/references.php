<?php
$a = 1;
$b =& $a;
$b = 5;
echo $a . "\n";
$c =& $b;
$c = 8;
echo $a . $b . $c . "\n";
$items = [1];
$items[0] =& $a;
$a = 11;
echo $items[0] . "\n";
$items[0] = 12;
echo $a . "\n";

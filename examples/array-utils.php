<?php
$items = ["a", "b", "c"];
echo array_key_exists(1, $items) . "\n";
echo in_array("b", $items) . "\n";
echo count(array_slice($items, 1)) . "\n";

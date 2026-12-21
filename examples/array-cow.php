<?php
$first = [1];
$second = $first;
$second[0] = 2;
echo $first[0] . "\n";
echo $second[0] . "\n";

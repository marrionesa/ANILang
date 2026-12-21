<?php
$empty = array();
$items = array(10, 'key' => 20,);
$nested = array(array('value' => $items['key']),);
echo count($empty) . ':' . $items[0] . ':' . $nested[0]['value'];

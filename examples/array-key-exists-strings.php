<?php
$items = ['name' => 'Ada', 0 => 'zero'];
echo (array_key_exists('name', $items) ? 'yes' : 'no') . ':';
echo (array_key_exists('0', $items) ? 'yes' : 'no') . ':';
echo (array_key_exists('missing', $items) ? 'yes' : 'no');

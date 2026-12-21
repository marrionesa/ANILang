<?php
$null = null;
$false = false;
$zero = 0;
$zero_string = '0';
$empty_string = '';
$text = 'x';
$empty_array = [];
$items = ['present' => 1];

echo empty($missing) ? '1' : '0';
echo empty($null) ? '1' : '0';
echo empty($false) ? '1' : '0';
echo empty($zero) ? '1' : '0';
echo empty($zero_string) ? '1' : '0';
echo empty($empty_string) ? '1' : '0';
echo empty($text) ? '1' : '0';
echo empty($empty_array) ? '1' : '0';
echo empty($items['missing']) ? '1' : '0';
echo empty($items['present']) ? '1' : '0';

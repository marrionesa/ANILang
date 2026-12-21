<?php
$prefix = "P";
$child_path = "include-child.php";
include $child_path;
require "include-required.php";
echo $prefix . $included_value . include_helper(3) . require_helper(4) . "\n";
$return_path = "include-return.php";
$included_return = include $return_path;
echo $included_return . "\n";
echo include_nested_value();

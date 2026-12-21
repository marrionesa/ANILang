<?php
include "include-nested.php";
$included_value = $nested_value . "C";
function include_helper($value) {
    return $value + 2;
}
function include_nested_value() {
    include "include-nested.php";
    return $nested_value;
}

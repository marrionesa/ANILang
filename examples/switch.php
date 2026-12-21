<?php
$value = 2;
switch ($value) {
    case 1:
        echo "one";
        break;
    case 2:
        echo "two";
    case 3:
        echo "three";
        break;
    default:
        echo "other";
}
echo "\n";
switch (9) {
    case 1:
        echo "wrong";
        break;
    default:
        echo "default";
}

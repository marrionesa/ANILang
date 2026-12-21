<?php
function row() {
    return [0 => 'zero', 2 => 'two', 'name' => 'Ada'];
}

list($first, , $third) = row();
list('name' => $name) = row();
echo $first . ':' . $third . ':' . $name;

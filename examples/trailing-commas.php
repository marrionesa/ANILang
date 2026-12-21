<?php
function collect($first, ...$rest,) {
    echo $first . ':' . count($rest);
}

$values = [1, 'key' => 2,];
$answer = collect(first: $values['key'],);
$result = match (1) {
    1 => 'one',
    default => 'other',
};
echo ':' . $result . ':' . count($values);

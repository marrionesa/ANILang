<?php
function collect($first, ...$rest) {
    echo $first . ':' . count($rest);
    if (count($rest) > 0) {
        echo ':' . $rest[0];
    }
}

function all(...$values) { echo ':' . count($values); }

$ignored = collect('x', 2, 3);
$ignored = collect('y');
$ignored = all();

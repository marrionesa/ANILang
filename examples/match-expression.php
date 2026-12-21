<?php
function subject_value() { echo '#'; return 2; }

$result = match (subject_value()) {
    '2' => 'string',
    1 => 'one',
    2, 3 => 'number',
    default => 'other',
};
echo $result;

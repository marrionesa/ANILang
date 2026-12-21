<?php
function branch_marker() { echo '!'; return 'wrong'; }

$yes = 2 > 1 ? 'yes' : branch_marker();
$no = 0 ? branch_marker() : 'no';
echo $yes . ':' . $no;

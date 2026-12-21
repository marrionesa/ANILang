<?php
namespace Demo\Helpers;

function decorate($text) { return '[' . $text . ']'; }

namespace Demo\Text;

use Demo\Helpers as H;

function label($text) { return strtoupper($text); }

echo label(H\decorate('namespaced'));
echo ':' . strlen('ok');

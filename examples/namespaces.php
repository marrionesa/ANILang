<?php
namespace Demo\Tools {
    class Widget {
        private $label = 'widget';
        public function name($suffix) { return $suffix; }
    }

    function helper($value) { return strtoupper($value); }

    echo helper('namespaced');
    echo ':' . strlen('php');
}

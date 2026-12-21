--TEST--
ini configuration
--INI--
display_errors=1
--FILE--
<?php echo "ini-ok";
--EXPECT--
ini-ok

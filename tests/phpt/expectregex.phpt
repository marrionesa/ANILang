--TEST--
regular expression output
--FILE--
<?php echo "value-123";
--EXPECTREGEX--
^value-[0-9]+$

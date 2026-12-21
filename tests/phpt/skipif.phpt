--TEST--
conditional skip
--SKIPIF--
<?php echo "skip intentionally covered";
--FILE--
<?php echo "not-run";
--EXPECT--
not-run

<?php
try {
    throw new Exception("handled");
} catch (Exception $error) {
    echo "caught";
} finally {
    echo "-finally\n";
}
function from_try() {
    try {
        return "return";
    } finally {
        echo "finally-";
    }
}
echo from_try() . "\n";
try {
    try {
        throw new Exception("inner");
    } catch (Exception $error) {
        throw new RuntimeException("rethrow");
    } finally {
        echo "inner-finally-";
    }
} catch (Exception $outer) {
    echo "outer\n";
}
$count = 0;
while ($count < 2) {
    try {
        $count = $count + 1;
        continue;
    } finally {
        echo "continue-finally";
    }
}
echo "\n";
try {
    try {
        throw new Error("typed");
    } catch (Exception $wrong) {
        echo "wrong-catch";
    }
} catch (Error $error) {
    echo "typed-catch\n";
}
function throw_from_function() {
    throw new Exception("from-function");
}
try {
    $ignored = throw_from_function();
} catch (Exception $error) {
    echo "function-catch\n";
}
function override_return() {
    try {
        return "unreachable";
    } finally {
        throw new Exception("from-finally");
    }
}
try {
    $ignored = override_return();
} catch (Exception $error) {
    echo "finally-throw\n";
}

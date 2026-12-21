<?php
$user = ["name" => "Mario", "role" => "owner"];
$user["name"] = "Anilang";
echo $user["name"] . "\n";
echo implode(",", array_keys($user)) . "\n";
$merged = array_merge($user, ["name" => "runtime", "active" => "yes"]);
echo $merged["name"] . "\n";
echo implode(",", array_keys($merged)) . "\n";

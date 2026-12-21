<?php
class User {
    public $name = '';

    public function __construct($name) {
        $this->name = $name;
    }

    public function greeting($prefix) {
        return $prefix . $this->name;
    }
}

class Admin extends User {
    public function greeting($prefix) {
        return $prefix . 'Admin ' . $this->name;
    }
}

$user = new User('Ada');
echo is_object($user) . "\n";
echo $user->greeting('Hello ');
$admin = new Admin('Ada');
echo "\n" . $admin->greeting('Hello ');

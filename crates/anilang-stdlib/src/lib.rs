pub fn native_function_names() -> &'static [&'static str] {
    &[
        "strlen",
        "strpos",
        "substr",
        "strtolower",
        "strtoupper",
        "trim",
        "explode",
        "implode",
        "str_replace",
        "count",
        "array_values",
        "array_keys",
        "array_merge",
        "array_push",
        "array_pop",
        "array_shift",
        "array_unshift",
        "in_array",
        "array_key_exists",
        "array_slice",
        "isset",
        "empty",
        "is_null",
        "is_string",
        "is_int",
        "is_float",
        "is_bool",
        "is_array",
        "is_object",
        "is_resource",
        "gettype",
    ]
}
#[cfg(test)]
mod tests {
    #[test]
    fn registry_contains_core_functions() {
        let names = super::native_function_names();
        assert!(names.contains(&"strlen"));
        assert!(names.contains(&"count"));
    }
}

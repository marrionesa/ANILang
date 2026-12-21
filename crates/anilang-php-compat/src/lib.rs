use anilang_value::Value;

/// PHP's boolean conversion for the value types currently supported by Anilang.
pub fn truthy(value: &Value) -> bool {
    match value {
        Value::Reference(cell) => truthy(&cell.get()),
        _ => value.is_truthy(),
    }
}

pub fn type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "NULL",
        Value::Bool(_) => "boolean",
        Value::Int(_) => "integer",
        Value::Float(_) => "double",
        Value::Str(_) => "string",
        Value::Array(_) => "array",
        Value::Reference(cell) => type_name(&cell.get()),
        Value::Exception(_) => "object",
        Value::Resource(_) => "resource",
        Value::Object(_) => "object",
    }
}

pub fn to_int(value: &Value) -> i64 {
    match value {
        Value::Null => 0,
        Value::Bool(value) => i64::from(*value),
        Value::Int(value) => *value,
        Value::Float(value) => *value as i64,
        Value::Str(value) => value.trim().parse::<f64>().map_or(0, |value| value as i64),
        Value::Array(value) => i64::from(!value.is_empty()),
        Value::Reference(cell) => to_int(&cell.get()),
        Value::Exception(_) => 1,
        Value::Resource(_) => 1,
        Value::Object(_) => 1,
    }
}

pub fn to_float(value: &Value) -> f64 {
    match value {
        Value::Null => 0.0,
        Value::Bool(value) => f64::from(*value),
        Value::Int(value) => *value as f64,
        Value::Float(value) => *value,
        Value::Str(value) => value.trim().parse().unwrap_or(0.0),
        Value::Array(value) => f64::from(!value.is_empty()),
        Value::Reference(cell) => to_float(&cell.get()),
        Value::Exception(_) => 1.0,
        Value::Resource(_) => 1.0,
        Value::Object(_) => 1.0,
    }
}

pub fn to_string(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::Bool(value) => if *value { "1" } else { "" }.into(),
        Value::Int(value) => value.to_string(),
        Value::Float(value) => value.to_string(),
        Value::Str(value) => value.clone(),
        Value::Array(_) => "Array".into(),
        Value::Reference(cell) => to_string(&cell.get()),
        Value::Exception(value) => format!("{}: {}", value.class, value.message),
        Value::Resource(handle) => format!("Resource id #{handle}"),
        Value::Object(value) => format!("{} Object", value.class),
    }
}

#[cfg(test)]
mod tests {
    use super::{to_float, to_int, to_string, truthy, type_name};
    use anilang_value::Value;

    #[test]
    fn matches_php_falsey_values() {
        assert!(!truthy(&Value::Null));
        assert!(!truthy(&Value::Bool(false)));
        assert!(!truthy(&Value::Int(0)));
        assert!(!truthy(&Value::Str("0".into())));
        assert!(truthy(&Value::Str("1".into())));
    }

    #[test]
    fn exposes_php_type_names() {
        assert_eq!(type_name(&Value::Float(1.0)), "double");
        assert_eq!(type_name(&Value::Str("x".into())), "string");
    }

    #[test]
    fn converts_scalars_using_php_rules() {
        assert_eq!(to_int(&Value::Str("42".into())), 42);
        assert_eq!(to_float(&Value::Int(3)), 3.0);
        assert_eq!(to_string(&Value::Bool(true)), "1");
        assert_eq!(to_string(&Value::Null), "");
    }
}

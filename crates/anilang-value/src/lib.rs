#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Array(SharedArray),
    Reference(ReferenceCell),
    Exception(ExceptionObject),
    Object(ObjectValue),
    Resource(u64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExceptionObject {
    pub class: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ObjectValue {
    pub class: String,
    properties: std::rc::Rc<std::cell::RefCell<OrderedArray>>,
}

impl ObjectValue {
    pub fn new(class: impl Into<String>) -> Self {
        Self {
            class: class.into(),
            properties: std::rc::Rc::new(std::cell::RefCell::new(OrderedArray::new())),
        }
    }

    pub fn set_property(&mut self, name: impl Into<String>, value: Value) {
        self.properties
            .borrow_mut()
            .set(ArrayKey::Str(name.into()), value);
    }

    pub fn get_property(&self, name: &str) -> Option<Value> {
        self.properties
            .borrow()
            .get(&ArrayKey::Str(name.into()))
            .cloned()
    }

    pub fn property_count(&self) -> usize {
        self.properties.borrow().len()
    }
}

/// A mutable cell whose clones retain the same identity and contents.
#[derive(Debug, Clone)]
pub struct ReferenceCell(std::rc::Rc<std::cell::RefCell<Value>>);
#[derive(Debug, Clone)]
pub struct WeakReferenceCell(std::rc::Weak<std::cell::RefCell<Value>>);
impl ReferenceCell {
    pub fn new(value: Value) -> Self {
        Self(std::rc::Rc::new(std::cell::RefCell::new(value)))
    }
    pub fn get(&self) -> Value {
        self.0.borrow().clone()
    }
    pub fn set(&self, value: Value) {
        *self.0.borrow_mut() = value;
    }
    pub fn ptr_eq(&self, other: &Self) -> bool {
        std::rc::Rc::ptr_eq(&self.0, &other.0)
    }
    pub fn identity(&self) -> usize {
        std::rc::Rc::as_ptr(&self.0) as usize
    }
    pub fn downgrade(&self) -> WeakReferenceCell {
        WeakReferenceCell(std::rc::Rc::downgrade(&self.0))
    }
}
impl WeakReferenceCell {
    pub fn is_alive(&self) -> bool {
        self.0.strong_count() > 0
    }
}
impl PartialEq for ReferenceCell {
    fn eq(&self, other: &Self) -> bool {
        self.ptr_eq(other)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArrayKey {
    Int(i64),
    Str(String),
}
impl ArrayKey {
    pub fn from_int(v: i64) -> Self {
        Self::Int(v)
    }
    pub fn from_string(v: impl Into<String>) -> Self {
        Self::Str(v.into())
    }
    pub fn from_value(v: &Value) -> Option<Self> {
        match v {
            Value::Int(n) => Some(Self::Int(*n)),
            Value::Float(n) if n.fract() == 0.0 => Some(Self::Int(*n as i64)),
            Value::Bool(b) => Some(Self::Int(if *b { 1 } else { 0 })),
            Value::Str(s) => Some(match canonical_integer_string(s) {
                Some(integer) => Self::Int(integer),
                None => Self::Str(s.clone()),
            }),
            Value::Null => Some(Self::Str(String::new())),
            Value::Reference(cell) => Self::from_value(&cell.get()),
            _ => None,
        }
    }
}

fn canonical_integer_string(value: &str) -> Option<i64> {
    let digits = value.strip_prefix('-').unwrap_or(value);
    if digits.is_empty()
        || !digits.bytes().all(|byte| byte.is_ascii_digit())
        || (digits.len() > 1 && digits.starts_with('0'))
        || (value.starts_with('-') && digits == "0")
    {
        return None;
    }
    value.parse().ok()
}
#[derive(Debug, Clone)]
pub struct OrderedArray {
    entries: Vec<(ArrayKey, Value)>,
    next_free_integer_key: Option<i64>,
}
impl PartialEq for OrderedArray {
    fn eq(&self, other: &Self) -> bool {
        self.entries == other.entries
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct SharedArray(std::rc::Rc<std::cell::RefCell<OrderedArray>>);
impl SharedArray {
    pub fn new(value: OrderedArray) -> Self {
        Self(std::rc::Rc::new(std::cell::RefCell::new(value)))
    }
    pub fn len(&self) -> usize {
        self.0.borrow().len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.borrow().is_empty()
    }
    pub fn get(&self, key: &ArrayKey) -> Option<Value> {
        self.0.borrow().get(key).cloned()
    }
    pub fn keys(&self) -> Vec<ArrayKey> {
        self.0.borrow().keys().cloned().collect()
    }
    pub fn values(&self) -> Vec<Value> {
        self.0.borrow().values().cloned().collect()
    }
    pub fn from_values(values: Vec<Value>) -> Self {
        Self::new(OrderedArray::from_values(values))
    }
    pub fn array_values(&self) -> Self {
        Self::from_values(self.values())
    }
    pub fn snapshot(&self) -> OrderedArray {
        self.0.borrow().clone()
    }
    pub fn merge_from(&mut self, other: &SharedArray) {
        let copy = other.snapshot();
        self.mutate(|a| a.merge(copy));
    }
    pub fn mutate(&mut self, f: impl FnOnce(&mut OrderedArray)) {
        if std::rc::Rc::strong_count(&self.0) > 1 {
            let copy = self.0.borrow().clone();
            self.0 = std::rc::Rc::new(std::cell::RefCell::new(copy));
        }
        f(&mut self.0.borrow_mut());
    }
    pub fn iter(&self) -> std::vec::IntoIter<Value> {
        self.values().into_iter()
    }
    pub fn reverse_preserving_keys(&mut self) {
        self.mutate(|a| a.reverse_preserving_keys())
    }
    pub fn reverse_reindexing(&mut self) {
        let values = self.values();
        *self = Self::from_values(values.into_iter().rev().collect());
    }
    pub fn slice_values(&self, offset: usize) -> Self {
        Self::from_values(self.values().into_iter().skip(offset).collect())
    }
    pub fn slice_values_len(&self, offset: usize, length: usize) -> Self {
        Self::from_values(
            self.values()
                .into_iter()
                .skip(offset)
                .take(length)
                .collect(),
        )
    }
    pub fn slice_preserving_keys(&self, offset: usize, length: usize) -> Self {
        let keys = self.keys();
        let mut out = OrderedArray::new();
        for key in keys.into_iter().skip(offset).take(length) {
            if let Some(value) = self.get(&key) {
                out.set(key, value);
            }
        }
        Self::new(out)
    }
    pub fn pop(&mut self) -> Option<Value> {
        let mut out = None;
        self.mutate(|a| out = a.pop());
        out
    }
    pub fn remove_first(&mut self) -> Option<Value> {
        let mut out = None;
        self.mutate(|a| out = a.remove_first());
        out
    }
    pub fn shift_php(&mut self) -> Option<Value> {
        let mut out = None;
        self.mutate(|array| {
            out = array.remove_first();
            let mut next = 0;
            for (key, _) in &mut array.entries {
                if matches!(key, ArrayKey::Int(_)) {
                    *key = ArrayKey::Int(next);
                    next += 1;
                }
            }
            array.next_free_integer_key = None;
            let integer_keys = array
                .entries
                .iter()
                .filter_map(|(key, _)| match key {
                    ArrayKey::Int(index) => Some(*index),
                    ArrayKey::Str(_) => None,
                })
                .collect::<Vec<_>>();
            for index in integer_keys {
                array.observe_integer_key(index);
            }
        });
        out
    }
    pub fn insert_front(&mut self, v: Value) {
        self.mutate(|a| a.insert_front(v))
    }
    pub fn unshift_php(&mut self, values: Vec<Value>) {
        self.mutate(|array| {
            for value in values.into_iter().rev() {
                array.insert_front(value);
            }
            let mut next = 0;
            for (key, _) in &mut array.entries {
                if matches!(key, ArrayKey::Int(_)) {
                    *key = ArrayKey::Int(next);
                    next += 1;
                }
            }
            array.next_free_integer_key = None;
            for index in 0..next {
                array.observe_integer_key(index);
            }
        });
    }
    pub fn extend(&mut self, v: Vec<Value>) {
        self.mutate(|a| a.extend(v))
    }
    pub fn merge(&mut self, v: OrderedArray) {
        self.mutate(|a| a.merge(v))
    }
    pub fn set(&mut self, k: ArrayKey, v: Value) {
        if let Some(Value::Reference(cell)) = self.get(&k) {
            cell.set(v);
            return;
        }
        self.mutate(|a| a.set(k, v))
    }
    pub fn remove(&mut self, key: &ArrayKey) -> Option<Value> {
        let mut removed = None;
        self.mutate(|array| removed = array.remove(key));
        removed
    }
    pub fn next_free_integer_key(&self) -> i64 {
        self.0.borrow().next_free_integer_key()
    }
    pub fn set_index(&mut self, i: usize, v: Value) {
        self.mutate(|a| a.set_index(i, v))
    }
}
impl Default for OrderedArray {
    fn default() -> Self {
        Self::new()
    }
}
impl OrderedArray {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            next_free_integer_key: None,
        }
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    pub fn set(&mut self, key: ArrayKey, value: Value) {
        if let ArrayKey::Int(index) = key {
            self.observe_integer_key(index);
            let key = ArrayKey::Int(index);
            if let Some((_, existing)) = self.entries.iter_mut().find(|(k, _)| *k == key) {
                *existing = value;
            } else {
                self.entries.push((key, value));
            }
            return;
        }
        if let Some((_, v)) = self.entries.iter_mut().find(|(k, _)| *k == key) {
            *v = value
        } else {
            self.entries.push((key, value))
        }
    }
    pub fn get(&self, key: &ArrayKey) -> Option<&Value> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }
    pub fn remove(&mut self, key: &ArrayKey) -> Option<Value> {
        self.entries
            .iter()
            .position(|(k, _)| k == key)
            .map(|i| self.entries.remove(i).1)
    }
    pub fn keys(&self) -> impl Iterator<Item = &ArrayKey> {
        self.entries.iter().map(|(k, _)| k)
    }
    pub fn values(&self) -> impl Iterator<Item = &Value> {
        self.entries.iter().map(|(_, v)| v)
    }
    pub fn iter(&self) -> impl Iterator<Item = &Value> {
        self.values()
    }
    pub fn reverse(&mut self) {
        self.entries.reverse();
    }
    pub fn extend(&mut self, values: Vec<Value>) {
        for v in values {
            let key = self.next_free_integer_key();
            self.set(ArrayKey::Int(key), v);
        }
    }
    pub fn merge(&mut self, other: OrderedArray) {
        for (k, v) in other.entries {
            match k {
                ArrayKey::Int(_) => {
                    let next = self.next_free_integer_key();
                    self.set(ArrayKey::Int(next), v)
                }
                ArrayKey::Str(s) => self.set(ArrayKey::Str(s), v),
            }
        }
    }
    pub fn entries(&self) -> impl Iterator<Item = (&ArrayKey, &Value)> {
        self.entries.iter().map(|(k, v)| (k, v))
    }
    pub fn reverse_preserving_keys(&mut self) {
        self.entries.reverse();
    }
    pub fn array_values(&self) -> Self {
        Self::from_values(self.values().cloned().collect())
    }
    pub fn slice_values(&self, offset: usize) -> Self {
        Self::from_values(self.values().skip(offset).cloned().collect())
    }
    pub fn pop(&mut self) -> Option<Value> {
        self.entries.pop().map(|(_, v)| v)
    }
    pub fn remove_first(&mut self) -> Option<Value> {
        if self.entries.is_empty() {
            None
        } else {
            Some(self.entries.remove(0).1)
        }
    }
    pub fn insert_front(&mut self, value: Value) {
        self.observe_integer_key(0);
        self.entries.insert(0, (ArrayKey::Int(0), value));
    }
    pub fn reindex_numeric(&mut self) {
        for (i, (key, _)) in self.entries.iter_mut().enumerate() {
            if matches!(key, ArrayKey::Int(_)) {
                *key = ArrayKey::Int(i as i64);
            }
        }
    }
    pub fn from_values(values: Vec<Value>) -> Self {
        let mut a = Self::new();
        for v in values {
            let k = ArrayKey::Int(a.len() as i64);
            a.set(k, v);
        }
        a
    }
    pub fn get_index(&self, index: usize) -> Option<&Value> {
        self.get(&ArrayKey::Int(index as i64))
    }
    pub fn set_index(&mut self, index: usize, value: Value) {
        while self.len() < index {
            self.set(ArrayKey::Int(self.len() as i64), Value::Null)
        }
        self.set(ArrayKey::Int(index as i64), value)
    }
    pub fn remove_index(&mut self, index: usize) -> Option<Value> {
        self.remove(&ArrayKey::Int(index as i64))
    }
    pub fn from_legacy(values: &[Value]) -> Self {
        Self::from_values(values.to_vec())
    }
    pub fn to_legacy(&self) -> Vec<Value> {
        self.values().cloned().collect()
    }
    pub fn next_free_integer_key(&self) -> i64 {
        self.next_free_integer_key.unwrap_or(0)
    }
    fn observe_integer_key(&mut self, index: i64) {
        let next = index.saturating_add(1);
        self.next_free_integer_key = Some(
            self.next_free_integer_key
                .map_or(next, |current| current.max(next)),
        );
    }
}
impl IntoIterator for OrderedArray {
    type Item = Value;
    type IntoIter = std::vec::IntoIter<Value>;
    fn into_iter(self) -> Self::IntoIter {
        self.entries
            .into_iter()
            .map(|(_, v)| v)
            .collect::<Vec<_>>()
            .into_iter()
    }
}
impl<'a> IntoIterator for &'a OrderedArray {
    type Item = &'a Value;
    type IntoIter =
        std::iter::Map<std::slice::Iter<'a, (ArrayKey, Value)>, fn(&(ArrayKey, Value)) -> &Value>;
    fn into_iter(self) -> Self::IntoIter {
        fn take(x: &(ArrayKey, Value)) -> &Value {
            &x.1
        }
        self.entries.iter().map(take)
    }
}
impl FromIterator<Value> for OrderedArray {
    fn from_iter<T: IntoIterator<Item = Value>>(iter: T) -> Self {
        Self::from_values(iter.into_iter().collect())
    }
}
#[cfg(test)]
mod ordered_array_tests {
    use super::*;
    #[test]
    fn preserves_order_and_overwrites() {
        let mut a = OrderedArray::new();
        a.set(ArrayKey::Str("name".into()), Value::Str("Anilang".into()));
        a.set(ArrayKey::Int(0), Value::Int(1));
        a.set(ArrayKey::Str("name".into()), Value::Str("ANILANG".into()));
        assert_eq!(a.len(), 2);
        assert_eq!(
            a.get(&ArrayKey::Str("name".into())),
            Some(&Value::Str("ANILANG".into()))
        );
        assert_eq!(a.keys().count(), 2);
    }
    #[test]
    fn computes_next_free_key() {
        let mut a = OrderedArray::new();
        a.set(ArrayKey::Int(4), Value::Null);
        a.set(ArrayKey::Str("x".into()), Value::Null);
        assert_eq!(a.next_free_integer_key(), 5);
    }

    #[test]
    fn next_free_key_survives_unset_and_tracks_negative_integer_keys() {
        let mut removed = OrderedArray::new();
        removed.set(ArrayKey::Int(5), Value::Int(1));
        removed.remove(&ArrayKey::Int(5));
        assert_eq!(removed.next_free_integer_key(), 6);
        removed.extend(vec![Value::Int(2)]);
        assert_eq!(removed.get(&ArrayKey::Int(6)), Some(&Value::Int(2)));

        let mut negative = OrderedArray::new();
        negative.set(ArrayKey::Int(-3), Value::Null);
        assert_eq!(negative.next_free_integer_key(), -2);
        negative.extend(vec![Value::Int(1)]);
        assert_eq!(negative.get(&ArrayKey::Int(-2)), Some(&Value::Int(1)));
    }
    #[test]
    fn converts_legacy_numeric_storage() {
        let legacy = vec![Value::Int(1), Value::Int(2)];
        let ordered = OrderedArray::from_legacy(&legacy);
        assert_eq!(ordered.to_legacy(), legacy);
    }
    #[test]
    fn reindexes_numeric_order() {
        let mut a = OrderedArray::new();
        a.set(ArrayKey::Int(4), Value::Str("x".into()));
        a.insert_front(Value::Str("a".into()));
        a.reindex_numeric();
        assert_eq!(
            a.keys()
                .map(|k| match k {
                    ArrayKey::Int(n) => *n,
                    _ => -1,
                })
                .collect::<Vec<_>>(),
            vec![0, 1]
        );
    }
    #[test]
    fn supports_numeric_index_operations() {
        let mut a = OrderedArray::new();
        a.set_index(2, Value::Str("c".into()));
        assert_eq!(a.get_index(0), Some(&Value::Null));
        assert_eq!(a.get_index(2), Some(&Value::Str("c".into())));
        assert_eq!(a.remove_index(2), Some(Value::Str("c".into())));
    }

    #[test]
    fn normalizes_only_canonical_integer_string_keys() {
        assert_eq!(
            ArrayKey::from_value(&Value::Str("0".into())),
            Some(ArrayKey::Int(0))
        );
        assert_eq!(
            ArrayKey::from_value(&Value::Str("-12".into())),
            Some(ArrayKey::Int(-12))
        );
        for value in ["00", "08", "-0", "-08", "+1", "9223372036854775808"] {
            assert_eq!(
                ArrayKey::from_value(&Value::Str(value.into())),
                Some(ArrayKey::Str(value.into()))
            );
        }
    }
}

impl Value {
    pub fn deref_reference(self) -> Self {
        match self {
            Self::Reference(cell) => cell.get().deref_reference(),
            value => value,
        }
    }

    pub fn is_truthy(&self) -> bool {
        match self {
            Self::Null => false,
            Self::Bool(v) => *v,
            Self::Int(v) => *v != 0,
            Self::Float(v) => *v != 0.0,
            Self::Str(v) => !v.is_empty() && v != "0",
            Self::Array(v) => !v.is_empty(),
            Self::Reference(v) => v.get().is_truthy(),
            Self::Exception(_) => true,
            Self::Object(_) => true,
            Self::Resource(_) => true,
        }
    }
    pub fn display(&self) -> String {
        match self {
            Self::Null => String::new(),
            Self::Bool(v) => {
                if *v {
                    "1".into()
                } else {
                    String::new()
                }
            }
            Self::Int(v) => v.to_string(),
            Self::Float(v) => v.to_string(),
            Self::Str(v) => v.clone(),
            Self::Array(_) => "Array".into(),
            Self::Reference(v) => v.get().display(),
            Self::Exception(v) => format!("{}: {}", v.class, v.message),
            Self::Object(v) => format!("{} Object", v.class),
            Self::Resource(handle) => format!("Resource({handle})"),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::{ObjectValue, OrderedArray, SharedArray, Value};
    #[test]
    fn truthiness_and_display() {
        assert!(!Value::Null.is_truthy());
        assert!(Value::Int(3).is_truthy());
        assert!(!Value::Str(String::new()).is_truthy());
        assert!(!Value::Str("0".into()).is_truthy());
        assert!(Value::Str("false".into()).is_truthy());
        assert!(!Value::Array(SharedArray::new(OrderedArray::new())).is_truthy());
        assert_eq!(Value::Float(1.5).display(), "1.5");
    }

    #[test]
    fn object_properties_are_ordered_and_retrievable() {
        let mut object = ObjectValue::new("Widget");
        object.set_property("id", Value::Int(7));
        object.set_property("name", Value::Str("anilang".into()));
        assert_eq!(object.get_property("id"), Some(Value::Int(7)));
        assert_eq!(object.property_count(), 2);
    }
}
#[cfg(test)]
mod cow_tests {
    use super::*;
    #[test]
    fn clone_then_mutate_separates_storage() {
        let first = SharedArray::from_values(vec![Value::Int(1)]);
        let mut second = first.clone();
        second.set(ArrayKey::Int(0), Value::Int(2));
        assert_eq!(first.get(&ArrayKey::Int(0)), Some(Value::Int(1)));
        assert_eq!(second.get(&ArrayKey::Int(0)), Some(Value::Int(2)));
    }
}

#[cfg(test)]
mod reference_cell_tests {
    use super::*;

    #[test]
    fn clones_share_identity_and_mutations() {
        let first = ReferenceCell::new(Value::Int(3));
        let alias = first.clone();
        let independent = ReferenceCell::new(Value::Int(3));
        assert!(first.ptr_eq(&alias));
        assert!(!first.ptr_eq(&independent));
        alias.set(Value::Int(9));
        assert_eq!(first.get(), Value::Int(9));
    }
}

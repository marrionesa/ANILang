use anilang_value::Value;
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HeapHandle {
    slot: usize,
    generation: u64,
}

#[derive(Default)]
struct Slot {
    generation: u64,
    value: Option<Value>,
}

/// Values owned by one VM request. Handles become invalid when released.
#[derive(Default)]
pub struct RequestHeap {
    slots: Vec<Slot>,
    free: Vec<usize>,
    retired: Vec<Value>,
    len: usize,
}

impl RequestHeap {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn allocate(&mut self, value: Value) -> HeapHandle {
        self.len += 1;
        if let Some(slot) = self.free.pop() {
            let entry = &mut self.slots[slot];
            entry.value = Some(value);
            HeapHandle {
                slot,
                generation: entry.generation,
            }
        } else {
            let slot = self.slots.len();
            self.slots.push(Slot {
                generation: 0,
                value: Some(value),
            });
            HeapHandle {
                slot,
                generation: 0,
            }
        }
    }

    pub fn get(&self, handle: HeapHandle) -> Option<&Value> {
        self.slots
            .get(handle.slot)
            .filter(|s| s.generation == handle.generation)?
            .value
            .as_ref()
    }

    pub fn get_mut(&mut self, handle: HeapHandle) -> Option<&mut Value> {
        self.slots
            .get_mut(handle.slot)
            .filter(|s| s.generation == handle.generation)?
            .value
            .as_mut()
    }

    pub fn release(&mut self, handle: HeapHandle) -> Option<Value> {
        let slot = self.slots.get_mut(handle.slot)?;
        if slot.generation != handle.generation {
            return None;
        }
        let value = slot.value.take()?;
        slot.generation = slot.generation.wrapping_add(1);
        self.free.push(handle.slot);
        self.len -= 1;
        self.retired.push(value.clone());
        Some(value)
    }

    pub fn len(&self) -> usize {
        self.len
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Number of backing slots allocated by this request, including reusable free slots.
    pub fn allocated_slots(&self) -> usize {
        self.slots.len()
    }
}

impl Drop for RequestHeap {
    fn drop(&mut self) {
        let mut visited = HashSet::new();
        for slot in &self.slots {
            if let Some(value) = &slot.value {
                break_reference_cycles(value, &mut visited);
            }
        }
        for value in &self.retired {
            break_reference_cycles(value, &mut visited);
        }
    }
}

fn break_reference_cycles(value: &Value, visited: &mut HashSet<usize>) {
    match value {
        Value::Reference(cell) => {
            if visited.insert(cell.identity()) {
                let inner = cell.get();
                break_reference_cycles(&inner, visited);
                cell.set(Value::Null);
            }
        }
        Value::Array(array) => {
            for item in array.values() {
                break_reference_cycles(&item, visited);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anilang_value::ReferenceCell;

    #[test]
    fn heap_handles_own_mutable_values_and_reject_released_handles() {
        let mut heap = RequestHeap::new();
        let old = heap.allocate(Value::Int(7));
        assert_eq!(heap.get(old), Some(&Value::Int(7)));
        *heap.get_mut(old).unwrap() = Value::Int(8);
        assert_eq!(heap.release(old), Some(Value::Int(8)));
        let fresh = heap.allocate(Value::Int(9));
        assert_eq!(heap.get(old), None);
        assert_eq!(heap.get(fresh), Some(&Value::Int(9)));
        assert_eq!(heap.len(), 1);
    }

    #[test]
    fn request_drop_breaks_circular_reference_graphs() {
        let mut heap = RequestHeap::new();
        let cell = ReferenceCell::new(Value::Null);
        let weak = cell.downgrade();
        cell.set(Value::Array(anilang_value::SharedArray::from_values(vec![
            Value::Reference(cell.clone()),
        ])));
        let handle = heap.allocate(Value::Reference(cell.clone()));
        drop(cell);
        assert!(weak.is_alive());
        heap.release(handle).unwrap();
        assert!(weak.is_alive());
        drop(heap);
        assert!(!weak.is_alive());
    }

    #[test]
    fn generations_prevent_stale_handles_and_heaps_are_isolated() {
        let mut first_heap = RequestHeap::new();
        let second_heap = RequestHeap::new();
        let released = first_heap.allocate(Value::Str("first".into()));
        assert_eq!(
            first_heap.release(released),
            Some(Value::Str("first".into()))
        );
        let replacement = first_heap.allocate(Value::Str("replacement".into()));
        assert_eq!(first_heap.get(released), None);
        assert_eq!(
            first_heap.get(replacement),
            Some(&Value::Str("replacement".into()))
        );
        assert_eq!(second_heap.get(replacement), None);
        assert_eq!(first_heap.len(), 1);
        assert_eq!(second_heap.len(), 0);
    }

    #[test]
    fn releasing_one_owner_does_not_destroy_shared_reference_cells() {
        let mut heap = RequestHeap::new();
        let cell = ReferenceCell::new(Value::Int(1));
        let weak = cell.downgrade();
        let first = heap.allocate(Value::Reference(cell.clone()));
        let second = heap.allocate(Value::Reference(cell.clone()));
        heap.release(first).unwrap();
        assert!(weak.is_alive());
        assert_eq!(heap.get(second), Some(&Value::Reference(cell.clone())));
        heap.release(second).unwrap();
        drop(cell);
        assert!(weak.is_alive());
        drop(heap);
        assert!(!weak.is_alive());
    }
}

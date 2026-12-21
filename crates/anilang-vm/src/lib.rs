use anilang_bytecode::{Function, Op, Unit, Value};
use anilang_memory::{HeapHandle, RequestHeap};
use anilang_value::{ArrayKey, ExceptionObject, ObjectValue, OrderedArray, SharedArray};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};
pub struct Vm {
    globals: HashMap<String, HeapHandle>,
    frames: Vec<ExecutionFrame>,
    heap: RequestHeap,
    stack: Vec<Value>,
    functions: HashMap<String, Function>,
    include_stack: Vec<PathBuf>,
    pub output: String,
    pub warnings: Vec<String>,
    instruction_limit: Option<usize>,
    instruction_count: usize,
    heap_limit: Option<usize>,
    filesystem_root: Option<PathBuf>,
    allowed_classes: Option<HashSet<String>>,
    classes: HashMap<String, anilang_bytecode::ClassDefinition>,
}
struct ExecutionFrame {
    function_name: String,
    locals: HashMap<String, HeapHandle>,
    return_pc: usize,
    stack_base: usize,
}
enum VmError {
    Runtime(String),
    Thrown(Value),
}
impl From<String> for VmError {
    fn from(message: String) -> Self {
        Self::Runtime(message)
    }
}
impl From<&str> for VmError {
    fn from(message: &str) -> Self {
        Self::Runtime(message.into())
    }
}
impl From<std::io::Error> for VmError {
    fn from(error: std::io::Error) -> Self {
        Self::Runtime(error.to_string())
    }
}
impl VmError {
    fn into_message(self) -> String {
        match self {
            Self::Runtime(message) => message,
            Self::Thrown(value) => format!("uncaught exception: {}", display(&value)),
        }
    }
}
impl Default for Vm {
    fn default() -> Self {
        Self::new()
    }
}
impl Vm {
    pub fn new() -> Self {
        Self {
            globals: HashMap::new(),
            frames: Vec::new(),
            heap: RequestHeap::new(),
            stack: Vec::new(),
            functions: HashMap::new(),
            include_stack: Vec::new(),
            output: String::new(),
            warnings: Vec::new(),
            instruction_limit: None,
            instruction_count: 0,
            heap_limit: None,
            filesystem_root: None,
            allowed_classes: None,
            classes: HashMap::new(),
        }
    }
    pub fn run(&mut self, u: &Unit) -> Result<(), String> {
        self.instruction_count = 0;
        self.warnings.clear();
        self.register_functions(&u.functions)
            .map_err(VmError::into_message)?;
        self.classes = u
            .classes
            .iter()
            .cloned()
            .map(|class| (class.name.to_ascii_lowercase(), class))
            .collect();
        self.include_stack.clear();
        if let Some(path) = &u.source_path
            && let Ok(path) = fs::canonicalize(path)
        {
            self.include_stack.push(path);
        }
        let result = self.execute_code(&u.code, &u.constants, u.source_path.clone());
        self.include_stack.clear();
        result.map(|_| ()).map_err(VmError::into_message)
    }

    pub fn set_limits(&mut self, instruction_limit: Option<usize>, heap_limit: Option<usize>) {
        self.instruction_limit = instruction_limit;
        self.heap_limit = heap_limit;
    }

    pub fn set_filesystem_root(&mut self, root: Option<PathBuf>) {
        self.filesystem_root = root;
    }

    pub fn set_allowed_classes(&mut self, classes: Option<Vec<String>>) {
        self.allowed_classes = classes.map(|classes| {
            classes
                .into_iter()
                .map(|class| class.to_ascii_lowercase())
                .collect()
        });
    }

    pub fn set_global(&mut self, name: impl Into<String>, value: Value) {
        let name = name.into();
        if let Some(handle) = self.globals.get(&name).copied()
            && let Some(slot) = self.heap.get_mut(handle)
        {
            *slot = value;
            return;
        }
        let handle = self.heap.allocate(value);
        self.globals.insert(name, handle);
    }

    pub fn heap_slots(&self) -> usize {
        self.heap.allocated_slots()
    }

    fn execute_code(
        &mut self,
        code: &[Op],
        constants: &[Value],
        source_path: Option<PathBuf>,
    ) -> Result<Option<Value>, VmError> {
        let stack_base = self.stack.len();
        let mut exception_handlers: Vec<(usize, String)> = Vec::new();
        let mut pc = 0;
        while pc < code.len() {
            self.instruction_count = self.instruction_count.saturating_add(1);
            if let Some(limit) = self.instruction_limit
                && self.instruction_count > limit
            {
                return Err(VmError::Runtime("execution limit exceeded".into()));
            }
            if let Some(limit) = self.heap_limit
                && self.heap.len() > limit
            {
                return Err(VmError::Runtime("memory limit exceeded".into()));
            }
            let op = &code[pc];
            pc += 1;
            match op {
                Op::Const(v) => self.stack.push(v.clone()),
                Op::LoadConstant(index) => self.stack.push(
                    constants
                        .get(*index)
                        .cloned()
                        .ok_or_else(|| format!("invalid constant index {index}"))?,
                ),
                Op::BuildArray(n) => {
                    let mut values = Vec::new();
                    for _ in 0..*n {
                        values.push(self.pop()?);
                    }
                    values.reverse();
                    self.stack
                        .push(Value::Array(SharedArray::from_values(values)));
                }
                Op::BuildAssocArray(keyed) => {
                    let mut entries = Vec::with_capacity(keyed.len());
                    for has_key in keyed.iter().rev() {
                        let value = self.pop()?;
                        let key = if *has_key {
                            let key = self.pop()?;
                            Some(ArrayKey::from_value(&key).unwrap_or(ArrayKey::Int(0)))
                        } else {
                            None
                        };
                        entries.push((key, value));
                    }
                    entries.reverse();
                    let mut array = OrderedArray::new();
                    for (key, value) in entries {
                        let key =
                            key.unwrap_or_else(|| ArrayKey::Int(array.next_free_integer_key()));
                        array.set(key, value)
                    }
                    self.stack.push(Value::Array(SharedArray::new(array)));
                }
                Op::Call(name, n) => {
                    let mut args = Vec::new();
                    for _ in 0..*n {
                        args.push(self.pop()?);
                    }
                    args.reverse();
                    if let Some(function) = self.functions.get(&name.to_ascii_lowercase()).cloned()
                    {
                        let ordered = args.into_iter().map(|value| (None, value)).collect();
                        let (fixed, rest) = bind_named_arguments(&function, ordered)?;
                        match self.invoke_user_function(&function, fixed, rest, pc, None) {
                            Ok(()) => {}
                            Err(VmError::Thrown(exception)) => {
                                if let Some(target) = self
                                    .dispatch_exception(&mut exception_handlers, exception.clone())
                                {
                                    pc = target;
                                    continue;
                                }
                                return Err(VmError::Thrown(exception));
                            }
                            Err(error) => return Err(error),
                        }
                        continue;
                    }
                    let name = name.rsplit('\\').next().unwrap_or(name);
                    let arg = args.pop().unwrap_or(Value::Null);
                    if name == "count" {
                        if !args.is_empty() {
                            return Err("count expects exactly 1 argument".into());
                        }
                        let count = match arg {
                            Value::Array(v) => v.len() as i64,
                            Value::Reference(cell) => match cell.get() {
                                Value::Array(v) => v.len() as i64,
                                _ => return Err("count expects an array".into()),
                            },
                            _ => return Err("count expects an array".into()),
                        };
                        self.stack.push(Value::Int(count));
                    } else if name == "strlen" {
                        if !args.is_empty() {
                            return Err("strlen expects exactly 1 argument".into());
                        }
                        let Value::Str(s) = arg else {
                            return Err("strlen expects a string".into());
                        };
                        self.stack.push(Value::Int(s.len() as i64));
                    } else if name == "strtoupper" {
                        if !args.is_empty() {
                            return Err("strtoupper expects exactly 1 argument".into());
                        }
                        let Value::Str(s) = arg else {
                            return Err("strtoupper expects a string".into());
                        };
                        self.stack.push(Value::Str(s.to_uppercase()));
                    } else if name == "strtolower" {
                        if !args.is_empty() {
                            return Err("strtolower expects exactly 1 argument".into());
                        }
                        let Value::Str(s) = arg else {
                            return Err("strtolower expects a string".into());
                        };
                        self.stack.push(Value::Str(s.to_lowercase()));
                    } else if name == "trim" {
                        if args.len() > 1 {
                            return Err("trim expects 1 or 2 arguments".into());
                        }
                        let (source, mask) = if args.is_empty() {
                            (arg, None)
                        } else {
                            let Value::Str(mask) = arg else {
                                return Err("trim character mask expects a string".into());
                            };
                            (args.pop().expect("trim source"), Some(mask))
                        };
                        let Value::Str(s) = source else {
                            return Err("trim expects a string".into());
                        };
                        let trimmed = if let Some(mask) = mask {
                            s.trim_matches(|ch| mask.contains(ch)).to_string()
                        } else {
                            s.trim().to_string()
                        };
                        self.stack.push(Value::Str(trimmed));
                    } else if name == "array_values" {
                        if !args.is_empty() {
                            return Err("array_values expects exactly 1 argument".into());
                        }
                        let Value::Array(v) = arg else {
                            return Err("array_values expects an array".into());
                        };
                        self.stack.push(Value::Array(v.array_values()));
                    } else if name == "array_keys" {
                        if !args.is_empty() {
                            return Err("array_keys expects exactly 1 argument".into());
                        }
                        let Value::Array(v) = arg else {
                            return Err("array_keys expects an array".into());
                        };
                        self.stack.push(Value::Array(SharedArray::from_values(
                            v.keys()
                                .into_iter()
                                .map(|key| match key {
                                    ArrayKey::Int(n) => Value::Int(n),
                                    ArrayKey::Str(s) => Value::Str(s),
                                })
                                .collect(),
                        )));
                    } else if name == "strpos" {
                        if args.len() != 1 && args.len() != 2 {
                            return Err("strpos expects 2 or 3 arguments".into());
                        }
                        let (needle_value, hay_value, offset) = if args.len() == 1 {
                            (arg, args.pop().expect("strpos haystack"), 0i64)
                        } else {
                            let Value::Int(offset) = arg else {
                                return Err("strpos expects an integer offset".into());
                            };
                            (
                                args.pop().expect("strpos needle"),
                                args.pop().expect("strpos haystack"),
                                offset,
                            )
                        };
                        let Value::Str(needle) = needle_value else {
                            return Err("strpos expects string arguments".into());
                        };
                        let Value::Str(hay) = hay_value else {
                            return Err("strpos expects string arguments".into());
                        };
                        let start = if offset < 0 {
                            hay.len().saturating_sub((-offset) as usize)
                        } else {
                            offset as usize
                        };
                        self.stack.push(
                            match hay.get(start..).and_then(|part| part.find(&needle)) {
                                Some(index) => Value::Int((index + start) as i64),
                                None => Value::Bool(false),
                            },
                        );
                    } else if name == "substr" {
                        if args.len() != 1 && args.len() != 2 {
                            return Err("substr expects 2 or 3 arguments".into());
                        }
                        let (start_value, length_value) = if args.len() == 1 {
                            (arg, None)
                        } else {
                            (args.pop().expect("substr start"), Some(arg))
                        };
                        let start = match start_value {
                            Value::Int(n) => n,
                            _ => return Err("substr expects an integer offset".into()),
                        };
                        let Value::Str(source) = args.remove(0) else {
                            return Err("substr expects a string".into());
                        };
                        let source_chars: Vec<_> = source.chars().collect();
                        let start = if start < 0 {
                            source_chars.len().saturating_sub((-start) as usize)
                        } else {
                            start as usize
                        };
                        let chars = source_chars.into_iter().skip(start);
                        let result = if let Some(length) = length_value {
                            let Value::Int(length) = length else {
                                return Err("substr expects an integer length".into());
                            };
                            if length < 0 {
                                let available = chars.collect::<Vec<_>>();
                                let count = available.len().saturating_sub((-length) as usize);
                                available.into_iter().take(count).collect()
                            } else {
                                chars.take(length as usize).collect()
                            }
                        } else {
                            chars.collect()
                        };
                        self.stack.push(Value::Str(result));
                    } else if name == "explode" {
                        if args.len() != 1 && args.len() != 2 {
                            return Err("explode expects 2 or 3 arguments".into());
                        }
                        let (sep_value, source, limit) = if args.len() == 1 {
                            (args.pop().expect("explode separator"), arg, None)
                        } else {
                            (
                                args.remove(0),
                                args.pop().expect("explode source"),
                                Some(arg),
                            )
                        };
                        let Value::Str(sep) = sep_value else {
                            return Err("explode expects string arguments".into());
                        };
                        let Value::Str(source) = source else {
                            return Err("explode expects string arguments".into());
                        };
                        if sep.is_empty() {
                            return Err("explode separator must not be empty".into());
                        }
                        let mut parts: Vec<_> =
                            source.split(&sep).map(|s| Value::Str(s.into())).collect();
                        if let Some(limit) = limit {
                            let Value::Int(limit) = limit else {
                                return Err("explode expects an integer limit".into());
                            };
                            if limit > 0 && parts.len() > limit as usize {
                                let tail = parts.split_off(limit as usize - 1);
                                parts.push(Value::Str(
                                    tail.into_iter()
                                        .map(|v| display(&v))
                                        .collect::<Vec<_>>()
                                        .join(&sep),
                                ));
                            } else if limit == 0 && parts.len() > 1 {
                                let tail = parts.split_off(0);
                                parts.push(Value::Str(
                                    tail.into_iter()
                                        .map(|v| display(&v))
                                        .collect::<Vec<_>>()
                                        .join(&sep),
                                ));
                            } else if limit < 0 {
                                parts.truncate(parts.len().saturating_sub((-limit) as usize));
                            }
                        }
                        self.stack
                            .push(Value::Array(SharedArray::from_values(parts)));
                    } else if name == "implode" {
                        if args.len() != 1 {
                            return Err("implode expects exactly 2 arguments".into());
                        }
                        let Value::Str(sep) = args.pop().expect("implode arity checked") else {
                            return Err("implode expects a string separator".into());
                        };
                        let Value::Array(v) = arg else {
                            return Err("implode expects an array".into());
                        };
                        let source = v.iter().map(|x| display(&x)).collect::<Vec<_>>();
                        self.stack.push(Value::Str(source.join(&sep)));
                    } else if name == "array_reverse" {
                        if args.len() > 1 {
                            return Err("array_reverse expects 1 or 2 arguments".into());
                        }
                        let (source, preserve_keys) = if args.is_empty() {
                            (arg, false)
                        } else {
                            if !matches!(arg, Value::Bool(_)) {
                                return Err("array_reverse preserve_keys expects a boolean".into());
                            }
                            (
                                args.pop().expect("array_reverse source argument"),
                                matches!(arg, Value::Bool(true)),
                            )
                        };
                        let Value::Array(mut v) = source else {
                            return Err("array_reverse expects an array".into());
                        };
                        if preserve_keys {
                            v.reverse_preserving_keys();
                        } else {
                            v.reverse_reindexing();
                        }
                        self.stack.push(Value::Array(v));
                    } else if name == "array_sum" {
                        if !args.is_empty() {
                            return Err("array_sum expects exactly 1 argument".into());
                        }
                        let Value::Array(v) = arg else {
                            return Err("array_sum expects an array".into());
                        };
                        let mut total = 0.0;
                        let mut has_float = false;
                        for value in v.iter() {
                            match value {
                                Value::Int(n) => total += n as f64,
                                Value::Float(n) => {
                                    total += n;
                                    has_float = true;
                                }
                                Value::Str(s) => total += s.trim().parse::<f64>().unwrap_or(0.0),
                                Value::Bool(value) => total += if value { 1.0 } else { 0.0 },
                                Value::Null => {}
                                _ => {}
                            }
                        }
                        self.stack.push(if has_float {
                            Value::Float(total)
                        } else {
                            Value::Int(total as i64)
                        });
                    } else if name == "array_product" {
                        if !args.is_empty() {
                            return Err("array_product expects exactly 1 argument".into());
                        }
                        let Value::Array(v) = arg else {
                            return Err("array_product expects an array".into());
                        };
                        let mut product = 1.0;
                        let mut has_float = false;
                        for value in v.iter() {
                            match value {
                                Value::Int(n) => product *= n as f64,
                                Value::Float(n) => {
                                    product *= n;
                                    has_float = true;
                                }
                                Value::Str(s) => product *= s.trim().parse::<f64>().unwrap_or(0.0),
                                Value::Bool(value) => product *= if value { 1.0 } else { 0.0 },
                                Value::Null => product = 0.0,
                                _ => {}
                            }
                        }
                        self.stack.push(if has_float {
                            Value::Float(product)
                        } else {
                            Value::Int(product as i64)
                        });
                    } else if name == "array_unique" {
                        if args.len() > 1 {
                            return Err("array_unique expects 1 or 2 arguments".into());
                        }
                        let source = if args.is_empty() {
                            arg
                        } else {
                            if !matches!(arg, Value::Int(_)) {
                                return Err("array_unique flags expects an integer".into());
                            }
                            args.pop().expect("array_unique source argument")
                        };
                        let Value::Array(v) = source else {
                            return Err("array_unique expects an array".into());
                        };
                        let mut out = OrderedArray::new();
                        for key in v.keys() {
                            let Some(x) = v.get(&key) else { continue };
                            if !out.values().any(|y| display(y) == display(&x)) {
                                out.set(key, x);
                            }
                        }
                        self.stack.push(Value::Array(SharedArray::new(out)));
                    } else if name == "array_pop" {
                        if !args.is_empty() {
                            return Err("array_pop expects exactly 1 argument".into());
                        }
                        let Value::Array(mut v) = arg else {
                            return Err("array_pop expects an array".into());
                        };
                        self.stack.push(v.pop().unwrap_or(Value::Null));
                    } else if name == "array_push" {
                        if args.is_empty() {
                            return Err("array_push expects an array and at least one value".into());
                        }
                        let source = args.remove(0);
                        let Value::Array(mut array) = source else {
                            return Err("array_push expects an array as the first argument".into());
                        };
                        let mut values = args;
                        values.push(arg);
                        array.extend(values);
                        self.stack.push(Value::Int(array.len() as i64));
                    } else if name == "array_shift" {
                        if !args.is_empty() {
                            return Err("array_shift expects exactly 1 argument".into());
                        }
                        let Value::Array(mut array) = arg else {
                            return Err("array_shift expects an array".into());
                        };
                        self.stack.push(array.shift_php().unwrap_or(Value::Null));
                    } else if name == "array_unshift" {
                        if args.is_empty() {
                            return Err(
                                "array_unshift expects an array and at least one value".into()
                            );
                        }
                        let source = args.remove(0);
                        let Value::Array(mut array) = source else {
                            return Err(
                                "array_unshift expects an array as the first argument".into()
                            );
                        };
                        let mut values = args;
                        values.push(arg);
                        array.unshift_php(values);
                        self.stack.push(Value::Int(array.len() as i64));
                    } else if name == "isset" {
                        if args.is_empty() {
                            return Err("isset expects at least 1 argument".into());
                        }
                        self.stack.push(Value::Bool(!matches!(arg, Value::Null)));
                    } else if name == "empty" {
                        if !args.is_empty() {
                            return Err("empty expects exactly 1 argument".into());
                        }
                        self.stack.push(Value::Bool(!truthy(&arg)));
                    } else if name == "is_string" {
                        if !args.is_empty() {
                            return Err("is_string expects exactly 1 argument".into());
                        }
                        self.stack.push(Value::Bool(matches!(arg, Value::Str(_))));
                    } else if name == "is_int" {
                        if !args.is_empty() {
                            return Err("is_int expects exactly 1 argument".into());
                        }
                        self.stack.push(Value::Bool(matches!(arg, Value::Int(_))));
                    } else if name == "is_float" {
                        if !args.is_empty() {
                            return Err("is_float expects exactly 1 argument".into());
                        }
                        self.stack.push(Value::Bool(matches!(arg, Value::Float(_))));
                    } else if name == "array_merge" {
                        let mut out = OrderedArray::new();
                        for value in args.into_iter().chain(std::iter::once(arg)) {
                            let Value::Array(v) = value else {
                                return Err("array_merge expects arrays".into());
                            };
                            out.merge(v.snapshot());
                        }
                        self.stack.push(Value::Array(SharedArray::new(out)));
                    } else if name == "array_key_exists" {
                        if args.len() != 1 {
                            return Err("array_key_exists expects 2 arguments".into());
                        }
                        let key = ArrayKey::from_value(&args[0]);
                        let Value::Array(v) = arg else {
                            return Err(
                                "array_key_exists expects an array as the second argument".into()
                            );
                        };
                        self.stack
                            .push(Value::Bool(key.is_some_and(|key| v.get(&key).is_some())));
                    } else if name == "in_array" {
                        if args.is_empty() || args.len() > 2 {
                            return Err("in_array expects 2 or 3 arguments".into());
                        }
                        let needle = args.remove(0);
                        let (source, strict) = if args.is_empty() {
                            (arg, false)
                        } else {
                            if !matches!(arg, Value::Bool(_)) {
                                return Err("in_array strict expects a boolean".into());
                            }
                            (
                                args.pop().expect("in_array array argument"),
                                matches!(arg, Value::Bool(true)),
                            )
                        };
                        let Value::Array(v) = source else {
                            return Err("in_array expects an array as the second argument".into());
                        };
                        self.stack.push(Value::Bool(v.iter().any(|x| {
                            if strict {
                                std::mem::discriminant(&x) == std::mem::discriminant(&needle)
                                    && display(&x) == display(&needle)
                            } else {
                                display(&x) == display(&needle)
                            }
                        })));
                    } else if name == "array_slice" {
                        let (source, offset_value, length_value, preserve_keys) = if args.len() == 1
                        {
                            (args.pop().expect("array_slice source"), arg, None, false)
                        } else if args.len() == 2 {
                            (
                                args.remove(0),
                                args.pop().expect("array_slice offset"),
                                Some(arg),
                                false,
                            )
                        } else if args.len() == 3 {
                            if !matches!(arg, Value::Bool(_)) {
                                return Err("array_slice preserve_keys expects a boolean".into());
                            }
                            let preserve = matches!(arg, Value::Bool(true));
                            (
                                args.remove(0),
                                args.remove(0),
                                Some(args.pop().expect("array_slice length")),
                                preserve,
                            )
                        } else {
                            return Err("array_slice expects 2 to 4 arguments".into());
                        };
                        let offset = match offset_value {
                            Value::Int(n) => n,
                            _ => return Err("array_slice expects an integer offset".into()),
                        };
                        let Value::Array(v) = source else {
                            return Err("array_slice expects an array".into());
                        };
                        let start = if offset < 0 {
                            v.len().saturating_sub((-offset) as usize)
                        } else {
                            offset as usize
                        };
                        let sliced = if let Some(length_value) = length_value {
                            let Value::Int(length) = length_value else {
                                return Err("array_slice expects an integer length".into());
                            };
                            let available = v.len().saturating_sub(start);
                            let count = if length < 0 {
                                available.saturating_sub((-length) as usize)
                            } else {
                                length as usize
                            };
                            if preserve_keys {
                                v.slice_preserving_keys(start, count)
                            } else {
                                v.slice_values_len(start, count)
                            }
                        } else {
                            v.slice_values(start)
                        };
                        self.stack.push(Value::Array(sliced));
                    } else if name == "str_replace" {
                        if args.len() != 2 {
                            return Err("str_replace expects 3 arguments".into());
                        }
                        let Value::Str(search) = args[0].clone() else {
                            return Err("str_replace expects string arguments".into());
                        };
                        let Value::Str(replace) = args[1].clone() else {
                            return Err("str_replace expects string arguments".into());
                        };
                        let Value::Str(subject) = arg else {
                            return Err("str_replace expects string arguments".into());
                        };
                        self.stack
                            .push(Value::Str(subject.replace(&search, &replace)));
                    } else if name == "sprintf" {
                        if args.is_empty() {
                            return Err("sprintf expects a format string".into());
                        }
                        args.push(arg);
                        let Value::Str(format) = args.first().cloned().unwrap_or(Value::Null)
                        else {
                            return Err("sprintf expects a format string".into());
                        };
                        let mut out = format;
                        for value in args.into_iter().skip(1) {
                            if let Some(pos) = out.find("%s").or_else(|| out.find("%d")) {
                                out.replace_range(pos..pos + 2, &display(&value));
                            }
                        }
                        self.stack.push(Value::Str(out));
                    } else if name == "json_encode" {
                        self.stack.push(Value::Str(json_encode(&arg)));
                    } else if name == "json_decode" {
                        self.stack.push(json_decode(&arg));
                    } else if name == "json_last_error" {
                        if !args.is_empty() || !matches!(arg, Value::Null) {
                            return Err("json_last_error expects no arguments".into());
                        }
                        self.stack.push(Value::Int(0));
                    } else if name == "json_last_error_msg" {
                        if !args.is_empty() || !matches!(arg, Value::Null) {
                            return Err("json_last_error_msg expects no arguments".into());
                        }
                        self.stack.push(Value::Str("No error".into()));
                    } else if name == "print_r" {
                        self.stack.push(Value::Str(print_r(&arg)));
                    } else if name == "var_dump" {
                        self.stack.push(Value::Str(var_dump(&arg)));
                    } else if name == "is_bool" {
                        if !args.is_empty() {
                            return Err("is_bool expects exactly 1 argument".into());
                        }
                        self.stack.push(Value::Bool(matches!(arg, Value::Bool(_))));
                    } else if name == "is_array" {
                        if !args.is_empty() {
                            return Err("is_array expects exactly 1 argument".into());
                        }
                        self.stack.push(Value::Bool(matches!(arg, Value::Array(_))));
                    } else if name == "is_object" {
                        if !args.is_empty() {
                            return Err("is_object expects exactly 1 argument".into());
                        }
                        self.stack.push(Value::Bool(matches!(
                            arg,
                            Value::Exception(_) | Value::Object(_)
                        )));
                    } else if name == "is_null" {
                        if !args.is_empty() {
                            return Err("is_null expects exactly 1 argument".into());
                        }
                        self.stack.push(Value::Bool(matches!(arg, Value::Null)));
                    } else if name == "is_resource" {
                        if !args.is_empty() {
                            return Err("is_resource expects exactly 1 argument".into());
                        }
                        self.stack
                            .push(Value::Bool(matches!(arg, Value::Resource(_))));
                    } else if name == "gettype" {
                        if !args.is_empty() {
                            return Err("gettype expects exactly 1 argument".into());
                        }
                        self.stack
                            .push(Value::Str(anilang_php_compat::type_name(&arg).into()));
                    } else {
                        return Err(format!("unknown function {name}").into());
                    }
                }
                Op::CallNamed(name, parameter_names) => {
                    let mut values = Vec::with_capacity(parameter_names.len());
                    for _ in parameter_names {
                        values.push(self.pop()?);
                    }
                    values.reverse();
                    let Some(function) = self.functions.get(&name.to_ascii_lowercase()).cloned()
                    else {
                        return Err(format!(
                            "named arguments are not supported for native or unknown function {name}"
                        )
                        .into());
                    };
                    let (args, rest) = bind_named_arguments(
                        &function,
                        parameter_names.iter().cloned().zip(values).collect(),
                    )?;
                    match self.invoke_user_function(&function, args, rest, pc, None) {
                        Ok(()) => {}
                        Err(VmError::Thrown(exception)) => {
                            if let Some(target) =
                                self.dispatch_exception(&mut exception_handlers, exception.clone())
                            {
                                pc = target;
                                continue;
                            }
                            return Err(VmError::Thrown(exception));
                        }
                        Err(error) => return Err(error),
                    }
                }
                Op::Include { required } => {
                    let requested = PathBuf::from(display(&self.pop()?));
                    let mut resolved = if requested.is_absolute() {
                        requested.clone()
                    } else if let Some(parent) = source_path.as_deref().and_then(Path::parent) {
                        parent.join(&requested)
                    } else {
                        std::env::current_dir()?.join(&requested)
                    };
                    if !resolved.exists() && !requested.is_absolute() {
                        let cwd_candidate = std::env::current_dir()?.join(&requested);
                        if cwd_candidate.exists() {
                            resolved = cwd_candidate;
                        }
                    }
                    let canonical = match fs::canonicalize(&resolved) {
                        Ok(path) => path,
                        Err(error) if !required && error.kind() == std::io::ErrorKind::NotFound => {
                            self.warnings.push(format!(
                                "include(): failed to open '{}'",
                                resolved.display()
                            ));
                            self.stack.push(Value::Bool(false));
                            continue;
                        }
                        Err(error) => {
                            return Err(
                                format!("cannot include {}: {error}", resolved.display()).into()
                            );
                        }
                    };
                    if let Some(root) = &self.filesystem_root {
                        let canonical_root = fs::canonicalize(root)?;
                        if !canonical.starts_with(&canonical_root) {
                            return Err(format!(
                                "include path is outside the configured root: {}",
                                canonical.display()
                            )
                            .into());
                        }
                    }
                    if self.include_stack.contains(&canonical) {
                        return Err(
                            format!("recursive include detected: {}", canonical.display()).into(),
                        );
                    }
                    let source = fs::read_to_string(&canonical)?;
                    let included = anilang_compiler::compile_file(&source, &canonical)?;
                    self.register_functions(&included.functions)?;
                    self.include_stack.push(canonical);
                    let included_result = self.execute_code(
                        &included.code,
                        &included.constants,
                        included.source_path.clone(),
                    );
                    self.include_stack.pop();
                    self.stack.push(included_result?.unwrap_or(Value::Int(1)));
                }
                Op::ArrayGet => {
                    let index = self.pop()?;
                    let array = self.pop()?;
                    match array {
                        Value::Array(v) => {
                            let key = ArrayKey::from_value(&index).unwrap_or(ArrayKey::Int(-1));
                            self.stack
                                .push(v.get(&key).unwrap_or(Value::Null).deref_reference())
                        }
                        _ => self.stack.push(Value::Null),
                    }
                }
                Op::PropertyGet(name) => {
                    let object = self.pop()?;
                    match object {
                        Value::Object(object) => self
                            .stack
                            .push(object.get_property(name).unwrap_or(Value::Null)),
                        Value::Reference(cell) => {
                            let value = cell.get();
                            if let Value::Object(object) = value {
                                self.stack
                                    .push(object.get_property(name).unwrap_or(Value::Null));
                            } else {
                                return Err("property access expects an object".into());
                            }
                        }
                        _ => return Err("property access expects an object".into()),
                    }
                }
                Op::PropertySet(name) => {
                    let value = self.pop()?;
                    let object = self.pop()?;
                    match object {
                        Value::Object(mut object) => {
                            object.set_property(name, value);
                            self.stack.push(Value::Object(object));
                        }
                        _ => return Err("property assignment expects an object".into()),
                    }
                }
                Op::MethodCall(method, count) => {
                    let mut args = Vec::new();
                    for _ in 0..*count {
                        args.push(self.pop()?);
                    }
                    args.reverse();
                    let object = self.pop()?;
                    let receiver = object.clone();
                    let class = match object {
                        Value::Object(object) => object.class,
                        Value::Reference(cell) => match cell.get() {
                            Value::Object(object) => object.class,
                            _ => return Err("method call expects an object".into()),
                        },
                        _ => return Err("method call expects an object".into()),
                    };
                    let function = self.resolve_method(&class, method)?;
                    let ordered = args.into_iter().map(|value| (None, value)).collect();
                    let (fixed, rest) = bind_named_arguments(&function, ordered)?;
                    self.invoke_user_function(&function, fixed, rest, pc, Some(receiver))?;
                }
                Op::ArraySet => {
                    let value = self.pop()?;
                    let index = self.pop()?;
                    let array = self.pop()?;
                    let key = ArrayKey::from_value(&index).unwrap_or(ArrayKey::Int(-1));
                    self.stack.push(set_value_index(array, key, value)?);
                }
                Op::ArrayUnset(name) => {
                    let key = self.pop()?;
                    let Some(array_handle) = self.current_vars().get(name).copied() else {
                        continue;
                    };
                    let Some(value) = self.heap.get(array_handle).cloned() else {
                        continue;
                    };
                    if let Some(key) = ArrayKey::from_value(&key) {
                        let updated = unset_array_key(value, &key);
                        *self.heap.get_mut(array_handle).expect("live array handle") = updated;
                    }
                }
                Op::BindElementReference(array_name, source_name) => {
                    let index = self.pop()?;
                    let key = ArrayKey::from_value(&index).unwrap_or(ArrayKey::Int(-1));
                    let source_handle = self.current_vars().get(source_name).copied();
                    let source_value = source_handle
                        .and_then(|h| self.heap.get(h))
                        .cloned()
                        .unwrap_or(Value::Null);
                    let cell = match source_value {
                        Value::Reference(cell) => cell,
                        value => {
                            let cell = anilang_value::ReferenceCell::new(value);
                            if let Some(handle) = source_handle {
                                *self.heap.get_mut(handle).expect("live variable handle") =
                                    Value::Reference(cell.clone());
                            } else {
                                let handle = self.heap.allocate(Value::Reference(cell.clone()));
                                self.current_vars_mut().insert(source_name.clone(), handle);
                            }
                            cell
                        }
                    };
                    let array_handle = self
                        .current_vars()
                        .get(array_name)
                        .copied()
                        .ok_or_else(|| format!("undefined array variable ${array_name}"))?;
                    let container = self
                        .heap
                        .get(array_handle)
                        .cloned()
                        .ok_or("invalid array variable handle")?;
                    let updated = set_value_index(container, key, Value::Reference(cell))?;
                    *self.heap.get_mut(array_handle).expect("live array handle") = updated;
                }
                Op::BindDestructurePath(array_name, depth, target_name) => {
                    let mut keys = Vec::with_capacity(*depth);
                    for _ in 0..*depth {
                        let index = self.pop()?;
                        keys.push(
                            ArrayKey::from_value(&index)
                                .ok_or("invalid array key in reference destructuring")?,
                        );
                    }
                    keys.reverse();
                    let array_handle = self
                        .current_vars()
                        .get(array_name)
                        .copied()
                        .ok_or_else(|| format!("undefined array variable ${array_name}"))?;
                    let container = self
                        .heap
                        .get(array_handle)
                        .cloned()
                        .ok_or("invalid array variable handle")?;
                    let (updated, cell) = bind_reference_path(container, &keys)?;
                    *self.heap.get_mut(array_handle).expect("live array handle") = updated;
                    if let Some(old) = self.current_vars_mut().remove(target_name) {
                        self.heap.release(old);
                    }
                    let handle = self.heap.allocate(Value::Reference(cell));
                    self.current_vars_mut().insert(target_name.clone(), handle);
                }
                Op::BindForeachElementReference(array_name, variable_name) => {
                    let key_value = self.pop()?;
                    let key = ArrayKey::from_value(&key_value)
                        .ok_or("invalid array key in by-reference foreach")?;
                    let array_handle = self
                        .current_vars()
                        .get(array_name)
                        .copied()
                        .ok_or_else(|| format!("undefined array variable ${array_name}"))?;
                    let container = self
                        .heap
                        .get(array_handle)
                        .cloned()
                        .ok_or("invalid array variable handle")?;
                    let value = get_array_key(&container, &key)
                        .ok_or("cannot iterate non-array by reference")?;
                    let cell = match value {
                        Value::Reference(cell) => cell,
                        value => anilang_value::ReferenceCell::new(value),
                    };
                    let updated = set_value_index(container, key, Value::Reference(cell.clone()))?;
                    *self.heap.get_mut(array_handle).expect("live array handle") = updated;
                    if let Some(old) = self.current_vars_mut().remove(variable_name) {
                        self.heap.release(old);
                    }
                    let handle = self.heap.allocate(Value::Reference(cell));
                    self.current_vars_mut()
                        .insert(variable_name.clone(), handle);
                }
                Op::ArrayPop(name) => {
                    let value = match self
                        .current_vars()
                        .get(name)
                        .copied()
                        .and_then(|h| self.heap.get_mut(h))
                    {
                        Some(Value::Array(a)) => a.pop().unwrap_or(Value::Null),
                        Some(_) => {
                            return Err(
                                format!("array_pop expects an array variable: {name}").into()
                            );
                        }
                        None => return Err(format!("array_pop variable not found: {name}").into()),
                    };
                    self.stack.push(value);
                }
                Op::ArrayPush(name, n) => {
                    let mut values = Vec::new();
                    for _ in 0..*n {
                        values.push(self.pop()?);
                    }
                    values.reverse();
                    let handle = self.current_vars().get(name).copied();
                    let len = match handle.and_then(|h| self.heap.get_mut(h)) {
                        Some(Value::Array(a)) => {
                            a.extend(values);
                            a.len() as i64
                        }
                        Some(_) => {
                            return Err(
                                format!("array_push expects an array variable: {name}").into()
                            );
                        }
                        None => return Err(format!("array_push variable not found: {name}").into()),
                    };
                    self.stack.push(Value::Int(len));
                }
                Op::ArrayShift(name) => {
                    let value = match self
                        .current_vars()
                        .get(name)
                        .copied()
                        .and_then(|h| self.heap.get_mut(h))
                    {
                        Some(Value::Array(a)) => a.shift_php().unwrap_or(Value::Null),
                        Some(_) => {
                            return Err(
                                format!("array_shift expects an array variable: {name}").into()
                            );
                        }
                        None => {
                            return Err(format!("array_shift variable not found: {name}").into());
                        }
                    };
                    self.stack.push(value);
                }
                Op::ArrayUnshift(name, n) => {
                    let mut values = Vec::new();
                    for _ in 0..*n {
                        values.push(self.pop()?)
                    }
                    values.reverse();
                    let handle = self.current_vars().get(name).copied();
                    let len = match handle.and_then(|h| self.heap.get_mut(h)) {
                        Some(Value::Array(a)) => {
                            a.unshift_php(values);
                            a.len() as i64
                        }
                        Some(_) => {
                            return Err(
                                format!("array_unshift expects an array variable: {name}").into()
                            );
                        }
                        None => {
                            return Err(format!("array_unshift variable not found: {name}").into());
                        }
                    };
                    self.stack.push(Value::Int(len));
                }
                Op::Load(n) => self.stack.push(
                    self.current_vars()
                        .get(n)
                        .and_then(|h| self.heap.get(*h))
                        .cloned()
                        .unwrap_or(Value::Null)
                        .deref_reference(),
                ),
                Op::Store(n) => {
                    let v = self.pop()?;
                    if let Some(old) = self.current_vars().get(n).copied() {
                        if let Some(Value::Reference(cell)) = self.heap.get(old) {
                            cell.set(v);
                            continue;
                        }
                        self.current_vars_mut().remove(n);
                        self.heap.release(old);
                    }
                    let handle = self.heap.allocate(v);
                    self.current_vars_mut().insert(n.clone(), handle);
                }
                Op::Unset(name) => {
                    if let Some(handle) = self.current_vars_mut().remove(name) {
                        self.heap.release(handle);
                    }
                }
                Op::BindReference(destination, source) => {
                    if destination == source {
                        continue;
                    }
                    let source_handle = self.current_vars().get(source).copied();
                    let source_value = source_handle
                        .and_then(|h| self.heap.get(h))
                        .cloned()
                        .unwrap_or(Value::Null);
                    let cell = match source_value {
                        Value::Reference(cell) => cell,
                        value => {
                            let cell = anilang_value::ReferenceCell::new(value);
                            if let Some(handle) = source_handle {
                                *self.heap.get_mut(handle).expect("live variable handle") =
                                    Value::Reference(cell.clone());
                            } else {
                                let handle = self.heap.allocate(Value::Reference(cell.clone()));
                                self.current_vars_mut().insert(source.clone(), handle);
                            }
                            cell
                        }
                    };
                    if let Some(old) = self.current_vars_mut().remove(destination) {
                        self.heap.release(old);
                    }
                    let handle = self.heap.allocate(Value::Reference(cell));
                    self.current_vars_mut().insert(destination.clone(), handle);
                }
                Op::Add
                | Op::Sub
                | Op::Mul
                | Op::Div
                | Op::Concat
                | Op::Equal
                | Op::Less
                | Op::Greater
                | Op::NotEqual => {
                    let b = self.pop()?;
                    let a = self.pop()?;
                    self.stack.push(bin(op, a, b)?);
                }
                Op::StrictEqual => {
                    let right = self.pop()?;
                    let left = self.pop()?;
                    self.stack.push(Value::Bool(strict_equal(&left, &right)));
                }
                Op::Dup => {
                    let value = self
                        .stack
                        .last()
                        .cloned()
                        .ok_or("Anilang VM stack underflow")?;
                    self.stack.push(value);
                }
                Op::And | Op::Or => {
                    let b = self.pop()?;
                    let a = self.pop()?;
                    let result = if matches!(op, Op::And) {
                        truthy(&a) && truthy(&b)
                    } else {
                        truthy(&a) || truthy(&b)
                    };
                    self.stack.push(Value::Bool(result));
                }
                Op::JumpIfFalse(target) => {
                    let v = self.pop()?;
                    if !truthy(&v) {
                        pc = *target;
                        continue;
                    }
                }
                Op::JumpIfNotNull(target) => {
                    let Some(value) = self.stack.last() else {
                        return Err("stack underflow in null coalescing jump".into());
                    };
                    let is_null = match value {
                        Value::Null => true,
                        Value::Reference(cell) => matches!(cell.get(), Value::Null),
                        _ => false,
                    };
                    if is_null {
                        self.pop()?;
                    } else {
                        pc = *target;
                        continue;
                    }
                }
                Op::IsEmpty => {
                    let value = self.pop()?;
                    self.stack.push(Value::Bool(!truthy(&value)));
                }
                Op::Jump(target) => {
                    pc = *target;
                    continue;
                }
                Op::JumpTable(cases, default) => {
                    let subject = self.pop()?;
                    pc = cases
                        .iter()
                        .find(|(value, _)| display(value) == display(&subject))
                        .map(|(_, target)| *target)
                        .unwrap_or(*default);
                    continue;
                }
                Op::JumpIfExceptionType {
                    variable,
                    exception_type,
                    target,
                } => {
                    let caught = self
                        .current_vars()
                        .get(variable)
                        .and_then(|handle| self.heap.get(*handle));
                    if matches!(caught, Some(Value::Exception(value)) if exception_matches(value, exception_type.as_deref()))
                    {
                        pc = *target;
                        continue;
                    }
                }
                Op::PushExceptionHandler { target, variable } => {
                    exception_handlers.push((*target, variable.clone()));
                }
                Op::PopExceptionHandler => {
                    exception_handlers
                        .pop()
                        .ok_or("exception handler stack underflow")?;
                }
                Op::Throw => {
                    let exception = self.pop()?;
                    if !matches!(&exception, Value::Exception(_)) {
                        return Err("Can only throw objects".into());
                    }
                    if let Some(target) =
                        self.dispatch_exception(&mut exception_handlers, exception.clone())
                    {
                        pc = target;
                        continue;
                    }
                    return Err(VmError::Thrown(exception));
                }
                Op::MakeException(class) => {
                    if let Some(allowed) = &self.allowed_classes
                        && !allowed.contains(&class.to_ascii_lowercase())
                    {
                        return Err(format!("class {class} is not allowed").into());
                    }
                    let message = self.pop()?;
                    self.stack.push(Value::Exception(ExceptionObject {
                        class: class.clone(),
                        message: display(&message),
                    }));
                }
                Op::MakeObject(class, count) => {
                    let mut args = Vec::new();
                    for _ in 0..*count {
                        args.push(self.pop()?);
                    }
                    args.reverse();
                    let mut object = ObjectValue::new(class.clone());
                    self.apply_class_properties(class, &mut object, &mut HashSet::new());
                    let receiver = Value::Object(object.clone());
                    let constructor_name = format!("{}::__construct", class).to_ascii_lowercase();
                    if let Some(function) =
                        self.functions.get(&constructor_name).cloned().or_else(|| {
                            self.functions
                                .values()
                                .find(|function| {
                                    function
                                        .name
                                        .to_ascii_lowercase()
                                        .ends_with("::__construct")
                                })
                                .cloned()
                        })
                    {
                        let ordered = args.into_iter().map(|value| (None, value)).collect();
                        let (fixed, rest) = bind_named_arguments(&function, ordered)?;
                        self.invoke_user_function(&function, fixed, rest, pc, Some(receiver))?;
                        let _ = self.pop()?;
                    }
                    self.stack.push(Value::Object(object));
                }
                Op::Echo | Op::Print => {
                    let v = self.pop()?;
                    self.output.push_str(&display(&v));
                    if matches!(op, Op::Print) {
                        self.output.push('\n')
                    }
                }
                Op::Pop => {
                    self.pop()?;
                }
                Op::Return => {
                    return Ok(if self.stack.len() > stack_base {
                        self.stack.pop()
                    } else {
                        None
                    });
                }
            }
        }
        Ok(None)
    }

    fn apply_class_properties(
        &self,
        class: &str,
        object: &mut ObjectValue,
        visited: &mut HashSet<String>,
    ) {
        let key = class.to_ascii_lowercase();
        if !visited.insert(key.clone()) {
            return;
        }
        let Some(definition) = self.classes.get(&key) else {
            return;
        };
        if let Some(parent) = &definition.extends {
            self.apply_class_properties(parent, object, visited);
        }
        for (name, value) in &definition.properties {
            object.set_property(name.clone(), value.clone());
        }
    }

    fn resolve_method(&self, class: &str, method: &str) -> Result<Function, VmError> {
        let mut current = Some(class.to_string());
        let mut visited = HashSet::new();
        while let Some(class) = current {
            if !visited.insert(class.to_ascii_lowercase()) {
                break;
            }
            let name = format!("{}::{}", class, method).to_ascii_lowercase();
            if let Some(function) = self.functions.get(&name) {
                return Ok(function.clone());
            }
            current = self
                .classes
                .get(&class.to_ascii_lowercase())
                .and_then(|definition| definition.extends.clone());
        }
        Err(format!("unknown method {class}->{method}").into())
    }

    fn invoke_user_function(
        &mut self,
        function: &Function,
        args: Vec<Value>,
        variadic_value: Option<Value>,
        return_pc: usize,
        receiver: Option<Value>,
    ) -> Result<(), VmError> {
        let stack_base = self.stack.len();
        let mut frame = ExecutionFrame {
            function_name: function.name.clone(),
            locals: HashMap::new(),
            return_pc,
            stack_base,
        };
        for (name, value) in function.params.iter().take(args.len()).zip(args) {
            let handle = self.heap.allocate(value);
            frame.locals.insert(name.clone(), handle);
        }
        if let Some(receiver) = receiver {
            let handle = self.heap.allocate(receiver);
            frame.locals.insert("this".into(), handle);
        }
        if function.variadic {
            let name = function
                .params
                .last()
                .expect("variadic functions have a variadic parameter");
            let handle = self.heap.allocate(
                variadic_value
                    .unwrap_or_else(|| Value::Array(SharedArray::new(OrderedArray::new()))),
            );
            frame.locals.insert(name.clone(), handle);
        }
        self.frames.push(frame);
        let result = self.execute_code(
            &function.code,
            &function.constants,
            function.source_path.clone(),
        );
        let result = result.map_err(|error| match error {
            VmError::Runtime(message) => {
                let location = function
                    .source_path
                    .as_ref()
                    .map(|path| format!(" ({})", path.display()))
                    .unwrap_or_default();
                VmError::Runtime(format!(
                    "{message}\n  at function {}{}",
                    function.name, location
                ))
            }
            other => other,
        });
        let frame = self.frames.pop().expect("function frame is active");
        for handle in frame.locals.into_values() {
            self.heap.release(handle);
        }
        self.stack.truncate(frame.stack_base);
        let _resume_at = frame.return_pc;
        let _function_name = frame.function_name;
        self.stack.push(result?.unwrap_or(Value::Null));
        Ok(())
    }

    fn dispatch_exception(
        &mut self,
        handlers: &mut Vec<(usize, String)>,
        exception: Value,
    ) -> Option<usize> {
        let (target, variable) = handlers.pop()?;
        if let Some(old) = self.current_vars_mut().remove(&variable) {
            self.heap.release(old);
        }
        let handle = self.heap.allocate(exception);
        self.current_vars_mut().insert(variable, handle);
        Some(target)
    }

    fn register_functions(&mut self, functions: &[Function]) -> Result<(), VmError> {
        for function in functions {
            let key = function.name.to_ascii_lowercase();
            if self.functions.contains_key(&key) {
                return Err(format!("cannot redeclare function {}", function.name).into());
            }
            self.functions.insert(key, function.clone());
        }
        Ok(())
    }

    fn current_vars(&self) -> &HashMap<String, HeapHandle> {
        self.frames
            .last()
            .map(|frame| &frame.locals)
            .unwrap_or(&self.globals)
    }

    fn current_vars_mut(&mut self) -> &mut HashMap<String, HeapHandle> {
        self.frames
            .last_mut()
            .map(|frame| &mut frame.locals)
            .unwrap_or(&mut self.globals)
    }
    fn pop(&mut self) -> Result<Value, String> {
        self.stack
            .pop()
            .ok_or_else(|| "Anilang VM stack underflow".into())
    }
}
fn display(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::Bool(b) => {
            if *b {
                "1".into()
            } else {
                String::new()
            }
        }
        Value::Int(n) => n.to_string(),
        Value::Float(n) => n.to_string(),
        Value::Str(s) => s.clone(),
        Value::Array(_) => "Array".into(),
        Value::Reference(r) => display(&r.get()),
        Value::Exception(exception) => format!("{}: {}", exception.class, exception.message),
        Value::Resource(handle) => format!("Resource({handle})"),
        Value::Object(object) => format!("{} Object", object.class),
    }
}
fn set_value_index(container: Value, key: ArrayKey, value: Value) -> Result<Value, String> {
    match container {
        Value::Array(mut array) => {
            array.set(key, value);
            Ok(Value::Array(array))
        }
        Value::Reference(cell) => {
            let updated = set_value_index(cell.get(), key, value)?;
            cell.set(updated);
            Ok(Value::Reference(cell))
        }
        Value::Null => {
            let mut array = SharedArray::new(OrderedArray::new());
            array.set(key, value);
            Ok(Value::Array(array))
        }
        _ => Err("cannot bind an element on a non-array".into()),
    }
}

fn bind_reference_path(
    container: Value,
    path: &[ArrayKey],
) -> Result<(Value, anilang_value::ReferenceCell), String> {
    let Some((key, rest)) = path.split_first() else {
        return Err("empty reference path".into());
    };
    match container {
        Value::Array(mut array) if rest.is_empty() => {
            let value = array.get(key).unwrap_or(Value::Null);
            let cell = match value {
                Value::Reference(cell) => return Ok((Value::Array(array), cell)),
                value => anilang_value::ReferenceCell::new(value),
            };
            array.set(key.clone(), Value::Reference(cell.clone()));
            Ok((Value::Array(array), cell))
        }
        Value::Array(mut array) => {
            let child = array.get(key).unwrap_or(Value::Null);
            let child_was_reference = matches!(child, Value::Reference(_));
            let (updated_child, cell) = bind_reference_path(child, rest)?;
            if !child_was_reference {
                array.set(key.clone(), updated_child);
            }
            Ok((Value::Array(array), cell))
        }
        Value::Reference(reference) => {
            let (updated, cell) = bind_reference_path(reference.get(), path)?;
            reference.set(updated);
            Ok((Value::Reference(reference), cell))
        }
        Value::Null => {
            bind_reference_path(Value::Array(SharedArray::new(OrderedArray::new())), path)
        }
        _ => Err("cannot bind a destructuring reference through a non-array value".into()),
    }
}
fn unset_array_key(container: Value, key: &ArrayKey) -> Value {
    match container {
        Value::Array(mut array) => {
            array.remove(key);
            Value::Array(array)
        }
        Value::Reference(cell) => {
            cell.set(unset_array_key(cell.get(), key));
            Value::Reference(cell)
        }
        other => other,
    }
}
fn get_array_key(container: &Value, key: &ArrayKey) -> Option<Value> {
    match container {
        Value::Array(array) => array.get(key),
        Value::Reference(cell) => get_array_key(&cell.get(), key),
        _ => None,
    }
}
fn bin(op: &Op, a: Value, b: Value) -> Result<Value, String> {
    match op {
        Op::Concat => Ok(Value::Str(format!("{}{}", display(&a), display(&b)))),
        Op::Equal => Ok(Value::Bool(weak_equal(&a, &b))),
        Op::NotEqual => Ok(Value::Bool(!weak_equal(&a, &b))),
        Op::And => Ok(Value::Bool(truthy(&a) && truthy(&b))),
        Op::Or => Ok(Value::Bool(truthy(&a) || truthy(&b))),
        Op::Less | Op::Greater => {
            let (x, y) = match (a, b) {
                (Value::Int(x), Value::Int(y)) => (x as f64, y as f64),
                (Value::Float(x), Value::Float(y)) => (x, y),
                (Value::Int(x), Value::Float(y)) => (x as f64, y),
                (Value::Float(x), Value::Int(y)) => (x, y as f64),
                _ => return Err("Anilang comparison currently requires integers".into()),
            };
            Ok(Value::Bool(if matches!(op, Op::Less) {
                x < y
            } else {
                x > y
            }))
        }
        Op::Add | Op::Sub | Op::Mul | Op::Div => match (a, b) {
            (Value::Int(x), Value::Int(y)) => Ok(Value::Int(match op {
                Op::Add => x + y,
                Op::Sub => x - y,
                Op::Mul => x * y,
                Op::Div => x / y,
                _ => unreachable!(),
            })),
            (Value::Float(x), Value::Float(y)) => Ok(Value::Float(match op {
                Op::Add => x + y,
                Op::Sub => x - y,
                Op::Mul => x * y,
                Op::Div => x / y,
                _ => unreachable!(),
            })),
            (Value::Int(x), Value::Float(y)) => Ok(Value::Float(match op {
                Op::Add => x as f64 + y,
                Op::Sub => x as f64 - y,
                Op::Mul => x as f64 * y,
                Op::Div => x as f64 / y,
                _ => unreachable!(),
            })),
            (Value::Float(x), Value::Int(y)) => Ok(Value::Float(match op {
                Op::Add => x + y as f64,
                Op::Sub => x - y as f64,
                Op::Mul => x * y as f64,
                Op::Div => x / y as f64,
                _ => unreachable!(),
            })),
            _ => Err("Anilang arithmetic requires numeric values".into()),
        },
        _ => unreachable!(),
    }
}

fn dereference(value: &Value) -> Value {
    match value {
        Value::Reference(cell) => dereference(&cell.get()),
        _ => value.clone(),
    }
}

fn numeric(value: &Value) -> Option<f64> {
    match dereference(value) {
        Value::Int(value) => Some(value as f64),
        Value::Float(value) => Some(value),
        Value::Bool(value) => Some(if value { 1.0 } else { 0.0 }),
        Value::Null => Some(0.0),
        Value::Str(value) => value.trim().parse().ok(),
        _ => None,
    }
}

fn weak_equal(left: &Value, right: &Value) -> bool {
    let left = dereference(left);
    let right = dereference(right);
    match (&left, &right) {
        (Value::Array(left), Value::Array(right)) => left == right,
        (Value::Array(_), _) | (_, Value::Array(_)) => false,
        (Value::Str(left), Value::Str(right)) => left == right,
        (Value::Str(_), _) | (_, Value::Str(_)) => numeric(&left) == numeric(&right),
        _ => numeric(&left) == numeric(&right),
    }
}

fn strict_equal(left: &Value, right: &Value) -> bool {
    let left = dereference(left);
    let right = dereference(right);
    match (&left, &right) {
        (Value::Null, Value::Null) => true,
        (Value::Bool(left), Value::Bool(right)) => left == right,
        (Value::Int(left), Value::Int(right)) => left == right,
        (Value::Float(left), Value::Float(right)) => left == right,
        (Value::Str(left), Value::Str(right)) => left == right,
        (Value::Array(left), Value::Array(right)) => left == right,
        (Value::Exception(left), Value::Exception(right)) => left == right,
        _ => false,
    }
}
fn truthy(v: &Value) -> bool {
    anilang_php_compat::truthy(v)
}
fn json_encode(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Int(n) => n.to_string(),
        Value::Float(n) => n.to_string(),
        Value::Str(s) => format!("\"{}\"", s.replace('"', "\\\"")),
        Value::Array(a) => format!(
            "[{}]",
            a.iter()
                .map(|x| json_encode(&x))
                .collect::<Vec<_>>()
                .join(",")
        ),
        Value::Reference(r) => json_encode(&r.get()),
        Value::Exception(_) => "{}".into(),
        Value::Resource(_) => "null".into(),
        Value::Object(_) => "{}".into(),
    }
}
fn print_r(v: &Value) -> String {
    match v {
        Value::Array(a) => {
            let mut s = "Array\n(\n".to_string();
            for (i, x) in a.iter().enumerate() {
                s.push_str(&format!("    [{}] => {}\n", i, x.display()));
            }
            s.push(')');
            s
        }
        Value::Reference(r) => print_r(&r.get()),
        Value::Exception(exception) => format!("{} Object\n", exception.class),
        _ => v.display(),
    }
}
fn json_decode(v: &Value) -> Value {
    let s = match v {
        Value::Str(s) => s.trim(),
        _ => return Value::Null,
    };
    if s == "null" {
        Value::Null
    } else if s == "true" {
        Value::Bool(true)
    } else if s == "false" {
        Value::Bool(false)
    } else if let Ok(n) = s.parse() {
        Value::Int(n)
    } else if s.starts_with('"') && s.ends_with('"') {
        Value::Str(s[1..s.len() - 1].replace("\\\"", "\""))
    } else if s.starts_with('[') && s.ends_with(']') {
        let body = &s[1..s.len() - 1];
        if body.trim().is_empty() {
            Value::Array(SharedArray::new(OrderedArray::new()))
        } else {
            Value::Array(SharedArray::from_values(
                body.split(',')
                    .map(|x| json_decode(&Value::Str(x.into())))
                    .collect(),
            ))
        }
    } else {
        Value::Null
    }
}
fn var_dump(v: &Value) -> String {
    match v {
        Value::Null => "NULL\n".into(),
        Value::Bool(b) => format!("bool({})\n", b),
        Value::Int(n) => format!("int({})\n", n),
        Value::Float(n) => format!("float({})\n", n),
        Value::Str(s) => format!("string({}(\"{}\")) \"{}\"\n", s.len(), s, s),
        Value::Array(a) => format!("array({})\n", a.len()),
        Value::Reference(r) => var_dump(&r.get()),
        Value::Exception(exception) => format!("object({})\n", exception.class),
        Value::Resource(handle) => format!("resource({handle})\n"),
        Value::Object(object) => format!("object({})\n", object.class),
    }
}

fn exception_matches(exception: &ExceptionObject, expected: Option<&str>) -> bool {
    match expected {
        None | Some("Throwable") => true,
        Some("Exception") => exception.class.ends_with("Exception"),
        Some("Error") => exception.class == "Error",
        Some(name) => exception.class == name,
    }
}

fn bind_named_arguments(
    function: &Function,
    arguments: Vec<(Option<String>, Value)>,
) -> Result<(Vec<Value>, Option<Value>), String> {
    let fixed = if function.variadic {
        function.params.len().saturating_sub(1)
    } else {
        function.params.len()
    };
    let mut bound: Vec<Option<Value>> = (0..fixed).map(|_| None).collect();
    let mut extra = OrderedArray::new();
    let mut positional_index = 0;
    let mut named_seen = false;
    for (name, value) in arguments {
        if let Some(name) = name {
            named_seen = true;
            if let Some(index) = function.params[..fixed]
                .iter()
                .position(|param| param == &name)
            {
                if bound[index].is_some() {
                    return Err(format!("argument ${name} is provided more than once"));
                }
                bound[index] = Some(value);
            } else if function.variadic {
                extra.set(ArrayKey::Str(name), value);
            } else {
                return Err(format!(
                    "unknown named parameter ${name} for {}",
                    function.name
                ));
            }
        } else {
            if named_seen {
                return Err("positional argument cannot follow a named argument".into());
            }
            while positional_index < fixed && bound[positional_index].is_some() {
                positional_index += 1;
            }
            if positional_index < fixed {
                bound[positional_index] = Some(value);
                positional_index += 1;
            } else if function.variadic {
                let key = ArrayKey::Int(extra.next_free_integer_key());
                extra.set(key, value);
            } else {
                return Err(format!("too many arguments for {}", function.name));
            }
        }
    }
    let mut ordered = Vec::with_capacity(bound.len() + extra.len());
    for (index, value) in bound.into_iter().enumerate() {
        match value {
            Some(value) => ordered.push(value),
            None => match function.defaults.get(index).and_then(Option::as_ref) {
                Some(default) => ordered.push(default.clone()),
                None => {
                    return Err(format!(
                        "missing required argument ${} for {}",
                        function.params[index], function.name
                    ));
                }
            },
        }
    }
    let rest = function
        .variadic
        .then(|| Value::Array(SharedArray::new(extra)));
    Ok((ordered, rest))
}

#[cfg(test)]
mod tests {
    use super::Vm;

    #[test]
    fn include_missing_returns_false_require_errors_and_cycles_are_stopped() {
        use std::{fs, path::PathBuf};

        let dir: PathBuf =
            std::env::temp_dir().join(format!("anilang-include-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let include_main = dir.join("include.php");
        fs::write(&include_main, "<?php include 'missing.php'; echo 'ok';").unwrap();
        let unit = anilang_compiler::compile_file(
            &fs::read_to_string(&include_main).unwrap(),
            &include_main,
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "ok");

        let require_main = dir.join("require.php");
        fs::write(&require_main, "<?php require 'missing.php';").unwrap();
        let unit = anilang_compiler::compile_file(
            &fs::read_to_string(&require_main).unwrap(),
            &require_main,
        )
        .unwrap();
        let mut vm = super::Vm::new();
        assert!(vm.run(&unit).unwrap_err().contains("cannot include"));

        let cycle_a = dir.join("a.php");
        let cycle_b = dir.join("b.php");
        fs::write(&cycle_a, "<?php require 'b.php';").unwrap();
        fs::write(&cycle_b, "<?php require 'a.php';").unwrap();
        let unit = anilang_compiler::compile_file(&fs::read_to_string(&cycle_a).unwrap(), &cycle_a)
            .unwrap();
        let mut vm = super::Vm::new();
        assert!(vm.run(&unit).unwrap_err().contains("recursive include"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn try_catch_finally_and_return_finally_execute_in_order() {
        let unit = anilang_compiler::compile(
            "<?php try { throw new Exception('handled'); } catch (Exception $error) { echo 'caught'; } finally { echo '-finally'; } function f() { try { return 'return'; } finally { echo '-F'; } } echo f();",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "caught-finally-Freturn");
    }

    #[test]
    fn finally_runs_when_catch_rethrows_to_outer_handler() {
        let unit = anilang_compiler::compile(
            "<?php try { try { throw new Exception('one'); } catch (Exception $error) { throw new RuntimeException('two'); } finally { echo 'inner'; } } catch (Exception $outer) { echo 'outer'; }",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "innerouter");
    }

    #[test]
    fn finally_runs_before_break_and_continue_leave_try() {
        let unit = anilang_compiler::compile(
            "<?php $n = 0; while ($n < 2) { try { $n = $n + 1; continue; } finally { echo 'F'; } } while (true) { try { break; } finally { echo 'B'; } }",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "FFB");
    }

    #[test]
    fn execution_is_deterministic_for_fresh_vms() {
        let unit = anilang_compiler::compile("<?php $value = 20 + 22; echo $value;").unwrap();
        let mut first = super::Vm::new();
        let mut second = super::Vm::new();
        first.run(&unit).unwrap();
        second.run(&unit).unwrap();
        assert_eq!(first.output, second.output);
    }

    #[test]
    fn runtime_errors_include_user_function_context() {
        let unit = anilang_compiler::compile(
            "<?php function broken() { return strlen(1); } echo broken();",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        let error = vm.run(&unit).unwrap_err();
        assert!(error.contains("at function broken"));
    }

    #[test]
    fn runtime_diagnostics_preserve_nested_function_contexts() {
        let unit = anilang_compiler::compile(
            "<?php function inner() { return strlen(1); } function outer() { return inner(); } echo outer();",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        let error = vm.run(&unit).unwrap_err();
        assert!(error.contains("at function inner"));
        assert!(error.contains("at function outer"));
    }

    #[test]
    fn runtime_diagnostics_include_compiled_source_path() {
        let path =
            std::env::temp_dir().join(format!("anilang-vm-diagnostic-{}.php", std::process::id()));
        std::fs::write(
            &path,
            "<?php function broken() { return strlen(1); } echo broken();",
        )
        .unwrap();
        let source = std::fs::read_to_string(&path).unwrap();
        let unit = anilang_compiler::compile_file(&source, &path).unwrap();
        let mut vm = super::Vm::new();
        let error = vm.run(&unit).unwrap_err();
        assert!(error.contains(&path.display().to_string()));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn exception_catch_type_mismatch_rethrows_to_matching_outer_catch() {
        let unit = anilang_compiler::compile(
            "<?php try { try { throw new Error('typed'); } catch (Exception $wrong) { echo 'wrong'; } } catch (Error $error) { echo 'caught'; }",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "caught");
    }

    #[test]
    fn exception_from_called_function_is_caught_by_caller_frame() {
        let unit = anilang_compiler::compile(
            "<?php function fail() { throw new Exception('boom'); } try { $ignored = fail(); } catch (Exception $error) { echo 'caught'; }",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "caught");
    }

    #[test]
    fn exception_thrown_in_finally_overrides_pending_return() {
        let unit = anilang_compiler::compile(
            "<?php function f() { try { return 'old'; } finally { throw new Exception('new'); } } try { $ignored = f(); } catch (Exception $error) { echo 'caught'; }",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "caught");
    }

    #[test]
    fn exception_bytecode_routes_thrown_value_to_registered_handler() {
        let unit = anilang_bytecode::Unit {
            code: vec![
                anilang_bytecode::Op::PushExceptionHandler {
                    target: 4,
                    variable: "exception".into(),
                },
                anilang_bytecode::Op::Const(anilang_bytecode::Value::Str("boom".into())),
                anilang_bytecode::Op::MakeException("Exception".into()),
                anilang_bytecode::Op::Throw,
                anilang_bytecode::Op::Load("exception".into()),
                anilang_bytecode::Op::Echo,
                anilang_bytecode::Op::Return,
            ],
            functions: Vec::new(),
            constants: Vec::new(),
            source_map: Vec::new(),
            source_path: None,
            version: anilang_bytecode::BYTECODE_VERSION,
            classes: Vec::new(),
        };
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "Exception: boom");
    }

    #[test]
    fn switch_jump_table_handles_case_default_fallthrough_and_break() {
        let unit = anilang_compiler::compile(
            "<?php $value = 2; switch ($value) { case 1: echo 'one'; break; case 2: echo 'two'; case 3: echo 'three'; break; default: echo 'other'; } switch (9) { case 1: echo 'wrong'; break; default: echo 'default'; }",
        )
        .unwrap();
        assert!(
            unit.code
                .iter()
                .any(|op| matches!(op, anilang_bytecode::Op::JumpTable(_, _)))
        );
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "twothreedefault");
    }

    #[test]
    fn user_functions_support_parameters_locals_returns_and_recursion() {
        let unit = anilang_compiler::compile(
            "<?php function fact($n) { if ($n < 2) { return 1; } return $n * fact($n - 1); } $outside = 77; function local($outside) { $outside = 3; return $outside; } echo fact(5) . ':' . local(9) . ':' . $outside;",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "120:3:77");
    }

    #[test]
    fn variadic_functions_pack_remaining_arguments_into_ordered_arrays() {
        let unit = anilang_compiler::compile(
            "<?php function collect($first, ...$rest) { echo $first . ':' . count($rest); if (count($rest) > 0) { echo ':' . $rest[0]; } } function all(...$values) { echo ':' . count($values); } $ignored = collect('x', 2, 3); $ignored = collect('y'); $ignored = all();",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "x:2:2y:0:0");
    }

    #[test]
    fn named_arguments_bind_by_parameter_and_pack_variadic_names() {
        let unit = anilang_compiler::compile(
            "<?php function combine($first, $second) { echo $first . $second; } function pack_values($head, ...$tail) { echo ':' . $head . ':' . (isset($tail['tag']) ? $tail['tag'] : '-') . ':' . (isset($tail['label']) ? $tail['label'] : '-') . ':' . (isset($tail[0]) ? $tail[0] : '-'); } $a = combine(second: 'B', first: 'A'); $b = combine('C', second: 'D'); $c = pack_values(head: 'H', tag: 'T'); $d = pack_values('X', 7, label: 'L');",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "ABCD:H:T:-:-:X:-:L:7");
    }

    #[test]
    fn default_arguments_work_with_named_calls_and_array_copy_on_write() {
        let unit = anilang_compiler::compile(
            "<?php function greet($name = 'world', $mark = '!') { echo $name . $mark; } function mutate($items = ['seed' => 1]) { $items['added'] = 2; echo ':' . count($items); } $a = greet(); $b = greet('Ada'); $c = greet(mark: '?'); $d = greet(mark: '?', name: 'Zoe'); $e = mutate(); $f = mutate();",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "world!Ada!world?Zoe?:2:2");
    }

    #[test]
    fn destructuring_supports_skipped_slots_and_element_references() {
        let unit = anilang_compiler::compile(
            "<?php $items = [10, 20, 30]; [$first, , &$last] = $items; $last = 99; echo $first . ':' . $items[1] . ':' . $items[2];",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "10:20:99");
    }

    #[test]
    fn nested_destructuring_references_update_the_original_element() {
        let unit = anilang_compiler::compile(
            "<?php $items = [[10, 20]]; [[&$value]] = $items; $value = 77; echo $items[0][0];",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "77");
    }

    #[test]
    fn missing_destructured_keys_are_null_and_nested_references_create_path() {
        let unit = anilang_compiler::compile(
            "<?php $empty = []; [$a, $b] = $empty; ['missing' => $keyed] = $empty; echo (isset($a) ? 'set' : 'null') . ':' . (isset($keyed) ? 'set' : 'null'); [[&$value]] = $empty; $value = 8; echo ':' . $empty[0][0];",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "null:null:8");
    }

    #[test]
    fn list_assignment_uses_slot_indexes_on_sparse_arrays_returned_by_calls() {
        let unit = anilang_compiler::compile(
            "<?php function row() { return [0 => 'zero', 2 => 'two', 'name' => 'Ada']; } list($first, , $third) = row(); list('name' => $name) = row(); echo $first . ':' . $third . ':' . $name;",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "zero:two:Ada");
    }

    #[test]
    fn keyed_destructuring_references_reuse_the_same_element_cell() {
        let unit = anilang_compiler::compile(
            "<?php $items = [7 => 'initial', 'name' => 'Ada']; [7 => &$first] = $items; ['name' => &$second] = $items; ['name' => &$alias] = $items; $alias = 'updated'; echo $first . ':' . $second . ':' . $items['name'];",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "initial:updated:updated");
    }

    #[test]
    fn array_append_uses_high_water_mark_after_unset_and_negative_keys() {
        let unit = anilang_compiler::compile(
            "<?php $items = [5 => 'removed']; unset($items[5]); $push1 = array_push($items, 'after-unset'); $negative = [-3 => 'base']; $push2 = array_push($negative, 'after-negative'); echo $items[6] . ':' . $negative[-2];",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "after-unset:after-negative");
    }

    #[test]
    fn array_key_exists_supports_string_and_coerced_integer_keys() {
        let unit = anilang_compiler::compile(
            "<?php $items = ['name' => 'Ada', 0 => 'zero']; echo (array_key_exists('name', $items) ? 'yes' : 'no') . ':' . (array_key_exists('0', $items) ? 'yes' : 'no') . ':' . (array_key_exists('missing', $items) ? 'yes' : 'no');",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "yes:yes:no");
    }

    #[test]
    fn php_truthiness_distinguishes_zero_string_empty_and_nonempty_values() {
        let unit = anilang_compiler::compile(
            "<?php $empty = []; echo (null ? 'T' : 'F') . (false ? 'T' : 'F') . (0 ? 'T' : 'F') . (0.0 ? 'T' : 'F') . ('' ? 'T' : 'F') . ('0' ? 'T' : 'F') . ('false' ? 'T' : 'F') . ($empty ? 'T' : 'F') . ('1' ? 'T' : 'F');",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "FFFFFFTFT");
    }

    #[test]
    fn php_weak_and_strict_comparisons_use_value_types() {
        let unit = anilang_compiler::compile(
            "<?php echo ((1 == '1') ? 'T' : 'F') . ((1 == true) ? 'T' : 'F') . ((0 == false) ? 'T' : 'F') . ((1 != '2') ? 'T' : 'F') . (([1] == [1]) ? 'T' : 'F');",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "TTTTT");
    }

    #[test]
    fn type_predicates_cover_scalar_array_and_exception_values() {
        let unit = anilang_compiler::compile(
            "<?php echo is_float(1.5) . is_bool(true) . is_array([]) . is_object(new Exception('x')) . is_object(1);",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "1111");
    }

    #[test]
    fn instantiates_generic_objects_without_a_constructor() {
        let unit = anilang_compiler::compile("<?php echo is_object(new Widget());").unwrap();
        let mut vm = Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "1");
    }

    #[test]
    fn is_object_accepts_generic_objects_and_rejects_scalars() {
        let unit = anilang_compiler::compile("<?php echo is_object(new Widget()) . is_object(1);")
            .unwrap();
        let mut vm = Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "1");
    }

    #[test]
    fn reads_missing_generic_object_properties_as_null() {
        let unit = anilang_compiler::compile("<?php echo new Widget()->name;").unwrap();
        let mut vm = Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "");
    }

    #[test]
    fn writes_and_reads_generic_object_properties() {
        let unit = anilang_compiler::compile(
            "<?php $object = new Widget(); $object->name = 'Anilang'; echo $object->name;",
        )
        .unwrap();
        let mut vm = Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "Anilang");
    }

    #[test]
    fn class_property_defaults_are_copied_into_new_objects() {
        let unit = anilang_compiler::compile(
            "<?php class Widget { public $name = 'default'; } $object = new Widget(); echo $object->name;",
        )
        .unwrap();
        let mut vm = Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "default");
    }

    #[test]
    fn subclasses_inherit_constant_property_defaults() {
        let unit = anilang_compiler::compile(
            "<?php class Base { public $label = 'base'; } class Child extends Base { public $suffix = '!'; } $object = new Child(); echo $object->label . $object->suffix;",
        )
        .unwrap();
        let mut vm = Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "base!");
    }

    #[test]
    fn subclasses_resolve_inherited_methods() {
        let unit = anilang_compiler::compile(
            "<?php class Base { public function greet() { return 'base'; } } class Child extends Base {} $object = new Child(); echo $object->greet();",
        )
        .unwrap();
        let mut vm = Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "base");
    }

    #[test]
    fn subclasses_override_inherited_methods() {
        let unit = anilang_compiler::compile(
            "<?php class Base { public function greet() { return 'base'; } } class Child extends Base { public function greet() { return 'child'; } } $object = new Child(); echo $object->greet();",
        )
        .unwrap();
        let mut vm = Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "child");
    }

    #[test]
    fn class_array_property_defaults_are_copied_with_copy_on_write() {
        let unit = anilang_compiler::compile(
            "<?php class Widget { public $tags = ['native']; } $object = new Widget(); echo $object->tags[0];",
        )
        .unwrap();
        let mut vm = Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "native");
    }

    #[test]
    fn calls_a_zero_argument_class_method() {
        let unit = anilang_compiler::compile(
            "<?php class Widget { public function greet() { return 'hello'; } } $object = new Widget(); echo $object->greet();",
        )
        .unwrap();
        let mut vm = Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "hello");
    }

    #[test]
    fn calls_a_class_method_with_positional_arguments() {
        let unit = anilang_compiler::compile(
            "<?php class Widget { public function greet($name) { return 'Hi ' . $name; } } $object = new Widget(); echo $object->greet('Ada');",
        )
        .unwrap();
        let mut vm = Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "Hi Ada");
    }

    #[test]
    fn class_methods_receive_this_receiver() {
        let unit = anilang_compiler::compile(
            "<?php class Widget { public $prefix = 'Hi '; public function greet($name) { return $this->prefix . $name; } } $object = new Widget(); echo $object->greet('Ada');",
        )
        .unwrap();
        let mut vm = Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "Hi Ada");
    }

    #[test]
    fn constructor_mutation_is_preserved() {
        let unit = anilang_compiler::compile(
            "<?php class User { public $name = ''; public function __construct($name) { echo 'C'; $this->name = $name; } } $user = new User('Ada'); echo $user->name;",
        )
        .unwrap();
        let mut vm = Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "CAda");
    }

    #[test]
    fn constructor_arguments_initialize_the_new_instance() {
        let unit = anilang_compiler::compile(
            "<?php class User { public $name = ''; public function __construct($name) { $this->name = $name; } } $user = new User('Ada'); echo $user->name;",
        )
        .unwrap();
        let mut vm = Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "Ada");
    }

    #[test]
    fn class_methods_can_mutate_this_properties() {
        let unit = anilang_compiler::compile(
            "<?php class Counter { public $value = 0; public function increment() { $this->value = 1; return $this->value; } } $counter = new Counter(); echo $counter->increment();",
        )
        .unwrap();
        let mut vm = Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "1");
    }

    #[test]
    fn type_predicates_validate_exact_arity() {
        for source in [
            "<?php echo is_string('a', 'b');",
            "<?php echo is_int(1, 2);",
            "<?php echo is_float(1.0, 2.0);",
            "<?php echo is_bool(true, false);",
            "<?php echo is_array([], []);",
            "<?php echo is_object(1, 2);",
            "<?php echo is_null(null, null);",
        ] {
            let unit = anilang_compiler::compile(source).unwrap();
            let mut vm = super::Vm::new();
            assert!(vm.run(&unit).is_err());
        }
    }

    #[test]
    fn resource_predicate_validates_exact_arity() {
        let unit = anilang_compiler::compile("<?php echo is_resource(1, 2);").unwrap();
        let mut vm = Vm::new();
        assert!(vm.run(&unit).is_err());
    }

    #[test]
    fn array_helpers_validate_exact_arity() {
        for source in [
            "<?php echo array_reverse([], []);",
            "<?php echo array_sum([], []);",
            "<?php echo array_product([], []);",
            "<?php echo array_unique([], 'invalid-flags');",
            "<?php echo array_pop([], []);",
            "<?php echo array_reverse('value');",
            "<?php echo array_sum('value');",
            "<?php echo array_product('value');",
            "<?php echo array_unique('value');",
            "<?php echo array_pop('value');",
        ] {
            let unit = anilang_compiler::compile(source).unwrap();
            let mut vm = super::Vm::new();
            assert!(vm.run(&unit).is_err());
        }
    }

    #[test]
    fn array_reverse_accepts_optional_boolean_preserve_keys() {
        let unit =
            anilang_compiler::compile("<?php echo count(array_reverse([1], true));").unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "1");
    }

    #[test]
    fn array_reverse_reindexes_by_default_and_preserves_when_requested() {
        let unit = anilang_compiler::compile(
            "<?php $items = [5 => 'a', 8 => 'b']; $normal = array_reverse($items); $kept = array_reverse($items, true); echo $normal[0] . $kept[5];",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "ba");
    }

    #[test]
    fn array_shift_reindexes_numeric_keys_and_preserves_string_keys() {
        let unit = anilang_compiler::compile(
            "<?php $items = [5 => 'first', 8 => 'second', 'name' => 'third']; $removed = array_shift($items); echo $items[0] . $items['name'];",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "secondthird");
    }

    #[test]
    fn array_unshift_reindexes_numeric_keys_and_preserves_string_keys() {
        let unit = anilang_compiler::compile(
            "<?php $items = [5 => 'first', 8 => 'second', 'name' => 'third']; $length = array_unshift($items, 'new'); echo $items[0] . $items[1] . $items['name'];",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "newfirstthird");
    }

    #[test]
    fn array_unique_accepts_optional_integer_flags() {
        let unit = anilang_compiler::compile("<?php echo count(array_unique([1, 1], 1));").unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "1");
    }

    #[test]
    fn array_unique_preserves_first_keys() {
        let unit = anilang_compiler::compile(
            "<?php $items = [5 => 'a', 8 => 'a', 9 => 'b']; $unique = array_unique($items); echo $unique[5] . $unique[9];",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "ab");
    }

    #[test]
    fn array_numeric_aggregates_handle_floats_and_numeric_strings() {
        let unit = anilang_compiler::compile(
            "<?php echo array_sum([1, 2.5, '3']) . ':' . array_product([2, 1.5, '2']);",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "6.5:6");
    }

    #[test]
    fn array_numeric_aggregates_coerce_booleans_and_null() {
        let unit = anilang_compiler::compile(
            "<?php echo array_sum([true, false, null]) . ':' . array_product([true, null, 2]);",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "1:0");
    }

    #[test]
    fn array_search_and_slice_validate_argument_types() {
        for source in [
            "<?php echo in_array(1);",
            "<?php echo in_array(1, 'not-an-array');",
            "<?php echo array_key_exists('key', 'not-an-array');",
            "<?php echo array_slice('not-an-array', 0);",
            "<?php echo array_slice([], 'not-an-integer');",
        ] {
            let unit = anilang_compiler::compile(source).unwrap();
            let mut vm = super::Vm::new();
            assert!(vm.run(&unit).is_err());
        }
    }

    #[test]
    fn array_slice_supports_optional_length() {
        let unit =
            anilang_compiler::compile("<?php echo count(array_slice([1, 2, 3], 1, 1));").unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "1");
    }

    #[test]
    fn array_slice_can_preserve_keys() {
        let unit = anilang_compiler::compile("<?php $items = [5 => 'a', 8 => 'b']; $part = array_slice($items, 0, 1, true); echo $part[5];").unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "a");
    }

    #[test]
    fn array_slice_supports_negative_offset_and_length() {
        let unit =
            anilang_compiler::compile("<?php echo count(array_slice([1, 2, 3, 4], -3, -1));")
                .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "2");
    }

    #[test]
    fn in_array_supports_optional_strict_flag() {
        let unit = anilang_compiler::compile(
            "<?php echo (in_array('1', [1], true) ? '1' : '0') . (in_array('1', [1], false) ? '1' : '0');",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "01");
    }

    #[test]
    fn isset_and_empty_validate_argument_counts() {
        for source in ["<?php echo isset();", "<?php echo empty(1, 2);"] {
            if let Ok(unit) = anilang_compiler::compile(source) {
                let mut vm = super::Vm::new();
                assert!(vm.run(&unit).is_err());
            }
        }
    }

    #[test]
    fn gettype_validates_exact_arity() {
        let unit = anilang_compiler::compile("<?php echo gettype(1, 2);").unwrap();
        let mut vm = super::Vm::new();
        assert!(vm.run(&unit).is_err());
    }

    #[test]
    fn json_error_helpers_reject_arguments() {
        for source in [
            "<?php echo json_last_error(1);",
            "<?php echo json_last_error_msg('unexpected');",
        ] {
            let unit = anilang_compiler::compile(source).unwrap();
            let mut vm = super::Vm::new();
            assert!(vm.run(&unit).is_err());
        }
    }

    #[test]
    fn array_mutation_opcodes_reject_non_array_variables() {
        for source in [
            "<?php $items = 'value'; $result = array_push($items, 1);",
            "<?php $items = 'value'; $result = array_pop($items);",
            "<?php $items = 'value'; $result = array_shift($items);",
            "<?php $items = 'value'; $result = array_unshift($items, 1);",
        ] {
            let unit = anilang_compiler::compile(source).unwrap();
            let mut vm = super::Vm::new();
            assert!(vm.run(&unit).is_err());
        }
    }

    #[test]
    fn native_array_push_handles_array_temporaries() {
        let unit = anilang_compiler::compile("<?php echo array_push([1], 2, 3);").unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "3");
    }

    #[test]
    fn native_shift_and_unshift_handle_array_temporaries() {
        let shift = anilang_compiler::compile("<?php echo array_shift([1, 2]);").unwrap();
        let mut vm = super::Vm::new();
        vm.run(&shift).unwrap();
        assert_eq!(vm.output, "1");

        let unshift = anilang_compiler::compile("<?php echo array_unshift([2], 1, 0);").unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unshift).unwrap();
        assert_eq!(vm.output, "3");
    }

    #[test]
    fn native_pop_handles_array_temporaries() {
        let unit = anilang_compiler::compile("<?php echo array_pop([1, 2]);").unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "2");
    }

    #[test]
    fn array_merge_reindexes_integers_and_preserves_string_keys() {
        let unit = anilang_compiler::compile(
            "<?php $merged = array_merge([5 => 'a', 'name' => 'first'], [8 => 'b', 'name' => 'second']); echo $merged[0] . $merged[1] . $merged['name'];",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "absecond");
    }

    #[test]
    fn array_keys_and_values_handle_temporary_arrays() {
        let unit = anilang_compiler::compile(
            "<?php echo array_keys(['name' => 'a', 4 => 'b'])[0] . ':' . array_values(['name' => 'a', 4 => 'b'])[1];",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "name:b");
    }

    #[test]
    fn native_argument_validation_reports_count_contract_errors() {
        for source in [
            "<?php echo count('not-an-array');",
            "<?php echo count([], []);",
        ] {
            let unit = anilang_compiler::compile(source).unwrap();
            let mut vm = super::Vm::new();
            assert!(vm.run(&unit).is_err());
        }
    }

    #[test]
    fn native_array_contracts_reject_non_arrays_and_wrong_arity() {
        for source in [
            "<?php echo array_keys('value');",
            "<?php echo array_values('value');",
            "<?php echo array_merge([], 'value');",
            "<?php echo array_keys([], []);",
        ] {
            let unit = anilang_compiler::compile(source).unwrap();
            let mut vm = super::Vm::new();
            assert!(vm.run(&unit).is_err());
        }
    }

    #[test]
    fn native_string_contracts_validate_strlen() {
        for source in ["<?php echo strlen(42);", "<?php echo strlen('a', 'b');"] {
            let unit = anilang_compiler::compile(source).unwrap();
            let mut vm = super::Vm::new();
            assert!(vm.run(&unit).is_err());
        }
    }

    #[test]
    fn strlen_counts_utf8_bytes_like_php() {
        let unit = anilang_compiler::compile("<?php echo strlen('á');").unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "2");
    }

    #[test]
    fn trim_supports_optional_character_mask() {
        let unit = anilang_compiler::compile("<?php echo trim('xxanilangyy', 'xy');").unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "anilang");
    }

    #[test]
    fn native_string_contracts_validate_strpos_and_substr() {
        for source in [
            "<?php echo strpos('abc', 1);",
            "<?php echo strpos('abc');",
            "<?php echo substr(42, 0);",
            "<?php echo substr('abc', '0');",
        ] {
            let unit = anilang_compiler::compile(source).unwrap();
            let mut vm = super::Vm::new();
            assert!(vm.run(&unit).is_err());
        }
    }

    #[test]
    fn strpos_returns_false_when_needle_is_missing() {
        let unit = anilang_compiler::compile(
            "<?php echo strpos('anilang', 'lang') . ':' . (strpos('anilang', 'missing') ? 'wrong' : 'false');",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "3:false");
    }

    #[test]
    fn strpos_supports_optional_offset() {
        let unit =
            anilang_compiler::compile("<?php echo strpos('anilanglang', 'lang', 4);").unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "7");
    }

    #[test]
    fn strpos_supports_negative_offset() {
        let unit =
            anilang_compiler::compile("<?php echo strpos('anilanglang', 'lang', -4);").unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "7");
    }

    #[test]
    fn substr_supports_optional_length() {
        let unit = anilang_compiler::compile("<?php echo substr('anilang', 1, 3);").unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "nil");
    }

    #[test]
    fn substr_supports_negative_offset_and_length() {
        let unit = anilang_compiler::compile("<?php echo substr('anilang', -4, -1);").unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "lan");
    }

    #[test]
    fn explode_supports_optional_limit() {
        let unit = anilang_compiler::compile(
            "<?php echo count(explode(',', 'a,b,c', 2)) . ':' . count(explode(',', 'a,b,c', -1));",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "2:2");
    }

    #[test]
    fn explode_rejects_empty_separator() {
        let unit = anilang_compiler::compile("<?php echo explode('', 'abc');").unwrap();
        let mut vm = super::Vm::new();
        assert!(vm.run(&unit).is_err());
    }

    #[test]
    fn explode_zero_limit_returns_one_element() {
        let unit =
            anilang_compiler::compile("<?php echo count(explode(',', 'a,b,c', 0));").unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "1");
    }

    #[test]
    fn native_string_transformations_validate_arguments() {
        for source in [
            "<?php echo strtoupper(1);",
            "<?php echo strtolower('a', 'b');",
            "<?php echo trim(null);",
        ] {
            let unit = anilang_compiler::compile(source).unwrap();
            let mut vm = super::Vm::new();
            assert!(vm.run(&unit).is_err());
        }
    }

    #[test]
    fn native_split_join_contracts_validate_explode_and_implode() {
        for source in [
            "<?php echo explode(',', 42);",
            "<?php echo explode(',');",
            "<?php echo implode(',', 'value');",
            "<?php echo implode([]);",
        ] {
            let unit = anilang_compiler::compile(source).unwrap();
            let mut vm = super::Vm::new();
            assert!(vm.run(&unit).is_err());
        }
    }

    #[test]
    fn native_replacement_and_formatting_contracts_validate_arguments() {
        for source in [
            "<?php echo str_replace('a', 'b', 1);",
            "<?php echo str_replace('a', 1, 'abc');",
            "<?php echo str_replace('a', 'b');",
            "<?php echo sprintf(1, 'value');",
            "<?php echo sprintf();",
        ] {
            let unit = anilang_compiler::compile(source).unwrap();
            let mut vm = super::Vm::new();
            assert!(vm.run(&unit).is_err());
        }
    }

    #[test]
    fn named_arguments_reject_duplicates_unknown_and_missing_parameters() {
        for source in [
            "<?php function f($a, $b) {} $x = f(1, a: 2, b: 3);",
            "<?php function f($a) {} $x = f(unknown: 1);",
            "<?php function f($a, $b) {} $x = f(a: 1);",
        ] {
            let unit = anilang_compiler::compile(source).unwrap();
            let mut vm = super::Vm::new();
            assert!(vm.run(&unit).is_err());
        }
    }

    #[test]
    fn null_coalescing_short_circuits_and_preserves_falsey_values() {
        let unit = anilang_compiler::compile(
            "<?php function fallback_value() { echo '!'; return 'fallback'; } $present = 'kept' ?? fallback_value(); $missing = null ?? fallback_value(); $false = false ?? 'wrong'; $zero = 0 ?? 'wrong'; $empty = '' ?? 'wrong'; $chain = null ?? null ?? 'chain'; echo $present . ':' . $missing . ':' . $false . ':' . $zero . ':' . $empty . ':' . $chain;",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "!kept:fallback::0::chain");
    }

    #[test]
    fn ternary_evaluates_only_the_selected_branch() {
        let unit = anilang_compiler::compile(
            "<?php function branch_marker() { echo '!'; return 'wrong'; } $yes = 2 > 1 ? 'yes' : branch_marker(); $no = 0 ? branch_marker() : 'no'; echo $yes . ':' . $no;",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "yes:no");
    }

    #[test]
    fn shorthand_ternary_returns_truthy_condition_without_reevaluation() {
        let unit = anilang_compiler::compile(
            "<?php function fallback_marker() { echo '!'; return 'fallback'; } $value = 'kept'; echo $value ?: fallback_marker(); $zero = 0; echo ':' . ($zero ?: 'zero-fallback');",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "kept:zero-fallback");
    }

    #[test]
    fn foreach_preserves_array_keys_order_and_loop_control() {
        let unit = anilang_compiler::compile(
            "<?php $items = ['first', 'name' => 'Ada', 5 => 'last']; foreach ($items as $key => $value) { echo $key . '=' . $value . ';'; } $values = [1, 2, 3, 4]; foreach ($values as $value) { if ($value == 2) { continue; } if ($value == 4) { break; } echo $value; }",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "0=first;name=Ada;5=last;13");
        assert!(
            vm.globals
                .keys()
                .all(|name| !name.starts_with("__anilang_foreach_"))
        );
    }

    #[test]
    fn foreach_value_only_form_iterates_values() {
        let unit = anilang_compiler::compile(
            "<?php $values = [2, 3, 4]; $sum = 0; foreach ($values as $value) { $sum = $sum + $value; } echo $sum;",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "9");
    }

    #[test]
    fn isset_handles_missing_null_and_multiple_array_values() {
        let unit = anilang_compiler::compile(
            "<?php $items = ['present' => 1, 'null' => null]; $value = 4; echo isset($items['present']) ? '1' : '0'; echo isset($items['missing']) ? '1' : '0'; echo isset($items['null']) ? '1' : '0'; echo isset($value, $items['present']) ? '1' : '0'; echo isset($value, $items['missing']) ? '1' : '0'; echo isset($missing) ? '1' : '0';",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "100100");
    }

    #[test]
    fn empty_uses_php_truthiness_and_accepts_missing_array_indexes() {
        let unit = anilang_compiler::compile(
            "<?php $null = null; $false = false; $zero = 0; $zero_string = '0'; $empty_string = ''; $text = 'x'; $empty_array = []; $items = ['present' => 1]; echo empty($missing) ? '1' : '0'; echo empty($null) ? '1' : '0'; echo empty($false) ? '1' : '0'; echo empty($zero) ? '1' : '0'; echo empty($zero_string) ? '1' : '0'; echo empty($empty_string) ? '1' : '0'; echo empty($text) ? '1' : '0'; echo empty($empty_array) ? '1' : '0'; echo empty($items['missing']) ? '1' : '0'; echo empty($items['present']) ? '1' : '0';",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "1111110110");
    }

    #[test]
    fn unset_removes_variables_and_array_keys_without_reindexing() {
        let unit = anilang_compiler::compile(
            "<?php $items = ['a' => 1, 2 => 2, 'b' => 3]; unset($items['a'], $items[2]); $items['a'] = 4; echo count($items) . ':' . $items['b'] . ':' . $items['a']; $temporary = 9; unset($temporary); echo isset($temporary) ? 'bad' : 'ok'; unset($items); echo isset($items) ? 'bad' : 'ok';",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "2:3:4okok");
        assert!(!vm.globals.contains_key("items"));
        assert!(!vm.globals.contains_key("temporary"));
    }

    #[test]
    fn coalesce_assignment_short_circuits_and_initializes_array_offsets() {
        let unit = anilang_compiler::compile(
            "<?php function fallback_value() { echo '!'; return 'fallback'; } function target_key() { echo '#'; return 'new'; } $present = 0; $present ??= fallback_value(); $missing ??= fallback_value(); $items = ['present' => 0, 'null' => null]; $items['present'] ??= fallback_value(); $items['null'] ??= fallback_value(); $items[target_key()] ??= 'created'; $fresh['key'] ??= 'array'; echo $present . ':' . $missing . ':' . $items['present'] . ':' . $items['null'] . ':' . $items['new'] . ':' . $fresh['key'];",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "!!#0:fallback:0:fallback:created:array");
    }

    #[test]
    fn match_uses_strict_comparison_and_evaluates_subject_once() {
        let unit = anilang_compiler::compile(
            "<?php function subject_value() { echo '#'; return 2; } $result = match (subject_value()) { '2' => 'string', 1 => 'one', 2, 3 => 'number', default => 'other' }; echo $result;",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "#number");
    }

    #[test]
    fn match_without_default_throws_unhandled_match_error() {
        let unit = anilang_compiler::compile("<?php echo match (9) { 1 => 'one' };").unwrap();
        let mut vm = super::Vm::new();
        assert!(vm.run(&unit).unwrap_err().contains("UnhandledMatchError"));
    }

    #[test]
    fn foreach_by_reference_mutates_original_and_preserves_cow_copy() {
        let unit = anilang_compiler::compile(
            "<?php $items = [1, 2, 3]; $copy = $items; foreach ($items as &$value) { $value = $value * 2; } echo $items[0] . $items[1] . $items[2] . ':' . $copy[0] . ':' . $value; $assoc = ['x' => 2]; foreach ($assoc as $key => &$item) { $item = 9; } echo ':' . $assoc['x'];",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "246:1:6:9");
    }

    #[test]
    fn explicit_variable_references_share_assignment_identity() {
        let unit = anilang_compiler::compile(
            "<?php $a = 1; $b =& $a; $b = 5; echo $a; $c =& $b; $c = 8; echo $a . $b . $c; $items = [1]; $items[0] =& $a; $a = 11; echo $items[0]; $items[0] = 12; echo $a;",
        )
        .unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "58881112");
    }

    #[test]
    fn variables_are_owned_by_the_request_heap_and_reassignment_releases_old_slots() {
        let unit =
            anilang_compiler::compile("<?php $item = 1; $item = 2; $other = $item;").unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.heap.len(), 2);
        assert_eq!(vm.globals.len(), 2);
        let item = vm.heap.get(vm.globals["item"]).unwrap();
        assert_eq!(item, &anilang_bytecode::Value::Int(2));
    }

    #[test]
    fn executes_arithmetic() {
        let unit = anilang_compiler::compile("<?php echo 2 + 3 * 4;").unwrap();
        let mut vm = super::Vm::new();
        vm.run(&unit).unwrap();
        assert_eq!(vm.output, "14");
    }
}

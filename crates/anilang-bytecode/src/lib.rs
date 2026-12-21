pub use anilang_value::Value;
use std::path::PathBuf;
pub const BYTECODE_VERSION: u16 = 1;
#[derive(Debug, Clone)]
pub enum Op {
    Const(Value),
    LoadConstant(usize),
    Load(String),
    Store(String),
    Unset(String),
    BindReference(String, String),
    Add,
    Sub,
    Mul,
    Div,
    Concat,
    Equal,
    StrictEqual,
    Dup,
    Less,
    Greater,
    NotEqual,
    And,
    Or,
    JumpIfNotNull(usize),
    IsEmpty,
    JumpIfFalse(usize),
    Jump(usize),
    JumpTable(Vec<(Value, usize)>, usize),
    PushExceptionHandler {
        target: usize,
        variable: String,
    },
    PopExceptionHandler,
    Throw,
    MakeException(String),
    MakeObject(String, usize),
    Include {
        required: bool,
    },
    JumpIfExceptionType {
        variable: String,
        exception_type: Option<String>,
        target: usize,
    },
    BuildArray(usize),
    BuildAssocArray(Vec<bool>),
    Call(String, usize),
    CallNamed(String, Vec<Option<String>>),
    ArrayGet,
    ArraySet,
    PropertySet(String),
    MethodCall(String, usize),
    ArrayUnset(String),
    PropertyGet(String),
    BindElementReference(String, String),
    BindDestructurePath(String, usize, String),
    BindForeachElementReference(String, String),
    ArrayPop(String),
    ArrayPush(String, usize),
    ArrayShift(String),
    ArrayUnshift(String, usize),
    Echo,
    Print,
    Pop,
    Return,
}
#[derive(Debug, Clone)]
pub struct Unit {
    pub code: Vec<Op>,
    pub functions: Vec<Function>,
    pub constants: Vec<Value>,
    pub source_map: Vec<SourceMapEntry>,
    pub source_path: Option<PathBuf>,
    pub version: u16,
    pub classes: Vec<ClassDefinition>,
}

#[derive(Debug, Clone)]
pub struct ClassDefinition {
    pub name: String,
    pub extends: Option<String>,
    pub properties: Vec<(String, Value)>,
}
#[derive(Debug, Clone)]
pub struct Function {
    pub name: String,
    pub params: Vec<String>,
    pub defaults: Vec<Option<Value>>,
    pub variadic: bool,
    pub code: Vec<Op>,
    pub source_map: Vec<SourceMapEntry>,
    pub source_path: Option<PathBuf>,
    pub constants: Vec<Value>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceMapEntry {
    pub instruction: usize,
    pub start: usize,
    pub end: usize,
}

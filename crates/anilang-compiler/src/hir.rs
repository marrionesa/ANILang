//! Compiler-owned high-level intermediate representation.
//!
//! The HIR intentionally has no parser tokens or syntax-tree nodes. Source spans
//! are retained as byte ranges so later passes can report diagnostics.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub statements: Vec<Stmt>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Int(i64),
    Float(f64),
    Str(String),
    Bool(bool),
    Null,
    Var(String),
    Binary(Box<Expr>, BinaryOp, Box<Expr>),
    Ternary(Box<Expr>, Box<Expr>, Box<Expr>),
    Elvis(Box<Expr>, Box<Expr>),
    Array(Vec<(Option<Expr>, Expr)>),
    Call(String, Vec<Expr>),
    CallNamed(String, Vec<(Option<String>, Expr)>),
    Isset(Vec<Expr>),
    Empty(Box<Expr>),
    Match(Box<Expr>, Vec<(Vec<Expr>, Expr)>, Option<Box<Expr>>),
    NewException(String, Box<Expr>),
    NewObject(String, Vec<Expr>),
    Include(Box<Expr>, bool),
    Property(Box<Expr>, String),
    MethodCall(Box<Expr>, String, Vec<Expr>),
    Index(Box<Expr>, Box<Expr>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Concat,
    Equal,
    Less,
    Greater,
    NotEqual,
    And,
    Or,
    Coalesce,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Property {
    pub visibility: String,
    pub name: String,
    pub default: Option<Expr>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Class {
    pub name: String,
    pub extends: Option<String>,
    pub implements: Vec<String>,
    pub properties: Vec<Property>,
    pub methods: Vec<Stmt>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DestructureTarget {
    Variable { name: String, by_reference: bool },
    Nested(DestructureEntries),
}
pub type DestructureEntries = Vec<(Option<Expr>, Option<DestructureTarget>)>;
#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    Located(Span, Box<Stmt>),
    Noop,
    Html(String),
    Function(String, Vec<String>, Vec<Option<Expr>>, bool, Vec<Stmt>),
    Return(Option<Expr>),
    Assign(String, Expr),
    CoalesceAssign(String, Expr, Option<Expr>),
    ReferenceAssign(String, String),
    SetIndex(String, Expr, Expr),
    SetProperty(String, String, Expr),
    SetIndexReference(String, Expr, String),
    Destructure(DestructureEntries, Expr),
    While(Expr, Vec<Stmt>),
    Echo(Expr),
    Print(Expr),
    If(Expr, Vec<Stmt>, Vec<Stmt>),
    Break,
    Continue,
    For(Box<Stmt>, Expr, Box<Stmt>, Vec<Stmt>),
    Foreach(Expr, Option<String>, String, bool, Vec<Stmt>),
    Switch(Expr, Vec<(Option<Expr>, Vec<Stmt>)>),
    Throw(Expr),
    Try(
        Vec<Stmt>,
        Option<(Option<String>, String, Vec<Stmt>)>,
        Vec<Stmt>,
    ),
    Include(Expr, bool),
    Unset(Vec<Expr>),
    Namespace(String, Vec<Stmt>),
    NamespaceStart(String),
    Use(String, Option<String>),
    Class(Class),
}

pub fn lower(statements: Vec<anilang_syntax::Stmt>) -> Program {
    Program {
        statements: statements.into_iter().map(lower_stmt).collect(),
    }
}

fn lower_stmt(stmt: anilang_syntax::Stmt) -> Stmt {
    use anilang_syntax::Stmt as S;
    match stmt {
        S::Located(span, inner) => Stmt::Located(
            Span {
                start: span.start,
                end: span.end,
            },
            Box::new(lower_stmt(*inner)),
        ),
        S::Noop => Stmt::Noop,
        S::Html(value) => Stmt::Html(value),
        S::Function(name, params, defaults, variadic, body) => Stmt::Function(
            name,
            params,
            defaults
                .into_iter()
                .map(|value| value.map(lower_expr))
                .collect(),
            variadic,
            body.into_iter().map(lower_stmt).collect(),
        ),
        S::Return(value) => Stmt::Return(value.map(lower_expr)),
        S::Assign(name, value) => Stmt::Assign(name, lower_expr(value)),
        S::CoalesceAssign(name, value, key) => {
            Stmt::CoalesceAssign(name, lower_expr(value), key.map(lower_expr))
        }
        S::ReferenceAssign(to, from) => Stmt::ReferenceAssign(to, from),
        S::SetIndex(name, key, value) => Stmt::SetIndex(name, lower_expr(key), lower_expr(value)),
        S::SetProperty(name, property, value) => {
            Stmt::SetProperty(name, property, lower_expr(value))
        }
        S::SetIndexReference(name, key, source) => {
            Stmt::SetIndexReference(name, lower_expr(key), source)
        }
        S::Destructure(targets, value) => Stmt::Destructure(
            targets
                .into_iter()
                .map(|(key, target)| (key.map(lower_expr), target.map(lower_destructure_target)))
                .collect(),
            lower_expr(value),
        ),
        S::While(condition, body) => Stmt::While(
            lower_expr(condition),
            body.into_iter().map(lower_stmt).collect(),
        ),
        S::Echo(value) => Stmt::Echo(lower_expr(value)),
        S::Print(value) => Stmt::Print(lower_expr(value)),
        S::If(condition, yes, no) => Stmt::If(
            lower_expr(condition),
            yes.into_iter().map(lower_stmt).collect(),
            no.into_iter().map(lower_stmt).collect(),
        ),
        S::Break => Stmt::Break,
        S::Continue => Stmt::Continue,
        S::For(init, condition, step, body) => Stmt::For(
            Box::new(lower_stmt(*init)),
            lower_expr(condition),
            Box::new(lower_stmt(*step)),
            body.into_iter().map(lower_stmt).collect(),
        ),
        S::Foreach(iterable, key, value, by_reference, body) => Stmt::Foreach(
            lower_expr(iterable),
            key,
            value,
            by_reference,
            body.into_iter().map(lower_stmt).collect(),
        ),
        S::Switch(value, arms) => Stmt::Switch(
            lower_expr(value),
            arms.into_iter()
                .map(|(case, body)| {
                    (
                        case.map(lower_expr),
                        body.into_iter().map(lower_stmt).collect(),
                    )
                })
                .collect(),
        ),
        S::Throw(value) => Stmt::Throw(lower_expr(value)),
        S::Try(body, catch, finally) => Stmt::Try(
            body.into_iter().map(lower_stmt).collect(),
            catch.map(|(ty, variable, body)| {
                (ty, variable, body.into_iter().map(lower_stmt).collect())
            }),
            finally.into_iter().map(lower_stmt).collect(),
        ),
        S::Include(path, required) => Stmt::Include(lower_expr(path), required),
        S::Unset(targets) => Stmt::Unset(targets.into_iter().map(lower_expr).collect()),
        S::Namespace(name, body) => {
            Stmt::Namespace(name, body.into_iter().map(lower_stmt).collect())
        }
        S::NamespaceStart(name) => Stmt::NamespaceStart(name),
        S::Use(name, alias) => Stmt::Use(name, alias),
        S::Class(class) => Stmt::Class(Class {
            name: class.name,
            extends: class.extends,
            implements: class.implements,
            properties: class
                .properties
                .into_iter()
                .map(|property| Property {
                    visibility: property.visibility,
                    name: property.name,
                    default: property.default.map(lower_expr),
                })
                .collect(),
            methods: class.methods.into_iter().map(lower_stmt).collect(),
        }),
    }
}

fn lower_expr(expr: anilang_syntax::Expr) -> Expr {
    use anilang_syntax::{Expr as E, Op};
    match expr {
        E::Int(n) => Expr::Int(n),
        E::Float(n) => Expr::Float(n),
        E::Str(s) => Expr::Str(s),
        E::Bool(b) => Expr::Bool(b),
        E::Null => Expr::Null,
        E::Var(name) => Expr::Var(name),
        E::Binary(left, op, right) => Expr::Binary(
            Box::new(lower_expr(*left)),
            match op {
                Op::Add => BinaryOp::Add,
                Op::Sub => BinaryOp::Sub,
                Op::Mul => BinaryOp::Mul,
                Op::Div => BinaryOp::Div,
                Op::Concat => BinaryOp::Concat,
                Op::Equal => BinaryOp::Equal,
                Op::Less => BinaryOp::Less,
                Op::Greater => BinaryOp::Greater,
                Op::NotEqual => BinaryOp::NotEqual,
                Op::And => BinaryOp::And,
                Op::Or => BinaryOp::Or,
                Op::Coalesce => BinaryOp::Coalesce,
            },
            Box::new(lower_expr(*right)),
        ),
        E::Ternary(condition, yes, no) => Expr::Ternary(
            Box::new(lower_expr(*condition)),
            Box::new(lower_expr(*yes)),
            Box::new(lower_expr(*no)),
        ),
        E::Elvis(condition, no) => {
            Expr::Elvis(Box::new(lower_expr(*condition)), Box::new(lower_expr(*no)))
        }
        E::Array(items) => Expr::Array(
            items
                .into_iter()
                .map(|(key, value)| (key.map(lower_expr), lower_expr(value)))
                .collect(),
        ),
        E::Call(name, args) => Expr::Call(name, args.into_iter().map(lower_expr).collect()),
        E::CallNamed(name, args) => Expr::CallNamed(
            name,
            args.into_iter()
                .map(|(name, value)| (name, lower_expr(value)))
                .collect(),
        ),
        E::Isset(variables) => Expr::Isset(variables.into_iter().map(lower_expr).collect()),
        E::Empty(value) => Expr::Empty(Box::new(lower_expr(*value))),
        E::Match(subject, arms, default) => Expr::Match(
            Box::new(lower_expr(*subject)),
            arms.into_iter()
                .map(|(conditions, value)| {
                    (
                        conditions.into_iter().map(lower_expr).collect(),
                        lower_expr(value),
                    )
                })
                .collect(),
            default.map(|value| Box::new(lower_expr(*value))),
        ),
        E::NewException(class, message) => {
            Expr::NewException(class, Box::new(lower_expr(*message)))
        }
        E::NewObject(class, args) => {
            Expr::NewObject(class, args.into_iter().map(lower_expr).collect())
        }
        E::Include(path, required) => Expr::Include(Box::new(lower_expr(*path)), required),
        E::Index(array, key) => {
            Expr::Index(Box::new(lower_expr(*array)), Box::new(lower_expr(*key)))
        }
        E::Property(object, name) => Expr::Property(Box::new(lower_expr(*object)), name),
        E::MethodCall(object, name, args) => Expr::MethodCall(
            Box::new(lower_expr(*object)),
            name,
            args.into_iter().map(lower_expr).collect(),
        ),
    }
}

fn lower_destructure_target(target: anilang_syntax::DestructureTarget) -> DestructureTarget {
    match target {
        anilang_syntax::DestructureTarget::Variable { name, by_reference } => {
            DestructureTarget::Variable { name, by_reference }
        }
        anilang_syntax::DestructureTarget::Nested(entries) => DestructureTarget::Nested(
            entries
                .into_iter()
                .map(|(key, target)| (key.map(lower_expr), target.map(lower_destructure_target)))
                .collect(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lowering_builds_compiler_owned_nodes_and_preserves_spans() {
        let syntax =
            anilang_syntax::parse(&anilang_syntax::lex("<?php $n = 2 + 3;").unwrap()).unwrap();
        let hir = lower(syntax);
        let Stmt::Located(span, statement) = &hir.statements[0] else {
            panic!("expected source location in HIR")
        };
        assert_eq!(span.start, 6);
        assert!(
            matches!(statement.as_ref(), Stmt::Assign(name, Expr::Binary(_, BinaryOp::Add, _)) if name == "n")
        );
    }
}

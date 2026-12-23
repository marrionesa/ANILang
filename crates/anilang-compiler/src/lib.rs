pub mod hir;

use anilang_bytecode::{ClassDefinition, Function, Op, SourceMapEntry, Unit, Value};
use anilang_value::{ArrayKey, OrderedArray, SharedArray};
use hir::{BinaryOp as BOp, Expr, Stmt};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
pub fn compile(src: &str) -> Result<Unit, String> {
    let source = if src.trim_start().starts_with("<?php") {
        src.to_owned()
    } else {
        format!("<?php\n{src}")
    };
    let t = anilang_syntax::lex(&source)?;
    let ss = anilang_syntax::parse(&t)?;
    let program = hir::lower(ss);
    let classes = compile_classes(&program.statements);
    let statements = expand_class_methods(program.statements);
    let (mut c, mut functions, source_map) = lower_statements(statements);
    let constants = intern_constants(&mut c, &mut functions);
    for function in &mut functions {
        function.constants = constants.clone();
    }
    Ok(Unit {
        code: c,
        functions,
        constants,
        source_map,
        source_path: None,
        version: anilang_bytecode::BYTECODE_VERSION,
        classes,
    })
}
pub fn compile_file(src: &str, path: impl AsRef<Path>) -> Result<Unit, String> {
    let mut unit = compile(src)?;
    let path: PathBuf = path.as_ref().to_path_buf();
    for function in &mut unit.functions {
        function.source_path = Some(path.clone());
    }
    unit.source_path = Some(path);
    Ok(unit)
}
pub fn compile_with_diagnostics(src: &str) -> Result<Unit, anilang_syntax::Diagnostic> {
    let source = if src.trim_start().starts_with("<?php") {
        src.to_owned()
    } else {
        format!("<?php\n{src}")
    };
    let tokens = anilang_syntax::lex(&source).map_err(|m| {
        anilang_syntax::Diagnostic::new(m, anilang_syntax::Span { start: 0, end: 0 })
    })?;
    let statements = anilang_syntax::parse(&tokens).map_err(|m| {
        anilang_syntax::Diagnostic::new(
            m,
            tokens
                .last()
                .map(|t| t.span)
                .unwrap_or(anilang_syntax::Span { start: 0, end: 0 }),
        )
    })?;
    let program = hir::lower(statements);
    let classes = compile_classes(&program.statements);
    let statements = expand_class_methods(program.statements);
    let (mut c, mut functions, source_map) = lower_statements(statements);
    let constants = intern_constants(&mut c, &mut functions);
    for function in &mut functions {
        function.constants = constants.clone();
    }
    Ok(Unit {
        code: c,
        functions,
        constants,
        source_map,
        source_path: None,
        version: anilang_bytecode::BYTECODE_VERSION,
        classes,
    })
}

fn compile_classes(statements: &[Stmt]) -> Vec<ClassDefinition> {
    statements
        .iter()
        .filter_map(|statement| {
            let statement = match statement {
                Stmt::Located(_, inner) => inner.as_ref(),
                statement => statement,
            };
            let Stmt::Class(class) = statement else {
                return None;
            };
            let properties = class
                .properties
                .iter()
                .filter_map(|property| {
                    let value = property.default.as_ref().and_then(constant_value)?;
                    Some((property.name.clone(), value))
                })
                .collect();
            Some(ClassDefinition {
                name: class.name.clone(),
                extends: class.extends.clone(),
                properties,
            })
        })
        .collect()
}

fn expand_class_methods(mut statements: Vec<Stmt>) -> Vec<Stmt> {
    let mut methods = Vec::new();
    for statement in &statements {
        let statement = match statement {
            Stmt::Located(_, inner) => inner.as_ref(),
            statement => statement,
        };
        if let Stmt::Class(class) = statement {
            for method in &class.methods {
                if let Stmt::Function(name, params, defaults, variadic, body) = method {
                    methods.push(Stmt::Function(
                        format!("{}::{}", class.name, name),
                        params.clone(),
                        defaults.clone(),
                        *variadic,
                        body.clone(),
                    ));
                }
            }
        }
    }
    statements.extend(methods);
    statements
}

fn constant_value(expr: &Expr) -> Option<Value> {
    match expr {
        Expr::Int(value) => Some(Value::Int(*value)),
        Expr::Float(value) => Some(Value::Float(*value)),
        Expr::Str(value) => Some(Value::Str(value.clone())),
        Expr::Bool(value) => Some(Value::Bool(*value)),
        Expr::Null => Some(Value::Null),
        Expr::Array(items) => {
            let mut array = OrderedArray::new();
            for (key, value) in items {
                let value = constant_value(value)?;
                let key = key
                    .as_ref()
                    .and_then(constant_value)
                    .and_then(|value| ArrayKey::from_value(&value));
                let key = key.unwrap_or_else(|| ArrayKey::Int(array.next_free_integer_key()));
                array.set(key, value);
            }
            Some(Value::Array(SharedArray::new(array)))
        }
        _ => None,
    }
}
fn intern_constants(code: &mut [Op], functions: &mut [Function]) -> Vec<Value> {
    let mut constants = Vec::new();
    for instruction in code.iter_mut().chain(
        functions
            .iter_mut()
            .flat_map(|function| function.code.iter_mut()),
    ) {
        if let Op::Const(value) = instruction {
            let index = constants
                .iter()
                .position(|constant| constant == value)
                .unwrap_or_else(|| {
                    constants.push(value.clone());
                    constants.len() - 1
                });
            *instruction = Op::LoadConstant(index);
        }
    }
    constants
}

fn default_value(expr: &Expr) -> Result<Value, String> {
    Ok(match expr {
        Expr::Int(value) => Value::Int(*value),
        Expr::Float(value) => Value::Float(*value),
        Expr::Str(value) => Value::Str(value.clone()),
        Expr::Bool(value) => Value::Bool(*value),
        Expr::Null => Value::Null,
        Expr::Array(entries) => {
            let mut array = OrderedArray::new();
            for (key, value) in entries {
                let key = if let Some(key) = key {
                    ArrayKey::from_value(&default_value(key)?)
                        .ok_or_else(|| "invalid array key in default value".to_owned())?
                } else {
                    ArrayKey::Int(array.next_free_integer_key())
                };
                array.set(key, default_value(value)?);
            }
            Value::Array(SharedArray::new(array))
        }
        _ => return Err("default parameter value must be constant".into()),
    })
}
fn lower_statements(statements: Vec<Stmt>) -> (Vec<Op>, Vec<Function>, Vec<SourceMapEntry>) {
    let mut code = Vec::new();
    let mut functions = Vec::new();
    let mut ctx = Context::default();
    let mut pending: VecDeque<_> = statements.into();
    while let Some(statement) = pending.pop_front() {
        let (span, statement) = match statement {
            Stmt::Located(span, inner) => (Some(span), *inner),
            statement => (None, statement),
        };
        if let Stmt::Namespace(_, body) = statement {
            for statement in body.into_iter().rev() {
                pending.push_front(statement);
            }
            continue;
        }
        if let Stmt::Function(name, params, defaults, variadic, body) = statement {
            let mut function_code = Vec::new();
            let mut function_ctx = Context::default();
            for statement in body {
                emit_stmt(statement, &mut function_code, &mut function_ctx);
            }
            function_code.push(Op::Const(Value::Null));
            function_code.push(Op::Return);
            functions.push(Function {
                name,
                params,
                defaults: defaults
                    .iter()
                    .map(|value| value.as_ref().map(default_value).transpose())
                    .collect::<Result<Vec<_>, _>>()
                    .expect("parser validates constant parameter defaults"),
                variadic,
                code: function_code,
                source_map: normalize_source_map(function_ctx.source_map),
                source_path: None,
                constants: Vec::new(),
            });
        } else {
            let statement = if let Some(span) = span {
                Stmt::Located(span, Box::new(statement))
            } else {
                statement
            };
            emit_stmt(statement, &mut code, &mut ctx);
        }
    }
    code.push(Op::Return);
    (code, functions, normalize_source_map(ctx.source_map))
}
#[derive(Default)]
struct Context {
    break_positions: Vec<usize>,
    continue_target: Option<usize>,
    continue_positions: Vec<usize>,
    source_map: Vec<SourceMapEntry>,
    break_allowed: bool,
    finally_stack: Vec<(usize, usize, Vec<Stmt>)>,
    scope_depth: usize,
    break_target_depth: Option<usize>,
    continue_target_depth: Option<usize>,
    handler_depth: usize,
    break_handler_depth: usize,
    continue_handler_depth: usize,
    temp_id: usize,
}
fn normalize_source_map(entries: Vec<SourceMapEntry>) -> Vec<SourceMapEntry> {
    let mut entries = entries;
    entries.sort_by_key(|entry| entry.instruction);
    entries.dedup_by_key(|entry| entry.instruction);
    entries
}
fn emit_stmt(s: Stmt, c: &mut Vec<Op>, ctx: &mut Context) {
    match s {
        Stmt::Located(span, inner) => {
            let start = c.len();
            let previous_temp_id = ctx.temp_id;
            ctx.temp_id = span.start;
            emit_stmt(*inner, c, ctx);
            ctx.temp_id = previous_temp_id;
            for instruction in start..c.len() {
                ctx.source_map.push(SourceMapEntry {
                    instruction,
                    start: span.start,
                    end: span.end,
                });
            }
        }
        Stmt::Noop => {}
        Stmt::Function(_, _, _, _, _) => {}
        Stmt::Namespace(_, _) | Stmt::NamespaceStart(_) | Stmt::Use(_, _) | Stmt::Class(_) => {}
        Stmt::Throw(value) => {
            emit(value, c);
            c.push(Op::Throw);
        }
        Stmt::Include(path, required) => {
            emit(path, c);
            c.push(Op::Include { required });
            c.push(Op::Pop);
        }
        Stmt::Unset(targets) => {
            for target in targets {
                match target {
                    Expr::Var(name) => c.push(Op::Unset(name)),
                    Expr::Index(array, key) => {
                        if let Expr::Var(name) = *array {
                            emit(*key, c);
                            c.push(Op::ArrayUnset(name));
                        }
                    }
                    _ => unreachable!("parser restricts unset targets"),
                }
            }
        }
        Stmt::Return(value) => {
            emit_active_finalizers(ctx, c, None, None, true);
            if let Some(value) = value {
                emit(value, c);
            } else {
                c.push(Op::Const(Value::Null));
            }
            c.push(Op::Return);
        }
        Stmt::Html(x) => {
            if !x.is_empty() {
                c.push(Op::Const(Value::Str(x)));
                c.push(Op::Echo)
            }
        }
        Stmt::Assign(n, e) => {
            emit(e, c);
            c.push(Op::Store(n))
        }
        Stmt::CoalesceAssign(name, value, key) => {
            if let Some(key_expression) = key {
                let key_temp = format!("__anilang_coalesce_key_{}", ctx.temp_id);
                emit(key_expression, c);
                c.push(Op::Store(key_temp.clone()));
                c.push(Op::Load(name.clone()));
                c.push(Op::Load(key_temp.clone()));
                c.push(Op::ArrayGet);
                let present = c.len();
                c.push(Op::JumpIfNotNull(0));
                c.push(Op::Load(name.clone()));
                c.push(Op::Load(key_temp.clone()));
                emit(value, c);
                c.push(Op::ArraySet);
                c.push(Op::Store(name));
                let end_jump = c.len();
                c.push(Op::Jump(0));
                let present_target = c.len();
                c[present] = Op::JumpIfNotNull(present_target);
                c.push(Op::Pop);
                let end = c.len();
                c[end_jump] = Op::Jump(end);
                c.push(Op::Unset(key_temp));
            } else {
                c.push(Op::Load(name.clone()));
                let present = c.len();
                c.push(Op::JumpIfNotNull(0));
                emit(value, c);
                c.push(Op::Store(name));
                let end_jump = c.len();
                c.push(Op::Jump(0));
                let present_target = c.len();
                c[present] = Op::JumpIfNotNull(present_target);
                c.push(Op::Pop);
                let end = c.len();
                c[end_jump] = Op::Jump(end);
            }
        }
        Stmt::ReferenceAssign(destination, source) => {
            c.push(Op::BindReference(destination, source));
        }
        Stmt::SetIndex(n, index, value) => {
            c.push(Op::Load(n.clone()));
            emit(index, c);
            emit(value, c);
            c.push(Op::ArraySet);
            c.push(Op::Store(n));
        }
        Stmt::SetProperty(name, property, value) => {
            c.push(Op::Load(name.clone()));
            emit(value, c);
            c.push(Op::PropertySet(property));
            c.push(Op::Store(name));
        }
        Stmt::SetIndexReference(array, index, source) => {
            emit(index, c);
            c.push(Op::BindElementReference(array, source));
        }
        Stmt::Destructure(targets, value) => {
            let temporary = format!("__anilang_destructure_{}", ctx.temp_id);
            let reference_source = match &value {
                Expr::Var(name) => Some(name.clone()),
                _ => None,
            };
            ctx.temp_id += 1;
            emit(value, c);
            c.push(Op::Store(temporary.clone()));
            emit_destructure_targets(
                targets,
                &temporary,
                reference_source.as_deref(),
                c,
                ctx,
                &mut Vec::new(),
            );
            c.push(Op::Unset(temporary));
        }
        Stmt::Echo(e) => {
            emit(e, c);
            c.push(Op::Echo)
        }
        Stmt::Print(e) => {
            emit(e, c);
            c.push(Op::Print)
        }
        Stmt::If(cond, then, otherwise) => {
            emit(cond, c);
            let jf = c.len();
            c.push(Op::JumpIfFalse(0));
            for s in then {
                emit_stmt(s, c, ctx);
            }
            if !otherwise.is_empty() {
                let jend = c.len();
                c.push(Op::Jump(0));
                let else_start = c.len();
                c[jf] = Op::JumpIfFalse(else_start);
                for s in otherwise {
                    emit_stmt(s, c, ctx);
                }
                let end = c.len();
                c[jend] = Op::Jump(end);
            } else {
                let end = c.len();
                c[jf] = Op::JumpIfFalse(end);
            }
        }
        Stmt::While(cond, body) => {
            let start = c.len();
            emit(cond, c);
            let jf = c.len();
            c.push(Op::JumpIfFalse(0));
            let mut inner = Context {
                break_positions: Vec::new(),
                continue_target: Some(start),
                continue_positions: Vec::new(),
                source_map: Vec::new(),
                break_allowed: true,
                finally_stack: ctx.finally_stack.clone(),
                scope_depth: ctx.scope_depth + 1,
                break_target_depth: Some(ctx.scope_depth + 1),
                continue_target_depth: Some(ctx.scope_depth + 1),
                handler_depth: ctx.handler_depth,
                break_handler_depth: ctx.handler_depth,
                continue_handler_depth: ctx.handler_depth,
                temp_id: ctx.temp_id,
            };
            for s in body {
                emit_stmt(s, c, &mut inner);
            }
            c.push(Op::Jump(start));
            let end = c.len();
            c[jf] = Op::JumpIfFalse(end);
            for pos in inner.break_positions {
                c[pos] = Op::Jump(end);
            }
            ctx.source_map.extend(inner.source_map);
        }
        Stmt::Break => {
            if ctx.break_allowed {
                emit_handler_pops(ctx.handler_depth, ctx.break_handler_depth, c);
                emit_active_finalizers(
                    ctx,
                    c,
                    ctx.break_target_depth,
                    Some(ctx.break_handler_depth),
                    false,
                );
                ctx.break_positions.push(c.len());
                c.push(Op::Jump(0));
            }
        }
        Stmt::Continue => {
            if let Some(target) = ctx.continue_target {
                emit_handler_pops(ctx.handler_depth, ctx.continue_handler_depth, c);
                emit_active_finalizers(
                    ctx,
                    c,
                    ctx.continue_target_depth,
                    Some(ctx.continue_handler_depth),
                    false,
                );
                c.push(Op::Jump(target));
            } else {
                ctx.continue_positions.push(c.len());
                c.push(Op::Jump(0));
            }
        }
        Stmt::For(init, cond, step, body) => {
            emit_stmt(*init, c, ctx);
            let start = c.len();
            emit(cond, c);
            let jf = c.len();
            c.push(Op::JumpIfFalse(0));
            let mut inner = Context {
                break_allowed: true,
                finally_stack: ctx.finally_stack.clone(),
                scope_depth: ctx.scope_depth + 1,
                break_target_depth: Some(ctx.scope_depth + 1),
                continue_target_depth: Some(ctx.scope_depth + 1),
                break_handler_depth: ctx.handler_depth,
                continue_handler_depth: ctx.handler_depth,
                ..Context::default()
            };
            for s in body {
                emit_stmt(s, c, &mut inner);
            }
            let step_at = c.len();
            inner.continue_target = Some(step_at);
            for pos in inner.continue_positions {
                c[pos] = Op::Jump(step_at);
            }
            emit_stmt(*step, c, ctx);
            c.push(Op::Jump(start));
            let end = c.len();
            c[jf] = Op::JumpIfFalse(end);
            for p in inner.break_positions {
                c[p] = Op::Jump(end);
            }
            ctx.source_map.extend(inner.source_map);
        }
        Stmt::Foreach(iterable, key_variable, value_variable, by_reference, body) => {
            let prefix = format!("__anilang_foreach_{}", ctx.temp_id);
            let array = if by_reference {
                match &iterable {
                    Expr::Var(name) => name.clone(),
                    _ => unreachable!("by-reference foreach requires a variable"),
                }
            } else {
                format!("{prefix}_array")
            };
            let keys = format!("{prefix}_keys");
            let index = format!("{prefix}_index");
            let key = format!("{prefix}_key");

            if by_reference {
                c.push(Op::Load(array.clone()));
            } else {
                emit(iterable, c);
                c.push(Op::Store(array.clone()));
                c.push(Op::Load(array.clone()));
            }
            c.push(Op::Call("array_keys".into(), 1));
            c.push(Op::Store(keys.clone()));
            c.push(Op::Const(Value::Int(0)));
            c.push(Op::Store(index.clone()));

            let start = c.len();
            c.push(Op::Load(index.clone()));
            c.push(Op::Load(keys.clone()));
            c.push(Op::Call("count".into(), 1));
            c.push(Op::Less);
            let exit = c.len();
            c.push(Op::JumpIfFalse(0));

            c.push(Op::Load(keys.clone()));
            c.push(Op::Load(index.clone()));
            c.push(Op::ArrayGet);
            c.push(Op::Store(key.clone()));
            if let Some(key_variable) = key_variable {
                c.push(Op::Load(key.clone()));
                c.push(Op::Store(key_variable));
            }
            if by_reference {
                c.push(Op::Load(key.clone()));
                c.push(Op::BindForeachElementReference(
                    array.clone(),
                    value_variable,
                ));
            } else {
                c.push(Op::Load(array.clone()));
                c.push(Op::Load(key.clone()));
                c.push(Op::ArrayGet);
                c.push(Op::Store(value_variable));
            }

            let mut inner = Context {
                break_allowed: true,
                finally_stack: ctx.finally_stack.clone(),
                scope_depth: ctx.scope_depth + 1,
                break_target_depth: Some(ctx.scope_depth + 1),
                continue_target_depth: Some(ctx.scope_depth + 1),
                break_handler_depth: ctx.handler_depth,
                continue_handler_depth: ctx.handler_depth,
                temp_id: ctx.temp_id,
                ..Context::default()
            };
            for statement in body {
                emit_stmt(statement, c, &mut inner);
            }
            let step_at = c.len();
            for position in inner.continue_positions.drain(..) {
                c[position] = Op::Jump(step_at);
            }
            c.push(Op::Load(index.clone()));
            c.push(Op::Const(Value::Int(1)));
            c.push(Op::Add);
            c.push(Op::Store(index.clone()));
            c.push(Op::Jump(start));
            let end = c.len();
            c[exit] = Op::JumpIfFalse(end);
            for position in inner.break_positions {
                c[position] = Op::Jump(end);
            }
            let mut temporaries = vec![keys, index, key];
            if !by_reference {
                temporaries.push(array);
            }
            for temporary in temporaries {
                c.push(Op::Unset(temporary));
            }
            ctx.source_map.extend(inner.source_map);
        }
        Stmt::Switch(subject, arms) => {
            emit(subject, c);
            let table_at = c.len();
            c.push(Op::JumpTable(Vec::new(), 0));
            let mut cases = Vec::new();
            let mut default = None;
            let mut inner = Context {
                break_allowed: true,
                continue_target: ctx.continue_target,
                finally_stack: ctx.finally_stack.clone(),
                scope_depth: ctx.scope_depth + 1,
                break_target_depth: Some(ctx.scope_depth + 1),
                continue_target_depth: ctx.continue_target_depth,
                break_handler_depth: ctx.handler_depth,
                continue_handler_depth: ctx.continue_handler_depth,
                ..Context::default()
            };
            for (value, body) in arms {
                let target = c.len();
                if let Some(value) = value {
                    let Some(value) = literal_value(&value) else {
                        continue;
                    };
                    cases.push((value, target));
                } else {
                    default = Some(target);
                }
                for statement in body {
                    emit_stmt(statement, c, &mut inner);
                }
            }
            let end = c.len();
            c[table_at] = Op::JumpTable(cases, default.unwrap_or(end));
            for position in inner.break_positions {
                c[position] = Op::Jump(end);
            }
            ctx.source_map.extend(inner.source_map);
            ctx.continue_positions.extend(inner.continue_positions);
        }
        Stmt::Try(body, catch, finally) => {
            let has_finally = !finally.is_empty();
            let mut active_finalizers = ctx.finally_stack.clone();
            if has_finally {
                active_finalizers.push((ctx.scope_depth, ctx.handler_depth, finally.clone()));
            }
            let mut body_ctx = Context {
                break_allowed: ctx.break_allowed,
                continue_target: ctx.continue_target,
                finally_stack: active_finalizers.clone(),
                scope_depth: ctx.scope_depth,
                break_target_depth: ctx.break_target_depth,
                continue_target_depth: ctx.continue_target_depth,
                handler_depth: ctx.handler_depth + usize::from(catch.is_some() || has_finally),
                break_handler_depth: ctx.break_handler_depth,
                continue_handler_depth: ctx.continue_handler_depth,
                ..Context::default()
            };
            let handler_at = c.len();
            if let Some((_, variable, _)) = &catch {
                c.push(Op::PushExceptionHandler {
                    target: 0,
                    variable: variable.clone(),
                });
            } else if has_finally {
                c.push(Op::PushExceptionHandler {
                    target: 0,
                    variable: "__anilang_pending_exception".into(),
                });
            }
            for statement in body {
                emit_stmt(statement, c, &mut body_ctx);
            }
            if catch.is_some() || has_finally {
                c.push(Op::PopExceptionHandler);
            }
            emit_finally(&finally, c, ctx);
            let normal_exit = if catch.is_some() || has_finally {
                let at = c.len();
                c.push(Op::Jump(0));
                Some(at)
            } else {
                None
            };

            if let Some((exception_type, variable, catch_body)) = catch {
                let catch_target = c.len();
                if let Op::PushExceptionHandler { target, .. } = &mut c[handler_at] {
                    *target = catch_target;
                }
                let type_check_at = c.len();
                c.push(Op::JumpIfExceptionType {
                    variable: variable.clone(),
                    exception_type: exception_type.clone(),
                    target: 0,
                });
                if has_finally {
                    emit_finally(&finally, c, ctx);
                }
                c.push(Op::Load(variable.clone()));
                c.push(Op::Throw);
                let catch_body_target = c.len();
                if let Op::JumpIfExceptionType { target, .. } = &mut c[type_check_at] {
                    *target = catch_body_target;
                }
                let rethrow_handler = if has_finally {
                    let at = c.len();
                    c.push(Op::PushExceptionHandler {
                        target: 0,
                        variable: "__anilang_pending_exception".into(),
                    });
                    Some(at)
                } else {
                    None
                };
                let mut catch_ctx = Context {
                    break_allowed: ctx.break_allowed,
                    continue_target: ctx.continue_target,
                    finally_stack: active_finalizers,
                    scope_depth: ctx.scope_depth,
                    break_target_depth: ctx.break_target_depth,
                    continue_target_depth: ctx.continue_target_depth,
                    handler_depth: ctx.handler_depth + usize::from(has_finally),
                    break_handler_depth: ctx.break_handler_depth,
                    continue_handler_depth: ctx.continue_handler_depth,
                    ..Context::default()
                };
                for statement in catch_body {
                    emit_stmt(statement, c, &mut catch_ctx);
                }
                ctx.break_positions.extend(catch_ctx.break_positions);
                ctx.continue_positions.extend(catch_ctx.continue_positions);
                ctx.source_map.extend(catch_ctx.source_map);
                if rethrow_handler.is_some() {
                    c.push(Op::PopExceptionHandler);
                }
                emit_finally(&finally, c, ctx);
                let catch_jump = if has_finally {
                    let at = c.len();
                    c.push(Op::Jump(0));
                    Some(at)
                } else {
                    None
                };
                if let Some(handler_at) = rethrow_handler {
                    let rethrow_target = c.len();
                    if let Op::PushExceptionHandler { target, .. } = &mut c[handler_at] {
                        *target = rethrow_target;
                    }
                    emit_finally(&finally, c, ctx);
                    c.push(Op::Load("__anilang_pending_exception".into()));
                    c.push(Op::Throw);
                }
                let end = c.len();
                if let Some(jump) = catch_jump {
                    c[jump] = Op::Jump(end);
                }
            } else if has_finally {
                let rethrow_target = c.len();
                if let Op::PushExceptionHandler { target, .. } = &mut c[handler_at] {
                    *target = rethrow_target;
                }
                emit_finally(&finally, c, ctx);
                c.push(Op::Load("__anilang_pending_exception".into()));
                c.push(Op::Throw);
            }

            let end = c.len();
            if let Some(jump) = normal_exit {
                c[jump] = Op::Jump(end);
            }
            ctx.break_positions.extend(body_ctx.break_positions);
            ctx.continue_positions.extend(body_ctx.continue_positions);
            ctx.source_map.extend(body_ctx.source_map);
        }
    }
}

fn emit_destructure_targets(
    targets: Vec<(Option<Expr>, Option<hir::DestructureTarget>)>,
    source: &str,
    reference_source: Option<&str>,
    code: &mut Vec<Op>,
    context: &mut Context,
    path: &mut Vec<String>,
) {
    for (position, (key, target)) in targets.into_iter().enumerate() {
        if let Some(target) = target {
            let key_temp = format!("__anilang_destructure_key_{}", context.temp_id);
            context.temp_id += 1;
            if let Some(key) = key {
                emit(key, code);
            } else {
                code.push(Op::Const(Value::Int(position as i64)));
            }
            code.push(Op::Store(key_temp.clone()));
            path.push(key_temp.clone());
            if matches!(
                target,
                hir::DestructureTarget::Variable {
                    by_reference: true,
                    ..
                }
            ) {
                let Some(array_name) = reference_source else {
                    unreachable!("parser requires a variable for reference destructuring")
                };
                for key in path.iter() {
                    code.push(Op::Load(key.clone()));
                }
                if let hir::DestructureTarget::Variable { name, .. } = target {
                    code.push(Op::BindDestructurePath(
                        array_name.to_owned(),
                        path.len(),
                        name,
                    ));
                }
            } else {
                code.push(Op::Load(source.to_owned()));
                code.push(Op::Load(key_temp.clone()));
                code.push(Op::ArrayGet);
                match target {
                    hir::DestructureTarget::Variable { name, .. } => code.push(Op::Store(name)),
                    hir::DestructureTarget::Nested(children) => {
                        let nested = format!("__anilang_destructure_{}", context.temp_id);
                        context.temp_id += 1;
                        code.push(Op::Store(nested.clone()));
                        emit_destructure_targets(
                            children,
                            &nested,
                            reference_source,
                            code,
                            context,
                            path,
                        );
                        code.push(Op::Unset(nested));
                    }
                }
            }
            path.pop();
            code.push(Op::Unset(key_temp));
        }
    }
}

fn emit_finally(finally: &[Stmt], code: &mut Vec<Op>, ctx: &mut Context) {
    for statement in finally {
        let mut finalizer_ctx = Context {
            break_allowed: ctx.break_allowed,
            continue_target: ctx.continue_target,
            finally_stack: ctx.finally_stack.clone(),
            scope_depth: ctx.scope_depth,
            break_target_depth: ctx.break_target_depth,
            continue_target_depth: ctx.continue_target_depth,
            handler_depth: ctx.handler_depth,
            break_handler_depth: ctx.break_handler_depth,
            continue_handler_depth: ctx.continue_handler_depth,
            ..Context::default()
        };
        emit_stmt(statement.clone(), code, &mut finalizer_ctx);
        ctx.source_map.extend(finalizer_ctx.source_map);
    }
}

fn emit_active_finalizers(
    ctx: &mut Context,
    code: &mut Vec<Op>,
    target_depth: Option<usize>,
    base_handler_depth: Option<usize>,
    unwind_handlers: bool,
) {
    let active = ctx.finally_stack.clone();
    let mut handler_depth = base_handler_depth.unwrap_or(ctx.handler_depth);
    for index in (0..active.len()).rev() {
        if target_depth.is_some_and(|depth| active[index].0 < depth) {
            continue;
        }
        if unwind_handlers {
            emit_handler_pops(handler_depth, active[index].1, code);
            handler_depth = active[index].1;
        }
        let mut finalizer_ctx = Context {
            break_allowed: ctx.break_allowed,
            continue_target: ctx.continue_target,
            finally_stack: active[..index].to_vec(),
            scope_depth: ctx.scope_depth,
            break_target_depth: ctx.break_target_depth,
            continue_target_depth: ctx.continue_target_depth,
            handler_depth,
            break_handler_depth: ctx.break_handler_depth,
            continue_handler_depth: ctx.continue_handler_depth,
            ..Context::default()
        };
        for statement in active[index].2.clone() {
            emit_stmt(statement, code, &mut finalizer_ctx);
        }
        ctx.source_map.extend(finalizer_ctx.source_map);
    }
}

fn emit_handler_pops(current: usize, target: usize, code: &mut Vec<Op>) {
    for _ in target..current {
        code.push(Op::PopExceptionHandler);
    }
}
fn literal_value(expression: &Expr) -> Option<Value> {
    match expression {
        Expr::Int(n) => Some(Value::Int(*n)),
        Expr::Float(n) => Some(Value::Float(*n)),
        Expr::Str(s) => Some(Value::Str(s.clone())),
        Expr::Bool(b) => Some(Value::Bool(*b)),
        Expr::Null => Some(Value::Null),
        _ => None,
    }
}
fn emit(e: Expr, c: &mut Vec<Op>) {
    match e {
        Expr::Int(n) => c.push(Op::Const(Value::Int(n))),
        Expr::Float(n) => c.push(Op::Const(Value::Float(n))),
        Expr::Str(s) => c.push(Op::Const(Value::Str(s))),
        Expr::Bool(b) => c.push(Op::Const(Value::Bool(b))),
        Expr::Null => c.push(Op::Const(Value::Null)),
        Expr::Var(n) => c.push(Op::Load(n)),
        Expr::Binary(a, BOp::Coalesce, b) => {
            emit(*a, c);
            let jump = c.len();
            c.push(Op::JumpIfNotNull(0));
            emit(*b, c);
            c[jump] = Op::JumpIfNotNull(c.len());
        }
        Expr::Ternary(condition, yes, no) => {
            emit(*condition, c);
            let branch = c.len();
            c.push(Op::JumpIfFalse(0));
            emit(*yes, c);
            let end_jump = c.len();
            c.push(Op::Jump(0));
            let no_start = c.len();
            c[branch] = Op::JumpIfFalse(no_start);
            emit(*no, c);
            c[end_jump] = Op::Jump(c.len());
        }
        Expr::Elvis(condition, no) => {
            emit(*condition, c);
            c.push(Op::Dup);
            let fallback = c.len();
            c.push(Op::JumpIfFalse(0));
            let end_jump = c.len();
            c.push(Op::Jump(0));
            let fallback_at = c.len();
            c[fallback] = Op::JumpIfFalse(fallback_at);
            c.push(Op::Pop);
            emit(*no, c);
            c[end_jump] = Op::Jump(c.len());
        }
        Expr::Isset(variables) => {
            let mut end_jumps = Vec::new();
            for variable in variables {
                emit(variable, c);
                let non_null = c.len();
                c.push(Op::JumpIfNotNull(0));
                c.push(Op::Const(Value::Bool(false)));
                end_jumps.push(c.len());
                c.push(Op::Jump(0));
                let present = c.len();
                c[non_null] = Op::JumpIfNotNull(present);
                c.push(Op::Pop);
            }
            c.push(Op::Const(Value::Bool(true)));
            let end = c.len();
            for jump in end_jumps {
                c[jump] = Op::Jump(end);
            }
        }
        Expr::Empty(value) => {
            emit(*value, c);
            c.push(Op::IsEmpty);
        }
        Expr::Match(subject, arms, default) => {
            emit(*subject, c);
            let mut end_jumps = Vec::new();
            for (conditions, value) in arms {
                for condition in conditions {
                    c.push(Op::Dup);
                    emit(condition, c);
                    c.push(Op::StrictEqual);
                    let next_condition = c.len();
                    c.push(Op::JumpIfFalse(0));
                    c.push(Op::Pop);
                    emit(value.clone(), c);
                    end_jumps.push(c.len());
                    c.push(Op::Jump(0));
                    let next = c.len();
                    c[next_condition] = Op::JumpIfFalse(next);
                }
            }
            c.push(Op::Pop);
            if let Some(default) = default {
                emit(*default, c);
            } else {
                c.push(Op::Const(Value::Str("Unhandled match value".into())));
                c.push(Op::MakeException("UnhandledMatchError".into()));
                c.push(Op::Throw);
            }
            let end = c.len();
            for jump in end_jumps {
                c[jump] = Op::Jump(end);
            }
        }
        Expr::Binary(a, o, b) => {
            emit(*a, c);
            emit(*b, c);
            c.push(match o {
                BOp::Add => Op::Add,
                BOp::Sub => Op::Sub,
                BOp::Mul => Op::Mul,
                BOp::Div => Op::Div,
                BOp::Concat => Op::Concat,
                BOp::Equal => Op::Equal,
                BOp::Less => Op::Less,
                BOp::Greater => Op::Greater,
                BOp::NotEqual => Op::NotEqual,
                BOp::And => Op::And,
                BOp::Or => Op::Or,
                BOp::Coalesce => unreachable!("coalescing has dedicated short-circuit lowering"),
            })
        }
        Expr::Array(items) => {
            let n = items.len();
            let assoc = items.iter().any(|(k, _)| k.is_some());
            let keyed = items.iter().map(|(key, _)| key.is_some()).collect();
            for (key, value) in items {
                if let Some(key) = key {
                    emit(key, c);
                }
                emit(value, c);
            }
            c.push(if assoc {
                Op::BuildAssocArray(keyed)
            } else {
                Op::BuildArray(n)
            });
        }
        Expr::Call(name, args) => {
            let n = args.len();
            if name == "array_pop" && n == 1 {
                if let Expr::Var(var) = args[0].clone() {
                    c.push(Op::ArrayPop(var.clone()));
                } else {
                    for arg in args {
                        emit(arg, c);
                    }
                    c.push(Op::Call(name, n));
                }
            } else if name == "array_shift" && n == 1 {
                if let Expr::Var(var) = args[0].clone() {
                    c.push(Op::ArrayShift(var));
                } else {
                    for arg in args {
                        emit(arg, c);
                    }
                    c.push(Op::Call(name, n));
                }
            } else if name == "array_unshift" && n >= 2 {
                if let Expr::Var(var) = args[0].clone() {
                    for arg in args.into_iter().skip(1) {
                        emit(arg, c);
                    }
                    c.push(Op::ArrayUnshift(var, n - 1));
                } else {
                    for arg in args {
                        emit(arg, c);
                    }
                    c.push(Op::Call(name, n));
                }
            } else if name == "array_push" && n >= 2 {
                if let Expr::Var(var) = args[0].clone() {
                    for arg in args.into_iter().skip(1) {
                        emit(arg, c);
                    }
                    c.push(Op::ArrayPush(var, n - 1));
                } else {
                    for arg in args {
                        emit(arg, c);
                    }
                    c.push(Op::Call(name, n));
                }
            } else {
                for arg in args {
                    emit(arg, c);
                }
                c.push(Op::Call(name, n));
            }
        }
        Expr::CallNamed(name, args) => {
            for (_, argument) in &args {
                emit(argument.clone(), c);
            }
            c.push(Op::CallNamed(
                name,
                args.into_iter().map(|(name, _)| name).collect(),
            ));
        }
        Expr::NewException(class, message) => {
            emit(*message, c);
            c.push(Op::MakeException(class));
        }
        Expr::NewObject(class, args) => {
            let count = args.len();
            for arg in args {
                emit(arg, c);
            }
            c.push(Op::MakeObject(class, count));
        }
        Expr::Include(path, required) => {
            emit(*path, c);
            c.push(Op::Include { required });
        }
        Expr::Index(array, index) => {
            emit(*array, c);
            emit(*index, c);
            c.push(Op::ArrayGet);
        }
        Expr::Property(object, name) => {
            emit(*object, c);
            c.push(Op::PropertyGet(name));
        }
        Expr::MethodCall(object, method, args) => {
            emit(*object, c);
            let count = args.len();
            for arg in args {
                emit(arg, c);
            }
            c.push(Op::MethodCall(method, count));
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn constants_are_deduplicated_and_shared_with_function_code() {
        let unit = super::compile(
            "<?php echo 7; echo 7; function identity($value) { return 'same'; } echo identity(1);",
        )
        .unwrap();
        assert_eq!(
            unit.constants
                .iter()
                .filter(|value| **value == anilang_bytecode::Value::Int(7))
                .count(),
            1
        );
        assert!(
            unit.code
                .iter()
                .all(|op| !matches!(op, anilang_bytecode::Op::Const(_)))
        );
        assert!(
            unit.functions[0]
                .code
                .iter()
                .all(|op| !matches!(op, anilang_bytecode::Op::Const(_)))
        );
    }

    #[test]
    fn source_maps_track_top_level_and_function_instructions() {
        let source = "<?php\n$x = 2;\necho $x;\nfunction f() { return 3; }";
        let unit = super::compile(source).unwrap();
        let echo_pc = unit
            .code
            .iter()
            .position(|op| matches!(op, anilang_bytecode::Op::Echo))
            .unwrap();
        let mapped_echo = unit
            .source_map
            .iter()
            .find(|entry| entry.instruction == echo_pc)
            .unwrap();
        assert_eq!(&source[mapped_echo.start..mapped_echo.end], "echo $x;");

        let function = &unit.functions[0];
        let return_pc = function
            .code
            .iter()
            .position(|op| matches!(op, anilang_bytecode::Op::Return))
            .unwrap();
        let mapped_return = function
            .source_map
            .iter()
            .find(|entry| entry.instruction == return_pc)
            .unwrap();
        assert_eq!(&source[mapped_return.start..mapped_return.end], "return 3;");
    }

    #[test]
    fn compiled_file_associates_path_with_unit_and_functions() {
        let path = std::path::PathBuf::from("src/example.php");
        let unit = super::compile_file("<?php function f() { return 1; }", &path).unwrap();
        assert_eq!(unit.source_path.as_deref(), Some(path.as_path()));
        assert_eq!(
            unit.functions[0].source_path.as_deref(),
            Some(path.as_path())
        );
    }

    #[test]
    fn compiles_expression_and_assignment() {
        let unit = super::compile("<?php $answer = 2 + 3 * 4; echo $answer;").unwrap();
        assert!(unit.code.len() >= 8);
    }

    #[test]
    fn compiles_plain_anilang_without_php_tags() {
        let unit = super::compile("$message = \"hello\"; print $message;").unwrap();
        assert!(!unit.code.is_empty());
    }

    #[test]
    fn php_text_inside_plain_source_does_not_disable_anilang_mode() {
        let unit = super::compile("$message = \"<?php is text\"; print $message;").unwrap();
        assert!(!unit.code.is_empty());
    }
}

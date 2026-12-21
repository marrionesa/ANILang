#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}
impl Span {
    pub fn line_col(&self, source: &str) -> (usize, usize) {
        let prefix = &source[..self.start.min(source.len())];
        let line = prefix.bytes().filter(|b| *b == b'\n').count() + 1;
        let col = prefix
            .rsplit('\n')
            .next()
            .map(|s| s.chars().count() + 1)
            .unwrap_or(1);
        (line, col)
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct Diagnostic {
    pub message: String,
    pub span: Span,
}
impl Diagnostic {
    pub fn new(message: impl Into<String>, span: Span) -> Self {
        Self {
            message: message.into(),
            span,
        }
    }
    pub fn render(&self, source: &str) -> String {
        let (line, col) = self.span.line_col(source);
        format!("{}:{}: {}", line, col, self.message)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    OpenPhp,
    ClosePhp,
    Variable(String),
    Ident(String),
    Number(i64),
    Float(f64),
    String(String),
    Echo,
    Print,
    True,
    False,
    Null,
    Plus,
    Minus,
    Star,
    Slash,
    Dot,
    Ellipsis,
    Equal,
    EqualEqual,
    Less,
    Greater,
    QuestionQuestion,
    QuestionQuestionEqual,
    Question,
    BangEqual,
    AndAnd,
    Ampersand,
    OrOr,
    Semicolon,
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Comma,
    Colon,
    FatArrow,
    Arrow,
    Eof,
    Html(String),
}
#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LexerState {
    Html,
    Php,
}

pub fn lex(source: &str) -> Result<Vec<Token>, String> {
    let b = source.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    let mut state = LexerState::Html;
    while i < b.len() {
        if state == LexerState::Html {
            if source[i..].starts_with("<?php") {
                out.push(Token {
                    kind: TokenKind::OpenPhp,
                    span: Span {
                        start: i,
                        end: i + 5,
                    },
                });
                i += 5;
                state = LexerState::Php;
            } else if source[i..].starts_with("<?=") {
                out.push(Token {
                    kind: TokenKind::OpenPhp,
                    span: Span {
                        start: i,
                        end: i + 3,
                    },
                });
                i += 3;
                state = LexerState::Php;
            } else {
                let s = i;
                while i < b.len() && !source[i..].starts_with("<?") {
                    i += source[i..].chars().next().map(char::len_utf8).unwrap_or(1);
                }
                out.push(Token {
                    kind: TokenKind::Html(source[s..i].to_string()),
                    span: Span { start: s, end: i },
                });
            }
            continue;
        }
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= b.len() {
            break;
        }
        if source[i..].starts_with("?>") {
            out.push(Token {
                kind: TokenKind::ClosePhp,
                span: Span {
                    start: i,
                    end: i + 2,
                },
            });
            i += 2;
            state = LexerState::Html;
            continue;
        }
        if source[i..].starts_with("<<<") {
            let start = i;
            i += 3;
            while i < b.len() && (b[i] == b' ' || b[i] == b'\t') {
                i += 1;
            }
            let quoted = i < b.len() && (b[i] == b'\'' || b[i] == b'"');
            if quoted {
                i += 1;
            }
            let label_start = i;
            while i < b.len() && b[i] != b'\n' && (!quoted || b[i] != b'\'') {
                i += 1;
            }
            let label = source[label_start..i].trim().trim_matches(['\'', '"']);
            if label.is_empty() || i >= b.len() {
                return Err("invalid heredoc label".into());
            }
            if quoted && b[i] == b'\'' {
                i += 1;
            }
            while i < b.len() && (b[i] == b' ' || b[i] == b'\t') {
                i += 1;
            }
            if i >= b.len() || b[i] != b'\n' {
                return Err("heredoc label must end at line break".into());
            }
            i += 1;
            let content_start = i;
            let terminator = format!("\n{label}");
            let relative_end = source[content_start..]
                .find(&terminator)
                .ok_or_else(|| "unterminated heredoc".to_owned())?;
            let content_end = content_start + relative_end;
            let content = source[content_start..content_end].to_owned();
            i = content_end + terminator.len();
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            if i < b.len() {
                i += 1;
            }
            out.push(Token {
                kind: TokenKind::String(content),
                span: Span { start, end: i },
            });
            continue;
        }
        if source[i..].starts_with("//") || source[i..].starts_with('#') {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        let s = i;
        let c = b[i];
        let kind = match c {
            b'$' => {
                i += 1;
                let st = i;
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                    i += 1;
                }
                TokenKind::Variable(source[st..i].to_string())
            }
            b'"' | b'\'' => {
                let q = c;
                i += 1;
                let st = i;
                while i < b.len() && b[i] != q {
                    i += 1;
                }
                let v = source[st..i]
                    .replace("\\n", "\n")
                    .replace("\\t", "\t")
                    .replace("\\\\", "\\");
                if i < b.len() {
                    i += 1;
                }
                TokenKind::String(v)
            }
            b'0'..=b'9' => {
                while i < b.len() && b[i].is_ascii_digit() {
                    i += 1;
                }
                if i < b.len() && b[i] == b'.' && i + 1 < b.len() && b[i + 1].is_ascii_digit() {
                    i += 1;
                    while i < b.len() && b[i].is_ascii_digit() {
                        i += 1;
                    }
                    TokenKind::Float(source[s..i].parse().unwrap())
                } else {
                    TokenKind::Number(source[s..i].parse().unwrap())
                }
            }
            b'\\' => {
                i += 1;
                if i == b.len() || !(b[i].is_ascii_alphabetic() || b[i] == b'_') {
                    return Err(format!(
                        "expected identifier after namespace separator at {s}"
                    ));
                }
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] == b'\\')
                {
                    i += 1;
                }
                if b[i - 1] == b'\\' {
                    return Err(format!("namespace name cannot end with separator at {s}"));
                }
                TokenKind::Ident(source[s..i].to_string())
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] == b'\\')
                {
                    i += 1;
                }
                if b[i - 1] == b'\\' {
                    return Err(format!("namespace name cannot end with separator at {s}"));
                }
                match &source[s..i] {
                    "echo" => TokenKind::Echo,
                    "print" => TokenKind::Print,
                    "true" => TokenKind::True,
                    "false" => TokenKind::False,
                    "null" => TokenKind::Null,
                    _ => TokenKind::Ident(source[s..i].to_string()),
                }
            }
            b'+' => {
                i += 1;
                TokenKind::Plus
            }
            b'-' => {
                i += 1;
                if i < b.len() && b[i] == b'>' {
                    i += 1;
                    TokenKind::Arrow
                } else {
                    TokenKind::Minus
                }
            }
            b'*' => {
                i += 1;
                TokenKind::Star
            }
            b'/' => {
                i += 1;
                TokenKind::Slash
            }
            b'.' => {
                if i + 2 < b.len() && b[i + 1] == b'.' && b[i + 2] == b'.' {
                    i += 3;
                    TokenKind::Ellipsis
                } else {
                    i += 1;
                    TokenKind::Dot
                }
            }
            b'=' => {
                i += 1;
                if i < b.len() && b[i] == b'=' {
                    i += 1;
                    TokenKind::EqualEqual
                } else if i < b.len() && b[i] == b'>' {
                    i += 1;
                    TokenKind::FatArrow
                } else {
                    TokenKind::Equal
                }
            }
            b'<' => {
                i += 1;
                TokenKind::Less
            }
            b'>' => {
                i += 1;
                TokenKind::Greater
            }
            b'?' => {
                i += 1;
                if i < b.len() && b[i] == b'?' {
                    i += 1;
                    if i < b.len() && b[i] == b'=' {
                        i += 1;
                        TokenKind::QuestionQuestionEqual
                    } else {
                        TokenKind::QuestionQuestion
                    }
                } else {
                    TokenKind::Question
                }
            }
            b'!' => {
                i += 1;
                if i < b.len() && b[i] == b'=' {
                    i += 1;
                    TokenKind::BangEqual
                } else {
                    return Err("unexpected !".into());
                }
            }
            b'&' => {
                i += 1;
                if i < b.len() && b[i] == b'&' {
                    i += 1;
                    TokenKind::AndAnd
                } else {
                    TokenKind::Ampersand
                }
            }
            b'|' => {
                i += 1;
                if i < b.len() && b[i] == b'|' {
                    i += 1;
                    TokenKind::OrOr
                } else {
                    return Err("unexpected |".into());
                }
            }
            b';' => {
                i += 1;
                TokenKind::Semicolon
            }
            b'(' => {
                i += 1;
                TokenKind::LParen
            }
            b')' => {
                i += 1;
                TokenKind::RParen
            }
            b'{' => {
                i += 1;
                TokenKind::LBrace
            }
            b'}' => {
                i += 1;
                TokenKind::RBrace
            }
            b'[' => {
                i += 1;
                TokenKind::LBracket
            }
            b']' => {
                i += 1;
                TokenKind::RBracket
            }
            b',' => {
                i += 1;
                TokenKind::Comma
            }
            b':' => {
                i += 1;
                TokenKind::Colon
            }
            _ => return Err(format!("unexpected character at {i}")),
        };
        out.push(Token {
            kind,
            span: Span { start: s, end: i },
        });
    }
    out.push(Token {
        kind: TokenKind::Eof,
        span: Span {
            start: b.len(),
            end: b.len(),
        },
    });
    Ok(out)
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Int(i64),
    Float(f64),
    Str(String),
    Bool(bool),
    Null,
    Var(String),
    Binary(Box<Expr>, Op, Box<Expr>),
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
    Index(Box<Expr>, Box<Expr>),
    Property(Box<Expr>, String),
    MethodCall(Box<Expr>, String, Vec<Expr>),
}

fn is_constant_default(expr: &Expr) -> bool {
    match expr {
        Expr::Int(_) | Expr::Float(_) | Expr::Str(_) | Expr::Bool(_) | Expr::Null => true,
        Expr::Array(entries) => entries.iter().all(|(key, value)| {
            key.as_ref().is_none_or(is_constant_default) && is_constant_default(value)
        }),
        _ => false,
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct ClassProperty {
    pub visibility: String,
    pub name: String,
    pub default: Option<Expr>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct ClassDecl {
    pub name: String,
    pub extends: Option<String>,
    pub implements: Vec<String>,
    pub properties: Vec<ClassProperty>,
    pub methods: Vec<Stmt>,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Op {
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
    Class(ClassDecl),
}

fn destructure_has_reference(target: &DestructureTarget) -> bool {
    match target {
        DestructureTarget::Variable { by_reference, .. } => *by_reference,
        DestructureTarget::Nested(entries) => entries
            .iter()
            .filter_map(|(_, target)| target.as_ref())
            .any(destructure_has_reference),
    }
}
pub fn parse(tokens: &[Token]) -> Result<Vec<Stmt>, String> {
    let mut p = Parser {
        tokens,
        pos: 0,
        namespace: String::new(),
        imports: std::collections::BTreeMap::new(),
        in_class: false,
    };
    let mut s = Vec::new();
    while !matches!(p.peek(), TokenKind::Eof) {
        s.push(p.stmt()?);
    }
    Ok(s)
}
pub fn parse_with_diagnostics(source: &str) -> Result<Vec<Stmt>, Diagnostic> {
    let tokens =
        lex(source).map_err(|message| Diagnostic::new(message, Span { start: 0, end: 0 }))?;
    parse(&tokens).map_err(|message| {
        let span = tokens
            .last()
            .map(|t| t.span)
            .unwrap_or(Span { start: 0, end: 0 });
        Diagnostic::new(message, span)
    })
}
struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    namespace: String,
    imports: std::collections::BTreeMap<String, String>,
    in_class: bool,
}
impl<'a> Parser<'a> {
    fn peek(&self) -> &TokenKind {
        &self.tokens[self.pos].kind
    }
    fn take(&mut self) -> TokenKind {
        let k = self.tokens[self.pos].kind.clone();
        self.pos += 1;
        k
    }
    fn resolve_name(&self, name: String) -> String {
        if name.starts_with('\\') {
            name.trim_start_matches('\\').to_string()
        } else {
            let mut parts = name.splitn(2, '\\');
            let first = parts.next().unwrap_or_default();
            if let Some(import) = self.imports.get(&first.to_ascii_lowercase()) {
                return match parts.next() {
                    Some(rest) => format!("{import}\\{rest}"),
                    None => import.clone(),
                };
            }
            if self.namespace.is_empty() {
                name
            } else {
                format!("{}\\{}", self.namespace, name)
            }
        }
    }
    fn stmt(&mut self) -> Result<Stmt, String> {
        if matches!(self.peek(), TokenKind::OpenPhp) {
            self.take();
            return self.stmt();
        }
        if matches!(self.peek(), TokenKind::ClosePhp) {
            self.take();
            return Ok(Stmt::Noop);
        }
        let start = self.tokens[self.pos].span.start;
        let statement = self.stmt_inner()?;
        let end = self.tokens[self.pos.saturating_sub(1)].span.end;
        Ok(Stmt::Located(Span { start, end }, Box::new(statement)))
    }

    fn stmt_inner(&mut self) -> Result<Stmt, String> {
        match self.take() {
            TokenKind::Html(s) => Ok(Stmt::Html(s)),
            TokenKind::OpenPhp => self.stmt_inner(),
            TokenKind::ClosePhp => Ok(Stmt::Noop),
            TokenKind::Ident(name) if name == "list" => {
                if !matches!(self.take(), TokenKind::LParen) {
                    return Err("expected ( after list".into());
                }
                self.destructure_assignment(TokenKind::RParen)
            }
            TokenKind::LBracket => self.destructure_assignment(TokenKind::RBracket),
            TokenKind::Ident(n) if n == "function" => {
                let raw_name = match self.take() {
                    TokenKind::Ident(name) => name,
                    _ => return Err("expected function name".into()),
                };
                let name = if self.in_class {
                    raw_name
                } else {
                    self.resolve_name(raw_name)
                };
                if !matches!(self.take(), TokenKind::LParen) {
                    return Err("expected ( after function name".into());
                }
                let mut params = Vec::new();
                let mut defaults = Vec::new();
                let mut variadic = false;
                let mut optional_seen = false;
                if !matches!(self.peek(), TokenKind::RParen) {
                    loop {
                        if matches!(self.peek(), TokenKind::Ellipsis) {
                            self.take();
                            variadic = true;
                        }
                        match self.take() {
                            TokenKind::Variable(param) => params.push(param),
                            _ => return Err("expected parameter variable".into()),
                        }
                        if matches!(self.peek(), TokenKind::Equal) {
                            if variadic {
                                return Err("variadic parameter cannot have a default".into());
                            }
                            self.take();
                            let value = self.expr(0)?;
                            if !is_constant_default(&value) {
                                return Err(
                                    "default parameter value must be a constant expression".into(),
                                );
                            }
                            defaults.push(Some(value));
                            optional_seen = true;
                        } else {
                            if optional_seen && !variadic {
                                return Err(
                                    "required parameter cannot follow an optional parameter".into(),
                                );
                            }
                            defaults.push(None);
                        }
                        if !matches!(self.peek(), TokenKind::Comma) {
                            break;
                        }
                        self.take();
                        if matches!(self.peek(), TokenKind::RParen) {
                            break;
                        }
                        if variadic {
                            return Err("variadic parameter must be last".into());
                        }
                    }
                }
                if !matches!(self.take(), TokenKind::RParen) {
                    return Err("expected ) after function parameters".into());
                }
                let body = self.block_or_stmt()?;
                Ok(Stmt::Function(name, params, defaults, variadic, body))
            }
            TokenKind::Ident(n) if n == "namespace" => {
                let name = if matches!(self.peek(), TokenKind::LBrace) {
                    String::new()
                } else {
                    match self.take() {
                        TokenKind::Ident(name) => name.trim_start_matches('\\').to_string(),
                        token => return Err(format!("expected namespace name, got {token:?}")),
                    }
                };
                if matches!(self.peek(), TokenKind::Semicolon) {
                    self.take();
                    self.namespace = name.clone();
                    self.imports.clear();
                    return Ok(Stmt::NamespaceStart(name));
                }
                if !matches!(self.take(), TokenKind::LBrace) {
                    return Err("expected ; or { after namespace name".into());
                }
                let previous = std::mem::replace(&mut self.namespace, name.clone());
                let previous_imports = std::mem::take(&mut self.imports);
                let mut body = Vec::new();
                while !matches!(self.peek(), TokenKind::RBrace | TokenKind::Eof) {
                    body.push(self.stmt()?);
                }
                if !matches!(self.take(), TokenKind::RBrace) {
                    return Err("expected } after namespace body".into());
                }
                self.namespace = previous;
                self.imports = previous_imports;
                Ok(Stmt::Namespace(name, body))
            }
            TokenKind::Ident(n) if n == "use" => {
                let name = match self.take() {
                    TokenKind::Ident(name) => name.trim_start_matches('\\').to_string(),
                    token => return Err(format!("expected imported name, got {token:?}")),
                };
                let alias = if matches!(self.peek(), TokenKind::Ident(word) if word == "as") {
                    self.take();
                    match self.take() {
                        TokenKind::Ident(alias) => Some(alias),
                        token => return Err(format!("expected import alias, got {token:?}")),
                    }
                } else {
                    None
                };
                let import_alias = alias
                    .clone()
                    .unwrap_or_else(|| name.rsplit('\\').next().unwrap_or(&name).to_string());
                self.imports
                    .insert(import_alias.to_ascii_lowercase(), name.clone());
                self.eat_semi();
                Ok(Stmt::Use(name, alias))
            }
            TokenKind::Ident(n) if n == "class" => {
                let raw_name = match self.take() {
                    TokenKind::Ident(name) => name,
                    token => return Err(format!("expected class name, got {token:?}")),
                };
                let name = self.resolve_name(raw_name);
                let extends = if matches!(self.peek(), TokenKind::Ident(word) if word == "extends")
                {
                    self.take();
                    match self.take() {
                        TokenKind::Ident(name) => Some(self.resolve_name(name)),
                        token => return Err(format!("expected base class name, got {token:?}")),
                    }
                } else {
                    None
                };
                let mut implements = Vec::new();
                if matches!(self.peek(), TokenKind::Ident(word) if word == "implements") {
                    self.take();
                    loop {
                        match self.take() {
                            TokenKind::Ident(interface) => {
                                implements.push(self.resolve_name(interface))
                            }
                            token => return Err(format!("expected interface name, got {token:?}")),
                        }
                        if !matches!(self.peek(), TokenKind::Comma) {
                            break;
                        }
                        self.take();
                    }
                }
                if !matches!(self.take(), TokenKind::LBrace) {
                    return Err("expected { after class declaration".into());
                }
                let previous = std::mem::replace(&mut self.in_class, true);
                let mut properties = Vec::new();
                let mut methods = Vec::new();
                while !matches!(self.peek(), TokenKind::RBrace | TokenKind::Eof) {
                    let mut visibility = "public".to_string();
                    while let TokenKind::Ident(modifier) = self.peek().clone() {
                        if !matches!(
                            modifier.as_str(),
                            "public"
                                | "protected"
                                | "private"
                                | "static"
                                | "final"
                                | "abstract"
                                | "readonly"
                        ) {
                            break;
                        }
                        if matches!(modifier.as_str(), "public" | "protected" | "private") {
                            visibility = modifier;
                        }
                        self.take();
                    }
                    if matches!(self.peek(), TokenKind::Ident(word) if word == "function") {
                        let method = self.stmt()?;
                        match method {
                            Stmt::Located(_, inner) => methods.push(*inner),
                            method => methods.push(method),
                        }
                    } else if let TokenKind::Variable(property) = self.peek().clone() {
                        self.take();
                        let default = if matches!(self.peek(), TokenKind::Equal) {
                            self.take();
                            Some(self.expr(0)?)
                        } else {
                            None
                        };
                        if !matches!(self.take(), TokenKind::Semicolon) {
                            return Err("expected ; after class property".into());
                        }
                        properties.push(ClassProperty {
                            visibility: visibility.clone(),
                            name: property,
                            default,
                        });
                    } else {
                        return Err(format!("unsupported class member {:?}", self.peek()));
                    }
                }
                self.in_class = previous;
                if !matches!(self.take(), TokenKind::RBrace) {
                    return Err("expected } after class body".into());
                }
                Ok(Stmt::Class(ClassDecl {
                    name,
                    extends,
                    implements,
                    properties,
                    methods,
                }))
            }
            TokenKind::Ident(n) if n == "return" => {
                let value = if matches!(
                    self.peek(),
                    TokenKind::Semicolon | TokenKind::RBrace | TokenKind::ClosePhp
                ) {
                    None
                } else {
                    Some(self.expr(0)?)
                };
                self.eat_semi();
                Ok(Stmt::Return(value))
            }
            TokenKind::Ident(n) if n == "throw" => {
                let value = self.expr(0)?;
                self.eat_semi();
                Ok(Stmt::Throw(value))
            }
            TokenKind::Ident(n) if n == "include" || n == "require" => {
                let required = n == "require";
                let path = self.expr(0)?;
                self.eat_semi();
                Ok(Stmt::Include(path, required))
            }
            TokenKind::Ident(n) if n == "unset" => {
                if !matches!(self.take(), TokenKind::LParen) {
                    return Err("expected ( after unset".into());
                }
                let mut targets = Vec::new();
                loop {
                    let target = self.expr(0)?;
                    if !is_unset_target(&target) {
                        return Err("unset expects variables or array elements".into());
                    }
                    targets.push(target);
                    if !matches!(self.peek(), TokenKind::Comma) {
                        break;
                    }
                    self.take();
                }
                if !matches!(self.take(), TokenKind::RParen) {
                    return Err("expected ) after unset arguments".into());
                }
                self.eat_semi();
                Ok(Stmt::Unset(targets))
            }
            TokenKind::Ident(n) if n == "try" => {
                let body = self.block_or_stmt()?;
                let catch = if matches!(self.peek(), TokenKind::Ident(word) if word == "catch") {
                    self.take();
                    if !matches!(self.take(), TokenKind::LParen) {
                        return Err("expected ( after catch".into());
                    }
                    let mut exception_type = None;
                    if let TokenKind::Ident(class) = self.peek().clone() {
                        self.take();
                        exception_type = Some(class);
                    }
                    let variable;
                    if let TokenKind::Variable(name) = self.peek().clone() {
                        self.take();
                        variable = name;
                    } else {
                        return Err("catch clause requires a variable".into());
                    }
                    if !matches!(self.take(), TokenKind::RParen) {
                        return Err("expected ) after catch clause".into());
                    }
                    Some((exception_type, variable, self.block_or_stmt()?))
                } else {
                    None
                };
                let has_finally =
                    matches!(self.peek(), TokenKind::Ident(word) if word == "finally");
                let mut finally = if has_finally {
                    self.take();
                    self.block_or_stmt()?
                } else {
                    Vec::new()
                };
                if catch.is_none() && !has_finally {
                    return Err("try requires catch or finally".into());
                }
                if has_finally && finally.is_empty() {
                    finally.push(Stmt::Noop);
                }
                Ok(Stmt::Try(body, catch, finally))
            }
            TokenKind::Echo => {
                let e = self.expr(0)?;
                self.eat_semi();
                Ok(Stmt::Echo(e))
            }
            TokenKind::Print => {
                let e = self.expr(0)?;
                self.eat_semi();
                Ok(Stmt::Print(e))
            }
            TokenKind::Ident(n) if n == "if" => {
                let _ = n;
                let cond = self.expr(0)?;
                let then = self.block_or_stmt()?;
                let otherwise = if matches!(self.peek(), TokenKind::Ident(n) if n == "else") {
                    self.take();
                    self.block_or_stmt()?
                } else {
                    Vec::new()
                };
                Ok(Stmt::If(cond, then, otherwise))
            }
            TokenKind::Ident(n) if n == "while" => {
                let cond = self.expr(0)?;
                let body = self.block_or_stmt()?;
                Ok(Stmt::While(cond, body))
            }
            TokenKind::Ident(n) if n == "switch" => {
                if !matches!(self.take(), TokenKind::LParen) {
                    return Err("expected ( after switch".into());
                }
                let subject = self.expr(0)?;
                if !matches!(self.take(), TokenKind::RParen) {
                    return Err("expected ) after switch expression".into());
                }
                if !matches!(self.take(), TokenKind::LBrace) {
                    return Err("expected { after switch".into());
                }
                let mut arms = Vec::new();
                while !matches!(self.peek(), TokenKind::RBrace | TokenKind::Eof) {
                    let value = match self.take() {
                        TokenKind::Ident(word) if word == "case" => Some(self.expr(0)?),
                        TokenKind::Ident(word) if word == "default" => None,
                        token => return Err(format!("expected case/default, got {token:?}")),
                    };
                    if let Some(expression) = &value
                        && !matches!(
                            expression,
                            Expr::Int(_)
                                | Expr::Float(_)
                                | Expr::Str(_)
                                | Expr::Bool(_)
                                | Expr::Null
                        )
                    {
                        return Err("switch case labels must be literal values".into());
                    }
                    if !matches!(self.take(), TokenKind::Colon) {
                        return Err("expected : after switch label".into());
                    }
                    let mut body = Vec::new();
                    while !matches!(self.peek(), TokenKind::RBrace | TokenKind::Eof)
                        && !matches!(self.peek(), TokenKind::Ident(word) if word == "case" || word == "default")
                    {
                        body.push(self.stmt()?);
                    }
                    arms.push((value, body));
                }
                if !matches!(self.take(), TokenKind::RBrace) {
                    return Err("expected } after switch".into());
                }
                Ok(Stmt::Switch(subject, arms))
            }
            TokenKind::Ident(n) if n == "break" => {
                self.eat_semi();
                Ok(Stmt::Break)
            }
            TokenKind::Ident(n) if n == "continue" => {
                self.eat_semi();
                Ok(Stmt::Continue)
            }
            TokenKind::Ident(n) if n == "for" => {
                if !matches!(self.take(), TokenKind::LParen) {
                    return Err("expected (".into());
                }
                let init = self.stmt()?;
                let cond = self.expr(0)?;
                if !matches!(self.take(), TokenKind::Semicolon) {
                    return Err("expected ;".into());
                }
                let step = self.stmt()?;
                if !matches!(self.take(), TokenKind::RParen) {
                    return Err("expected )".into());
                }
                let body = self.block_or_stmt()?;
                Ok(Stmt::For(Box::new(init), cond, Box::new(step), body))
            }
            TokenKind::Ident(n) if n == "foreach" => {
                if !matches!(self.take(), TokenKind::LParen) {
                    return Err("expected ( after foreach".into());
                }
                let iterable = self.expr(0)?;
                if !matches!(self.take(), TokenKind::Ident(word) if word == "as") {
                    return Err("expected as in foreach".into());
                }
                let first_is_reference = if matches!(self.peek(), TokenKind::Ampersand) {
                    self.take();
                    true
                } else {
                    false
                };
                let first = match self.take() {
                    TokenKind::Variable(name) => name,
                    token => return Err(format!("expected foreach variable, got {token:?}")),
                };
                let (key, value, by_reference) = if matches!(self.peek(), TokenKind::FatArrow) {
                    if first_is_reference {
                        return Err("foreach key cannot be a reference".into());
                    }
                    self.take();
                    let by_reference = if matches!(self.peek(), TokenKind::Ampersand) {
                        self.take();
                        true
                    } else {
                        false
                    };
                    let value = match self.take() {
                        TokenKind::Variable(name) => name,
                        token => {
                            return Err(format!("expected foreach value variable, got {token:?}"));
                        }
                    };
                    (Some(first), value, by_reference)
                } else {
                    (None, first, first_is_reference)
                };
                if by_reference && !matches!(iterable, Expr::Var(_)) {
                    return Err("foreach by reference requires an array variable".into());
                }
                if !matches!(self.take(), TokenKind::RParen) {
                    return Err("expected ) after foreach clause".into());
                }
                Ok(Stmt::Foreach(
                    iterable,
                    key,
                    value,
                    by_reference,
                    self.block_or_stmt()?,
                ))
            }
            TokenKind::Variable(n) => {
                if matches!(self.peek(), TokenKind::LBracket) {
                    self.take();
                    let index = self.expr(0);
                    if !matches!(self.take(), TokenKind::RBracket) {
                        return Err("expected ]".into());
                    }
                    if matches!(self.peek(), TokenKind::QuestionQuestionEqual) {
                        self.take();
                        let value = self.expr(0)?;
                        self.eat_semi();
                        return Ok(Stmt::CoalesceAssign(n, value, Some(index?)));
                    }
                    if !matches!(self.take(), TokenKind::Equal) {
                        return Err("expected =".into());
                    }
                    if matches!(self.peek(), TokenKind::Ampersand) {
                        self.take();
                        let source = match self.take() {
                            TokenKind::Variable(source) => source,
                            _ => return Err("expected variable after =&".into()),
                        };
                        self.eat_semi();
                        return Ok(Stmt::SetIndexReference(n, index?, source));
                    }
                    let value = self.expr(0)?;
                    self.eat_semi();
                    return Ok(Stmt::SetIndex(n, index?, value));
                }
                if matches!(self.peek(), TokenKind::Arrow) {
                    self.take();
                    let property = match self.take() {
                        TokenKind::Ident(name) => name,
                        token => return Err(format!("expected property name, got {token:?}")),
                    };
                    if !matches!(self.take(), TokenKind::Equal) {
                        return Err("expected = after property".into());
                    }
                    let value = self.expr(0)?;
                    self.eat_semi();
                    return Ok(Stmt::SetProperty(n, property, value));
                }
                if matches!(self.peek(), TokenKind::QuestionQuestionEqual) {
                    self.take();
                    let value = self.expr(0)?;
                    self.eat_semi();
                    return Ok(Stmt::CoalesceAssign(n, value, None));
                }
                if !matches!(self.peek(), TokenKind::Equal) {
                    return Err("expected =".into());
                }
                self.take();
                if matches!(self.peek(), TokenKind::Ampersand) {
                    self.take();
                    let source = match self.take() {
                        TokenKind::Variable(source) => source,
                        _ => return Err("expected variable after =&".into()),
                    };
                    self.eat_semi();
                    return Ok(Stmt::ReferenceAssign(n, source));
                }
                let e = self.expr(0)?;
                self.eat_semi();
                Ok(Stmt::Assign(n, e))
            }
            k => Err(format!("unexpected token {k:?}")),
        }
    }
    fn destructure_assignment(&mut self, close: TokenKind) -> Result<Stmt, String> {
        let targets = self.destructure_targets(close)?;
        if targets.is_empty() {
            return Err("destructuring assignment requires at least one target".into());
        }
        if !matches!(self.take(), TokenKind::Equal) {
            return Err("expected = after destructuring pattern".into());
        }
        let value = self.expr(0)?;
        if targets
            .iter()
            .filter_map(|(_, target)| target.as_ref())
            .any(destructure_has_reference)
            && !matches!(value, Expr::Var(_))
        {
            return Err("reference destructuring requires an array variable".into());
        }
        self.eat_semi();
        Ok(Stmt::Destructure(targets, value))
    }
    fn destructure_targets(&mut self, close: TokenKind) -> Result<DestructureEntries, String> {
        let mut targets = Vec::new();
        if self.peek() != &close {
            loop {
                if matches!(self.peek(), TokenKind::Comma) {
                    targets.push((None, None));
                    self.take();
                    if self.peek() == &close {
                        break;
                    }
                    continue;
                }
                let begins_pattern = matches!(self.peek(), TokenKind::LBracket)
                    || matches!(self.peek(), TokenKind::Ident(name) if name == "list");
                let (key, target) = if begins_pattern {
                    (None, Some(self.destructure_target(false)?))
                } else if matches!(self.peek(), TokenKind::Ampersand) {
                    self.take();
                    match self.take() {
                        TokenKind::Variable(name) => (
                            None,
                            Some(DestructureTarget::Variable {
                                name,
                                by_reference: true,
                            }),
                        ),
                        token => return Err(format!("expected variable after &, got {token:?}")),
                    }
                } else {
                    let expression = self.expr(0)?;
                    if matches!(self.peek(), TokenKind::FatArrow) {
                        self.take();
                        (Some(expression), Some(self.destructure_target(true)?))
                    } else if let Expr::Var(name) = expression {
                        (
                            None,
                            Some(DestructureTarget::Variable {
                                name,
                                by_reference: false,
                            }),
                        )
                    } else {
                        return Err("expected a variable or nested destructuring pattern".into());
                    }
                };
                targets.push((key, target));
                if !matches!(self.peek(), TokenKind::Comma) {
                    break;
                }
                self.take();
                if self.peek() == &close {
                    break;
                }
            }
        }
        if self.take() != close {
            return Err("unclosed destructuring pattern".into());
        }
        let keyed = targets
            .iter()
            .find_map(|(key, target)| target.as_ref().map(|_| key.is_some()))
            .unwrap_or(false);
        if targets
            .iter()
            .any(|(key, target)| target.is_some() && key.is_some() != keyed)
        {
            return Err("cannot mix keyed and unkeyed destructuring targets".into());
        }
        Ok(targets)
    }
    fn destructure_target(&mut self, allow_reference: bool) -> Result<DestructureTarget, String> {
        let close = match self.take() {
            TokenKind::LBracket => TokenKind::RBracket,
            TokenKind::Ident(name) if name == "list" => {
                if !matches!(self.take(), TokenKind::LParen) {
                    return Err("expected ( after nested list".into());
                }
                TokenKind::RParen
            }
            TokenKind::Ampersand if allow_reference => match self.take() {
                TokenKind::Variable(name) => {
                    return Ok(DestructureTarget::Variable {
                        name,
                        by_reference: true,
                    });
                }
                token => return Err(format!("expected variable after &, got {token:?}")),
            },
            TokenKind::Variable(name) => {
                return Ok(DestructureTarget::Variable {
                    name,
                    by_reference: false,
                });
            }
            token => return Err(format!("expected destructuring target, got {token:?}")),
        };
        let targets = self.destructure_targets(close)?;
        if targets.is_empty() {
            return Err("nested destructuring pattern requires at least one target".into());
        }
        Ok(DestructureTarget::Nested(targets))
    }
    fn block_or_stmt(&mut self) -> Result<Vec<Stmt>, String> {
        if matches!(self.peek(), TokenKind::LBrace) {
            self.take();
            let mut out = Vec::new();
            while !matches!(self.peek(), TokenKind::RBrace | TokenKind::Eof) {
                out.push(self.stmt()?);
            }
            if matches!(self.peek(), TokenKind::RBrace) {
                self.take();
            }
            Ok(out)
        } else {
            Ok(vec![self.stmt()?])
        }
    }
    fn eat_semi(&mut self) {
        if matches!(self.peek(), TokenKind::Semicolon) {
            self.take();
        }
    }
    fn array_items(&mut self, close: TokenKind) -> Result<Vec<(Option<Expr>, Expr)>, String> {
        let mut items = Vec::new();
        if self.peek() != &close {
            loop {
                let first = self.expr(0)?;
                if matches!(self.peek(), TokenKind::FatArrow) {
                    self.take();
                    items.push((Some(first), self.expr(0)?));
                } else {
                    items.push((None, first));
                }
                if !matches!(self.peek(), TokenKind::Comma) {
                    break;
                }
                self.take();
                if self.peek() == &close {
                    break;
                }
            }
        }
        if self.take() != close {
            return Err(if matches!(close, TokenKind::RParen) {
                "expected ) after array"
            } else {
                "expected ]"
            }
            .into());
        }
        Ok(items)
    }
    fn expr(&mut self, min: u8) -> Result<Expr, String> {
        let mut l = match self.take() {
            TokenKind::Number(n) => Expr::Int(n),
            TokenKind::Float(n) => Expr::Float(n),
            TokenKind::String(s) => Expr::Str(s),
            TokenKind::True => Expr::Bool(true),
            TokenKind::False => Expr::Bool(false),
            TokenKind::Null => Expr::Null,
            TokenKind::Variable(s) => Expr::Var(s),
            TokenKind::Minus => {
                Expr::Binary(Box::new(Expr::Int(0)), Op::Sub, Box::new(self.expr(30)?))
            }
            TokenKind::LParen => {
                let e = self.expr(0)?;
                if !matches!(self.take(), TokenKind::RParen) {
                    return Err("expected )".into());
                }
                e
            }
            TokenKind::LBracket => Expr::Array(self.array_items(TokenKind::RBracket)?),
            TokenKind::Ident(name) => {
                if name == "array" && matches!(self.peek(), TokenKind::LParen) {
                    self.take();
                    Expr::Array(self.array_items(TokenKind::RParen)?)
                } else if name == "include" || name == "require" {
                    Expr::Include(Box::new(self.expr(0)?), name == "require")
                } else if name == "match" {
                    if !matches!(self.take(), TokenKind::LParen) {
                        return Err("expected ( after match".into());
                    }
                    let subject = self.expr(0)?;
                    if !matches!(self.take(), TokenKind::RParen)
                        || !matches!(self.take(), TokenKind::LBrace)
                    {
                        return Err("expected ) { after match subject".into());
                    }
                    let mut arms = Vec::new();
                    let mut default = None;
                    while !matches!(self.peek(), TokenKind::RBrace | TokenKind::Eof) {
                        let is_default =
                            matches!(self.peek(), TokenKind::Ident(word) if word == "default");
                        let conditions = if is_default {
                            self.take();
                            if default.is_some() {
                                return Err("match expression has multiple default arms".into());
                            }
                            Vec::new()
                        } else {
                            let mut conditions = vec![self.expr(0)?];
                            while matches!(self.peek(), TokenKind::Comma) {
                                self.take();
                                if matches!(self.peek(), TokenKind::FatArrow) {
                                    break;
                                }
                                conditions.push(self.expr(0)?);
                            }
                            conditions
                        };
                        if !matches!(self.take(), TokenKind::FatArrow) {
                            return Err("expected => after match conditions".into());
                        }
                        let result = self.expr(0)?;
                        if is_default {
                            default = Some(Box::new(result));
                        } else {
                            arms.push((conditions, result));
                        }
                        if matches!(self.peek(), TokenKind::Comma) {
                            self.take();
                        } else if !matches!(self.peek(), TokenKind::RBrace) {
                            return Err("expected , between match arms".into());
                        }
                    }
                    if !matches!(self.take(), TokenKind::RBrace) {
                        return Err("expected } after match arms".into());
                    }
                    if arms.is_empty() && default.is_none() {
                        return Err("match expression requires at least one arm".into());
                    }
                    Expr::Match(Box::new(subject), arms, default)
                } else if name == "isset" {
                    if !matches!(self.take(), TokenKind::LParen) {
                        return Err("expected ( after isset".into());
                    }
                    let mut variables = Vec::new();
                    if !matches!(self.peek(), TokenKind::RParen) {
                        loop {
                            let variable = self.expr(0)?;
                            if !is_isset_target(&variable) {
                                return Err("isset expects variables or array elements".into());
                            }
                            variables.push(variable);
                            if !matches!(self.peek(), TokenKind::Comma) {
                                break;
                            }
                            self.take();
                            if matches!(self.peek(), TokenKind::RParen) {
                                break;
                            }
                        }
                    }
                    if variables.is_empty() {
                        return Err("isset expects at least one variable".into());
                    }
                    if !matches!(self.take(), TokenKind::RParen) {
                        return Err("expected ) after isset arguments".into());
                    }
                    Expr::Isset(variables)
                } else if name == "empty" {
                    if !matches!(self.take(), TokenKind::LParen) {
                        return Err("expected ( after empty".into());
                    }
                    let value = self.expr(0)?;
                    if !matches!(self.take(), TokenKind::RParen) {
                        return Err("expected ) after empty argument".into());
                    }
                    Expr::Empty(Box::new(value))
                } else if name == "new" {
                    let class = match self.take() {
                        TokenKind::Ident(class) => class,
                        token => {
                            return Err(format!(
                                "expected throwable class after new, got {token:?}"
                            ));
                        }
                    };
                    if !matches!(self.take(), TokenKind::LParen) {
                        return Err("expected ( after exception class".into());
                    }
                    let mut args = Vec::new();
                    while !matches!(self.peek(), TokenKind::RParen | TokenKind::Eof) {
                        args.push(self.expr(0)?);
                        if !matches!(self.peek(), TokenKind::Comma) {
                            break;
                        }
                        self.take();
                    }
                    if !matches!(self.take(), TokenKind::RParen) {
                        return Err("expected ) after exception message".into());
                    }
                    if class.ends_with("Exception") || class == "Error" {
                        let message = args.into_iter().next().unwrap_or(Expr::Str(String::new()));
                        Expr::NewException(class, Box::new(message))
                    } else {
                        Expr::NewObject(class, args)
                    }
                } else if matches!(self.peek(), TokenKind::LParen) {
                    self.take();
                    let mut args = Vec::new();
                    let mut named_seen = false;
                    while !matches!(self.peek(), TokenKind::RParen | TokenKind::Eof) {
                        let argument_name = match (
                            &self.tokens[self.pos].kind,
                            &self.tokens.get(self.pos + 1).map(|token| &token.kind),
                        ) {
                            (TokenKind::Ident(name), Some(TokenKind::Colon)) => {
                                let name = name.clone();
                                self.take();
                                self.take();
                                named_seen = true;
                                Some(name)
                            }
                            _ => {
                                if named_seen {
                                    return Err(
                                        "positional argument cannot follow a named argument".into(),
                                    );
                                }
                                None
                            }
                        };
                        args.push((argument_name, self.expr(0)?));
                        if !matches!(self.peek(), TokenKind::Comma) {
                            break;
                        }
                        self.take();
                        if matches!(self.peek(), TokenKind::RParen) {
                            break;
                        }
                    }
                    if !matches!(self.take(), TokenKind::RParen) {
                        return Err("expected )".into());
                    }
                    let name = self.resolve_name(name);
                    if args.iter().any(|(name, _)| name.is_some()) {
                        Expr::CallNamed(name, args)
                    } else {
                        Expr::Call(name, args.into_iter().map(|(_, value)| value).collect())
                    }
                } else {
                    return Err(format!("unknown identifier {name}"));
                }
            }
            k => return Err(format!("expected expression, got {k:?}")),
        };
        loop {
            if matches!(self.peek(), TokenKind::LBracket) {
                self.take();
                let index = self.expr(0)?;
                if !matches!(self.take(), TokenKind::RBracket) {
                    return Err("expected ]".into());
                }
                l = Expr::Index(Box::new(l), Box::new(index));
                continue;
            }
            if matches!(self.peek(), TokenKind::Arrow) {
                self.take();
                let property = match self.take() {
                    TokenKind::Ident(name) => name,
                    token => return Err(format!("expected property name, got {token:?}")),
                };
                if matches!(self.peek(), TokenKind::LParen) {
                    self.take();
                    let mut args = Vec::new();
                    while !matches!(self.peek(), TokenKind::RParen | TokenKind::Eof) {
                        args.push(self.expr(0)?);
                        if !matches!(self.peek(), TokenKind::Comma) {
                            break;
                        }
                        self.take();
                    }
                    if !matches!(self.take(), TokenKind::RParen) {
                        return Err("expected ) after method arguments".into());
                    }
                    l = Expr::MethodCall(Box::new(l), property, args);
                } else {
                    l = Expr::Property(Box::new(l), property);
                }
                continue;
            }
            if min == 0 && matches!(self.peek(), TokenKind::Question) {
                self.take();
                if matches!(self.peek(), TokenKind::Colon) {
                    self.take();
                    let no = self.expr(0)?;
                    l = Expr::Elvis(Box::new(l), Box::new(no));
                    continue;
                }
                let yes = self.expr(0)?;
                if !matches!(self.take(), TokenKind::Colon) {
                    return Err("expected : in ternary expression".into());
                }
                let no = self.expr(0)?;
                l = Expr::Ternary(Box::new(l), Box::new(yes), Box::new(no));
                continue;
            }
            let (op, prec) = match self.peek() {
                TokenKind::Plus => (Op::Add, 10),
                TokenKind::Minus => (Op::Sub, 10),
                TokenKind::Star => (Op::Mul, 20),
                TokenKind::Slash => (Op::Div, 20),
                TokenKind::Dot => (Op::Concat, 10),
                TokenKind::EqualEqual => (Op::Equal, 5),
                TokenKind::Less => (Op::Less, 5),
                TokenKind::Greater => (Op::Greater, 5),
                TokenKind::BangEqual => (Op::NotEqual, 5),
                TokenKind::AndAnd => (Op::And, 3),
                TokenKind::OrOr => (Op::Or, 2),
                TokenKind::QuestionQuestion => (Op::Coalesce, 1),
                _ => break,
            };
            if prec < min {
                break;
            }
            self.take();
            let r = self.expr(if op == Op::Coalesce { prec } else { prec + 1 })?;
            l = Expr::Binary(Box::new(l), op, Box::new(r));
        }
        Ok(l)
    }
}

fn is_isset_target(expr: &Expr) -> bool {
    match expr {
        Expr::Var(_) => true,
        Expr::Index(array, _) => is_isset_target(array),
        _ => false,
    }
}

fn is_unset_target(expr: &Expr) -> bool {
    match expr {
        Expr::Var(_) => true,
        Expr::Index(array, _) => matches!(array.as_ref(), Expr::Var(_)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_html_and_php_tokens() {
        let tokens = lex("before<?php echo 'ok'; ?>after").unwrap();
        assert!(
            tokens
                .iter()
                .any(|t| matches!(&t.kind, TokenKind::Html(s) if s == "before"))
        );
        assert!(
            tokens
                .iter()
                .any(|t| matches!(&t.kind, TokenKind::Html(s) if s == "after"))
        );
    }
    #[test]
    fn computes_line_and_column() {
        let span = Span { start: 7, end: 8 };
        assert_eq!(span.line_col("one\ntwo\nthree"), (2, 4));
    }
    #[test]
    fn renders_diagnostic() {
        let d = Diagnostic::new("unexpected token", Span { start: 4, end: 5 });
        assert_eq!(d.render("<?php\n"), "1:5: unexpected token");
    }
    #[test]
    fn parse_reports_diagnostic() {
        let err = parse_with_diagnostics("<?php @").unwrap_err();
        assert!(err.render("<?php @").contains("unexpected"));
    }

    #[test]
    fn parses_namespaces_imports_and_class_metadata() {
        let source = r#"<?php
namespace Demo\Tools {
    use Vendor\Base as ParentClass;
    class Widget extends ParentClass implements Vendor\Renderable {
        private $label = 'widget';
        public function name($suffix) { return $suffix; }
    }
    function helper($value) { return $value; }
}
"#;
        let statements = parse(&lex(source).unwrap()).unwrap();
        let namespace = match &statements[0] {
            Stmt::Located(_, inner) => inner,
            statement => statement,
        };
        let Stmt::Namespace(name, body) = namespace else {
            panic!("expected namespace block")
        };
        assert_eq!(name, "Demo\\Tools");
        let body: Vec<_> = body
            .iter()
            .map(|statement| match statement {
                Stmt::Located(_, inner) => inner.as_ref(),
                statement => statement,
            })
            .collect();
        assert!(
            matches!(body[0], Stmt::Use(path, Some(alias)) if path == "Vendor\\Base" && alias == "ParentClass")
        );
        let Stmt::Class(class) = body[1] else {
            panic!("expected class declaration")
        };
        assert_eq!(class.name, "Demo\\Tools\\Widget");
        assert_eq!(class.extends.as_deref(), Some("Vendor\\Base"));
        assert_eq!(class.implements, ["Demo\\Tools\\Vendor\\Renderable"]);
        assert_eq!(class.properties[0].visibility, "private");
        assert_eq!(class.properties[0].name, "label");
        assert_eq!(class.methods.len(), 1);
        assert!(
            matches!(body[2], Stmt::Function(name, _, _, _, _) if name == "Demo\\Tools\\helper")
        );
    }

    #[test]
    fn parses_semicolon_namespace_and_absolute_names() {
        let statements =
            parse(&lex("<?php namespace Demo; echo strlen('x'); echo \\Global\\run();").unwrap())
                .unwrap();
        assert!(
            matches!(statements[0], Stmt::Located(_, ref inner) if matches!(inner.as_ref(), Stmt::NamespaceStart(name) if name == "Demo"))
        );
        assert!(
            matches!(statements[1], Stmt::Located(_, ref inner) if matches!(inner.as_ref(), Stmt::Echo(Expr::Call(name, _)) if name == "Demo\\strlen"))
        );
        assert!(
            matches!(statements[2], Stmt::Located(_, ref inner) if matches!(inner.as_ref(), Stmt::Echo(Expr::Call(name, _)) if name == "Global\\run"))
        );
    }

    #[test]
    fn null_coalescing_is_right_associative() {
        let statements =
            parse(&lex("<?php $value = null ?? null ?? 'fallback';").unwrap()).unwrap();
        let Stmt::Located(_, inner) = &statements[0] else {
            panic!("expected located statement")
        };
        assert!(
            matches!(inner.as_ref(), Stmt::Assign(_, Expr::Binary(_, Op::Coalesce, right)) if matches!(right.as_ref(), Expr::Binary(_, Op::Coalesce, _)))
        );
    }

    #[test]
    fn parses_ternary_conditional_expression() {
        let statements = parse(&lex("<?php $value = 1 < 2 ? 'yes' : 'no';").unwrap()).unwrap();
        let Stmt::Located(_, inner) = &statements[0] else {
            panic!("expected located statement")
        };
        assert!(
            matches!(inner.as_ref(), Stmt::Assign(_, Expr::Ternary(_, yes, no)) if matches!(yes.as_ref(), Expr::Str(value) if value == "yes") && matches!(no.as_ref(), Expr::Str(value) if value == "no"))
        );
    }

    #[test]
    fn parses_shorthand_ternary_expression() {
        let statements = parse(&lex("<?php $value = $candidate ?: 'fallback';").unwrap()).unwrap();
        assert!(
            matches!(&statements[0], Stmt::Located(_, inner) if matches!(inner.as_ref(), Stmt::Assign(_, Expr::Elvis(_, _))))
        );
    }

    #[test]
    fn parses_foreach_value_and_key_value_forms() {
        let statements = parse(&lex("<?php foreach ($items as $value) { echo $value; } foreach ($items as $key => $value) { echo $key; }").unwrap()).unwrap();
        assert!(
            matches!(&statements[0], Stmt::Located(_, inner) if matches!(inner.as_ref(), Stmt::Foreach(Expr::Var(items), None, value, false, _) if items == "items" && value == "value"))
        );
        assert!(
            matches!(&statements[1], Stmt::Located(_, inner) if matches!(inner.as_ref(), Stmt::Foreach(Expr::Var(items), Some(key), value, false, _) if items == "items" && key == "key" && value == "value"))
        );
    }

    #[test]
    fn parses_foreach_by_reference_value_forms() {
        let statements = parse(
            &lex("<?php foreach ($items as &$value) {} foreach ($items as $key => &$value) {}")
                .unwrap(),
        )
        .unwrap();
        assert!(
            matches!(&statements[0], Stmt::Located(_, inner) if matches!(inner.as_ref(), Stmt::Foreach(_, None, _, true, _)))
        );
        assert!(
            matches!(&statements[1], Stmt::Located(_, inner) if matches!(inner.as_ref(), Stmt::Foreach(_, Some(_), _, true, _)))
        );
    }

    #[test]
    fn parses_isset_variable_lists_and_array_access() {
        let statements = parse(&lex("<?php $ok = isset($value, $items['key']);").unwrap()).unwrap();
        assert!(
            matches!(&statements[0], Stmt::Located(_, inner) if matches!(inner.as_ref(), Stmt::Assign(_, Expr::Isset(variables)) if variables.len() == 2))
        );
        assert!(parse(&lex("<?php $ok = isset(make_value());").unwrap()).is_err());
    }

    #[test]
    fn parses_empty_for_variable_and_array_element() {
        let statements = parse(&lex("<?php $a = empty($items['key']);").unwrap()).unwrap();
        assert!(
            matches!(&statements[0], Stmt::Located(_, inner) if matches!(inner.as_ref(), Stmt::Assign(_, Expr::Empty(value)) if matches!(value.as_ref(), Expr::Index(_, _))))
        );
        assert!(parse(&lex("<?php $a = empty(0); $b = empty(make_value());").unwrap()).is_ok());
    }

    #[test]
    fn parses_unset_variables_and_array_elements() {
        let statements = parse(&lex("<?php unset($value, $items['key']);").unwrap()).unwrap();
        assert!(
            matches!(&statements[0], Stmt::Located(_, inner) if matches!(inner.as_ref(), Stmt::Unset(targets) if targets.len() == 2))
        );
        assert!(parse(&lex("<?php unset(make_value());").unwrap()).is_err());
    }

    #[test]
    fn parses_coalesce_assignment_for_variables_and_indexes() {
        let statements = parse(&lex("<?php $value ??= 1; $items['key'] ??= 2;").unwrap()).unwrap();
        assert!(
            matches!(&statements[0], Stmt::Located(_, inner) if matches!(inner.as_ref(), Stmt::CoalesceAssign(name, _, None) if name == "value"))
        );
        assert!(
            matches!(&statements[1], Stmt::Located(_, inner) if matches!(inner.as_ref(), Stmt::CoalesceAssign(name, _, Some(_)) if name == "items"))
        );
    }

    #[test]
    fn parses_match_expression_with_multiple_conditions_and_default() {
        let statements = parse(
            &lex("<?php $value = match (2) { 1 => 'one', 2, 3 => 'many', default => 'other', };")
                .unwrap(),
        )
        .unwrap();
        assert!(
            matches!(&statements[0], Stmt::Located(_, inner) if matches!(inner.as_ref(), Stmt::Assign(_, Expr::Match(_, arms, Some(_))) if arms.len() == 2 && arms[1].0.len() == 2))
        );
    }

    #[test]
    fn parses_variadic_function_parameter_only_in_final_position() {
        let statements = parse(
            &lex("<?php function collect($first, ...$rest) {} function all(...$values) {} ")
                .unwrap(),
        )
        .unwrap();
        assert!(
            matches!(&statements[0], Stmt::Located(_, inner) if matches!(inner.as_ref(), Stmt::Function(_, params, defaults, true, _) if params == &["first", "rest"] && defaults == &[None, None]))
        );
        assert!(
            matches!(&statements[1], Stmt::Located(_, inner) if matches!(inner.as_ref(), Stmt::Function(_, params, defaults, true, _) if params == &["values"] && defaults == &[None]))
        );
        assert!(parse(&lex("<?php function invalid(...$rest, $last) {} ").unwrap()).is_err());
    }

    #[test]
    fn parses_constant_default_parameters_and_rejects_invalid_order() {
        let statements =
            parse(&lex("<?php function greet($name = 'world', $items = [1, 2]) {} ").unwrap())
                .unwrap();
        assert!(
            matches!(&statements[0], Stmt::Located(_, inner) if matches!(inner.as_ref(), Stmt::Function(_, params, defaults, false, _) if params == &["name", "items"] && defaults.len() == 2 && defaults.iter().all(Option::is_some)))
        );
        assert!(
            parse(&lex("<?php function invalid($optional = 1, $required) {} ").unwrap()).is_err()
        );
        assert!(parse(&lex("<?php function invalid($value = make_value()) {} ").unwrap()).is_err());
    }

    #[test]
    fn parses_named_and_positional_function_arguments() {
        let statements = parse(&lex("<?php $value = combine(second: 'b', first: 'a'); $other = combine('a', second: 'b');").unwrap()).unwrap();
        assert!(
            matches!(&statements[0], Stmt::Located(_, inner) if matches!(inner.as_ref(), Stmt::Assign(_, Expr::CallNamed(name, arguments)) if name == "combine" && arguments[0].0.as_deref() == Some("second")))
        );
        assert!(
            matches!(&statements[1], Stmt::Located(_, inner) if matches!(inner.as_ref(), Stmt::Assign(_, Expr::CallNamed(_, arguments)) if arguments[0].0.is_none() && arguments[1].0.as_deref() == Some("second")))
        );
        assert!(parse(&lex("<?php $x = combine(first: 'a', 'b');").unwrap()).is_err());
    }

    #[test]
    fn accepts_trailing_commas_in_parameters_calls_arrays_and_match() {
        let source = "<?php function collect($first, ...$rest,) {} $values = [1, 'key' => 2,]; $answer = collect(first: 1,); $result = match (1) { 1 => 'one', default => 'other', };";
        assert!(parse(&lex(source).unwrap()).is_ok());
        assert!(parse(&lex("<?php function bad($first, $rest, $last) {} ").unwrap()).is_ok());
    }

    #[test]
    fn parses_long_array_syntax_as_array_literals() {
        let statements = parse(&lex("<?php $empty = array(); $items = array(10, 'key' => 20,); $nested = array(array(1),); ").unwrap()).unwrap();
        assert!(
            matches!(&statements[0], Stmt::Located(_, inner) if matches!(inner.as_ref(), Stmt::Assign(_, Expr::Array(items)) if items.is_empty()))
        );
        assert!(
            matches!(&statements[1], Stmt::Located(_, inner) if matches!(inner.as_ref(), Stmt::Assign(_, Expr::Array(items)) if items.len() == 2 && items[1].0 == Some(Expr::Str("key".into()))))
        );
        assert!(
            matches!(&statements[2], Stmt::Located(_, inner) if matches!(inner.as_ref(), Stmt::Assign(_, Expr::Array(items)) if matches!(items[0].1, Expr::Array(_))))
        );
    }

    #[test]
    fn parses_list_and_short_array_destructuring_assignments() {
        let statements = parse(
            &lex(
                "<?php list('name' => $name, 'role' => $role,) = $items; [$left, $right] = pair();",
            )
            .unwrap(),
        )
        .unwrap();
        assert!(
            matches!(&statements[0], Stmt::Located(_, inner) if matches!(inner.as_ref(), Stmt::Destructure(targets, Expr::Var(value)) if targets.len() == 2 && targets[0].0 == Some(Expr::Str("name".into())) && value == "items"))
        );
        assert!(
            matches!(&statements[1], Stmt::Located(_, inner) if matches!(inner.as_ref(), Stmt::Destructure(targets, Expr::Call(name, _)) if targets.len() == 2 && targets[0].0.is_none() && name == "pair"))
        );
        assert!(parse(&lex("<?php [] = $items;").unwrap()).is_err());
        assert!(parse(&lex("<?php [$first, 'name' => $name] = $items;").unwrap()).is_err());
    }

    #[test]
    fn parses_nested_list_and_short_array_destructuring() {
        let statements = parse(&lex("<?php [$first, [$second, [$third]]] = $items; ['meta' => ['name' => $name]] = $record;").unwrap()).unwrap();
        assert!(
            matches!(&statements[0], Stmt::Located(_, inner) if matches!(inner.as_ref(), Stmt::Destructure(targets, _) if matches!(targets[1].1, Some(DestructureTarget::Nested(_)))))
        );
        assert!(
            matches!(&statements[1], Stmt::Located(_, inner) if matches!(inner.as_ref(), Stmt::Destructure(targets, _) if matches!(targets[0].1, Some(DestructureTarget::Nested(_)))))
        );
    }

    #[test]
    fn parses_skipped_and_reference_destructuring_slots() {
        let statements = parse(
            &lex("<?php [$first, , &$last] = $items; list('last' => &$value) = $items;").unwrap(),
        )
        .unwrap();
        assert!(
            matches!(&statements[0], Stmt::Located(_, inner) if matches!(inner.as_ref(), Stmt::Destructure(targets, _) if targets.len() == 3 && targets[1].1.is_none() && matches!(targets[2].1, Some(DestructureTarget::Variable { by_reference: true, .. }))))
        );
        assert!(
            matches!(&statements[1], Stmt::Located(_, inner) if matches!(inner.as_ref(), Stmt::Destructure(targets, _) if matches!(targets[0].1, Some(DestructureTarget::Variable { by_reference: true, .. }))))
        );
        assert!(parse(&lex("<?php [&$value] = [1];").unwrap()).is_err());
        assert!(parse(&lex("<?php [[&$value]] = $items;").unwrap()).is_ok());
    }

    #[test]
    fn lexes_heredoc_and_nowdoc_as_strings() {
        let tokens = lex("<?php $a = <<<TXT\nhello\nTXT\n$b = <<<'NOW'\nworld\nNOW\n").unwrap();
        assert!(
            tokens
                .iter()
                .any(|token| matches!(&token.kind, TokenKind::String(value) if value == "hello"))
        );
        assert!(
            tokens
                .iter()
                .any(|token| matches!(&token.kind, TokenKind::String(value) if value == "world"))
        );
    }
}

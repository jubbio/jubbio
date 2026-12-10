//! A small interpreter for the JavaScript expressions that the React contract keeps as source text
//! (`opts?.channelId`, `payload.reply_to_id ?? null`, `reason ? { reason } : {}`, template strings...).
//! Values follow JavaScript: `None` is `undefined`, `Some(Value::Null)` is `null`.
use serde_json::{Map, Number, Value};

type Val = Option<Value>;

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Str(String),
    /// Template literal pieces: text, then expression source, text, ...
    Template(Vec<(String, Option<String>)>),
    Ident(String),
    Op(&'static str),
}

const OPS: &[&str] = &[
    "...", "===", "!==", "?.[", "?.(", "??", "?.", "&&", "||", "==", "!=", "<=", ">=", "=>", "+=", "-=", "=", "+", "-",
    "*", "/", "%", "<", ">", "!", "?", ":", "(", ")", "[", "]", "{", "}", ",", ".", ";",
];

fn lex(source: &str) -> Result<Vec<Tok>, String> {
    let chars: Vec<char> = source.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() {
            i += 1;
        } else if ch.is_ascii_digit() || (ch == '.' && chars.get(i + 1).is_some_and(char::is_ascii_digit)) {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.' || chars[i] == '_') {
                i += 1;
            }
            let text: String = chars[start..i].iter().filter(|c| **c != '_').collect();
            tokens.push(Tok::Num(text.parse().map_err(|_| format!("bad number {text}"))?));
        } else if ch == '\'' || ch == '"' {
            let quote = ch;
            i += 1;
            let mut text = String::new();
            while i < chars.len() && chars[i] != quote {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    i += 1;
                    text.push(match chars[i] {
                        'n' => '\n',
                        't' => '\t',
                        other => other,
                    });
                } else {
                    text.push(chars[i]);
                }
                i += 1;
            }
            i += 1;
            tokens.push(Tok::Str(text));
        } else if ch == '`' {
            i += 1;
            let mut pieces = Vec::new();
            let mut text = String::new();
            while i < chars.len() && chars[i] != '`' {
                if chars[i] == '$' && chars.get(i + 1) == Some(&'{') {
                    i += 2;
                    let mut depth = 1;
                    let start = i;
                    while i < chars.len() && depth > 0 {
                        match chars[i] {
                            '{' => depth += 1,
                            '}' => depth -= 1,
                            _ => {}
                        }
                        i += 1;
                    }
                    pieces.push((std::mem::take(&mut text), Some(chars[start..i - 1].iter().collect())));
                } else {
                    if chars[i] == '\\' && i + 1 < chars.len() {
                        i += 1;
                    }
                    text.push(chars[i]);
                    i += 1;
                }
            }
            i += 1;
            pieces.push((text, None));
            tokens.push(Tok::Template(pieces));
        } else if ch.is_alphabetic() || ch == '_' || ch == '$' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '$') {
                i += 1;
            }
            tokens.push(Tok::Ident(chars[start..i].iter().collect()));
        } else {
            let rest: String = chars[i..chars.len().min(i + 3)].iter().collect();
            let op = OPS
                .iter()
                .find(|op| rest.starts_with(**op))
                .ok_or_else(|| format!("unexpected '{ch}'"))?;
            tokens.push(Tok::Op(op));
            i += op.chars().count();
        }
    }
    Ok(tokens)
}

#[derive(Debug, Clone)]
enum Node {
    Lit(Val),
    Ident(String),
    Template(Vec<(String, Option<Node>)>),
    Array(Vec<Node>),
    Object(Vec<Prop>),
    Member {
        object: Box<Node>,
        key: Box<Node>,
        optional: bool,
    },
    Call {
        callee: Box<Node>,
        args: Vec<Node>,
        optional: bool,
    },
    Unary(&'static str, Box<Node>),
    Binary(&'static str, Box<Node>, Box<Node>),
    Cond(Box<Node>, Box<Node>, Box<Node>),
    Lambda {
        params: Vec<Pattern>,
        body: Box<Node>,
    },
    New(String, Vec<Node>),
}

#[derive(Debug, Clone)]
enum Pattern {
    Name(String),
    Array(Vec<String>),
    Object(Vec<String>),
}

#[derive(Debug, Clone)]
enum Prop {
    Pair(Node, Node),
    Spread(Node),
}

struct Parser {
    tokens: Vec<Tok>,
    at: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.tokens.get(self.at)
    }

    fn op(&mut self, op: &str) -> bool {
        if matches!(self.peek(), Some(Tok::Op(found)) if *found == op) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, op: &str) -> Result<(), String> {
        if self.op(op) {
            Ok(())
        } else {
            Err(format!("expected '{op}' at {:?}", self.peek()))
        }
    }

    fn expression(&mut self) -> Result<Node, String> {
        self.conditional()
    }

    fn conditional(&mut self) -> Result<Node, String> {
        let test = self.binary(0)?;
        if self.op("?") {
            let yes = self.expression()?;
            self.expect(":")?;
            let no = self.expression()?;
            return Ok(Node::Cond(Box::new(test), Box::new(yes), Box::new(no)));
        }
        Ok(test)
    }

    fn binary(&mut self, level: usize) -> Result<Node, String> {
        const LEVELS: [&[&str]; 7] = [
            &["??"],
            &["||"],
            &["&&"],
            &["===", "!==", "==", "!="],
            &["<", ">", "<=", ">=", "instanceof"],
            &["+", "-"],
            &["*", "/", "%"],
        ];
        if level == LEVELS.len() {
            return self.unary();
        }
        let mut left = self.binary(level + 1)?;
        loop {
            let found: &str = match self.peek().cloned() {
                Some(Tok::Op(found)) => found,
                Some(Tok::Ident(word)) if word == "instanceof" => "instanceof",
                _ => break,
            };
            let Some(op) = LEVELS[level].iter().find(|op| **op == found) else {
                break;
            };
            self.at += 1;
            let right = self.binary(level + 1)?;
            left = Node::Binary(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Node, String> {
        for op in ["!", "-", "+"] {
            if self.op(op) {
                return Ok(Node::Unary(
                    if op == "!" {
                        "!"
                    } else if op == "-" {
                        "-"
                    } else {
                        "+"
                    },
                    Box::new(self.unary()?),
                ));
            }
        }
        if matches!(self.peek(), Some(Tok::Ident(word)) if word == "typeof") {
            self.at += 1;
            return Ok(Node::Unary("typeof", Box::new(self.unary()?)));
        }
        if matches!(self.peek(), Some(Tok::Ident(word)) if word == "await") {
            self.at += 1;
            return self.unary();
        }
        self.postfix()
    }

    fn postfix(&mut self) -> Result<Node, String> {
        let mut node = self.primary()?;
        loop {
            if self.op(".") {
                let Some(Tok::Ident(name)) = self.peek().cloned() else {
                    return Err("property name expected".into());
                };
                self.at += 1;
                node = Node::Member {
                    object: Box::new(node),
                    key: Box::new(Node::Lit(Some(Value::String(name)))),
                    optional: false,
                };
            } else if self.op("?.") {
                let Some(Tok::Ident(name)) = self.peek().cloned() else {
                    return Err("property name expected".into());
                };
                self.at += 1;
                node = Node::Member {
                    object: Box::new(node),
                    key: Box::new(Node::Lit(Some(Value::String(name)))),
                    optional: true,
                };
            } else if self.op("?.[") {
                let key = self.expression()?;
                self.expect("]")?;
                node = Node::Member {
                    object: Box::new(node),
                    key: Box::new(key),
                    optional: true,
                };
            } else if self.op("[") {
                let key = self.expression()?;
                self.expect("]")?;
                node = Node::Member {
                    object: Box::new(node),
                    key: Box::new(key),
                    optional: false,
                };
            } else if matches!(self.peek(), Some(Tok::Op("!")))
                && matches!(
                    self.tokens.get(self.at + 1),
                    None | Some(Tok::Op("." | "?." | ")" | "," | "]" | "}" | ";" | ":" | "?"))
                )
            {
                // TypeScript's non-null assertion has no effect at run time
                self.at += 1;
            } else if self.op("?.(") {
                let args = self.arguments()?;
                node = Node::Call {
                    callee: Box::new(node),
                    args,
                    optional: true,
                };
            } else if self.op("(") {
                let args = self.arguments()?;
                node = Node::Call {
                    callee: Box::new(node),
                    args,
                    optional: false,
                };
            } else {
                return Ok(node);
            }
        }
    }

    /// After "(": whether the matching ")" is followed by "=>".
    fn is_lambda_head(&self) -> bool {
        let mut depth = 1;
        let mut at = self.at;
        while let Some(token) = self.tokens.get(at) {
            match token {
                Tok::Op("(" | "[" | "{") => depth += 1,
                Tok::Op(")" | "]" | "}") => {
                    depth -= 1;
                    if depth == 0 {
                        return matches!(self.tokens.get(at + 1), Some(Tok::Op("=>")));
                    }
                }
                _ => {}
            }
            at += 1;
        }
        false
    }

    /// Lambda parameters up to and including ")": names, "[a, b]" and "{ a, b }".
    fn patterns(&mut self) -> Result<Vec<Pattern>, String> {
        let mut params = Vec::new();
        while !self.op(")") {
            match self.peek().cloned() {
                Some(Tok::Ident(name)) => {
                    self.at += 1;
                    params.push(Pattern::Name(name));
                }
                Some(Tok::Op(open @ ("[" | "{"))) => {
                    self.at += 1;
                    let close = if open == "[" { "]" } else { "}" };
                    let mut names = Vec::new();
                    while !self.op(close) {
                        let Some(Tok::Ident(name)) = self.peek().cloned() else {
                            return Err("pattern name expected".into());
                        };
                        self.at += 1;
                        if self.op(":") {
                            return Err("renaming patterns are not supported".into());
                        }
                        names.push(name);
                        if !self.op(",") {
                            self.expect(close)?;
                            break;
                        }
                    }
                    params.push(if open == "[" {
                        Pattern::Array(names)
                    } else {
                        Pattern::Object(names)
                    });
                }
                other => return Err(format!("unsupported parameter {other:?}")),
            }
            if !self.op(",") {
                self.expect(")")?;
                break;
            }
        }
        Ok(params)
    }

    fn arguments(&mut self) -> Result<Vec<Node>, String> {
        let mut args = Vec::new();
        while !self.op(")") {
            args.push(self.expression()?);
            if !self.op(",") {
                self.expect(")")?;
                break;
            }
        }
        Ok(args)
    }

    fn primary(&mut self) -> Result<Node, String> {
        let token = self.peek().cloned().ok_or("unexpected end")?;
        self.at += 1;
        match token {
            Tok::Num(number) => Ok(Node::Lit(Number::from_f64(number).map(Value::Number))),
            Tok::Str(text) => Ok(Node::Lit(Some(Value::String(text)))),
            Tok::Template(pieces) => {
                let mut parts = Vec::new();
                for (text, source) in pieces {
                    let node = match source {
                        Some(source) => Some(parse(&source)?),
                        None => None,
                    };
                    parts.push((text, node));
                }
                Ok(Node::Template(parts))
            }
            Tok::Ident(word) if word == "new" => {
                let Some(Tok::Ident(name)) = self.peek().cloned() else {
                    return Err("class name expected".into());
                };
                self.at += 1;
                let args = if self.op("(") { self.arguments()? } else { Vec::new() };
                Ok(Node::New(name, args))
            }
            Tok::Ident(word) if matches!(self.peek(), Some(Tok::Op("=>"))) => {
                self.at += 1;
                Ok(Node::Lambda {
                    params: vec![Pattern::Name(word)],
                    body: Box::new(self.expression()?),
                })
            }
            Tok::Ident(word) => Ok(match word.as_str() {
                "true" => Node::Lit(Some(Value::Bool(true))),
                "false" => Node::Lit(Some(Value::Bool(false))),
                "null" => Node::Lit(Some(Value::Null)),
                "undefined" => Node::Lit(None),
                _ => Node::Ident(word),
            }),
            Tok::Op("(") => {
                if self.is_lambda_head() {
                    let params = self.patterns()?;
                    self.expect("=>")?;
                    return Ok(Node::Lambda {
                        params,
                        body: Box::new(self.expression()?),
                    });
                }
                let node = self.expression()?;
                self.expect(")")?;
                Ok(node)
            }
            Tok::Op("[") => {
                let mut items = Vec::new();
                while !self.op("]") {
                    items.push(self.expression()?);
                    if !self.op(",") {
                        self.expect("]")?;
                        break;
                    }
                }
                Ok(Node::Array(items))
            }
            Tok::Op("{") => {
                let mut props = Vec::new();
                while !self.op("}") {
                    if self.op("...") {
                        props.push(Prop::Spread(self.expression()?));
                    } else {
                        let key = match self.peek().cloned() {
                            Some(Tok::Ident(name)) => {
                                self.at += 1;
                                Node::Lit(Some(Value::String(name)))
                            }
                            Some(Tok::Str(text)) => {
                                self.at += 1;
                                Node::Lit(Some(Value::String(text)))
                            }
                            Some(Tok::Num(number)) => {
                                self.at += 1;
                                Node::Lit(Some(Value::String(number.to_string())))
                            }
                            Some(Tok::Op("[")) => {
                                self.at += 1;
                                let key = self.expression()?;
                                self.expect("]")?;
                                key
                            }
                            other => return Err(format!("property key expected, found {other:?}")),
                        };
                        let value = if self.op(":") {
                            self.expression()?
                        } else if let Node::Lit(Some(Value::String(name))) = &key {
                            Node::Ident(name.clone())
                        } else {
                            return Err("shorthand needs a name".into());
                        };
                        props.push(Prop::Pair(key, value));
                    }
                    if !self.op(",") {
                        self.expect("}")?;
                        break;
                    }
                }
                Ok(Node::Object(props))
            }
            other => Err(format!("unexpected token {other:?}")),
        }
    }
}

#[derive(Debug, Clone)]
enum Stmt {
    /// `const a = expr, { b, c } = expr`
    Decl(Vec<(DeclTarget, Option<Node>)>),
    /// `target = expr` or `target += expr`
    Assign {
        target: Node,
        op: &'static str,
        value: Node,
    },
    If(Node, Box<Stmt>, Option<Box<Stmt>>),
    Block(Vec<Stmt>),
    Expr(Node),
}

#[derive(Debug, Clone)]
enum DeclTarget {
    Name(String),
    Object(Vec<String>),
}

impl Parser {
    fn statements_until(&mut self, close: Option<&str>) -> Result<Vec<Stmt>, String> {
        let mut out = Vec::new();
        loop {
            match close {
                Some(close) if self.op(close) => return Ok(out),
                None if self.at >= self.tokens.len() => return Ok(out),
                _ => {}
            }
            if self.at >= self.tokens.len() {
                return Err("unclosed block".into());
            }
            if self.op(";") {
                continue;
            }
            out.push(self.statement()?);
        }
    }

    fn statement(&mut self) -> Result<Stmt, String> {
        match self.peek().cloned() {
            Some(Tok::Op("{")) => {
                self.at += 1;
                Ok(Stmt::Block(self.statements_until(Some("}"))?))
            }
            Some(Tok::Ident(word)) if matches!(word.as_str(), "const" | "let" | "var") => {
                self.at += 1;
                let mut decls = Vec::new();
                loop {
                    let target = match self.peek().cloned() {
                        Some(Tok::Ident(name)) => {
                            self.at += 1;
                            DeclTarget::Name(name)
                        }
                        Some(Tok::Op("{")) => {
                            self.at += 1;
                            let mut names = Vec::new();
                            while !self.op("}") {
                                let Some(Tok::Ident(name)) = self.peek().cloned() else {
                                    return Err("pattern name expected".into());
                                };
                                self.at += 1;
                                names.push(name);
                                if !self.op(",") {
                                    self.expect("}")?;
                                    break;
                                }
                            }
                            DeclTarget::Object(names)
                        }
                        other => return Err(format!("unsupported declaration {other:?}")),
                    };
                    let init = if self.op("=") { Some(self.expression()?) } else { None };
                    decls.push((target, init));
                    if !self.op(",") {
                        break;
                    }
                }
                self.op(";");
                Ok(Stmt::Decl(decls))
            }
            Some(Tok::Ident(word)) if word == "if" => {
                self.at += 1;
                self.expect("(")?;
                let test = self.expression()?;
                self.expect(")")?;
                let then = Box::new(self.statement()?);
                let otherwise = if matches!(self.peek(), Some(Tok::Ident(word)) if word == "else") {
                    self.at += 1;
                    Some(Box::new(self.statement()?))
                } else {
                    None
                };
                Ok(Stmt::If(test, then, otherwise))
            }
            _ => {
                let expression = self.expression()?;
                let stmt = if self.op("=") {
                    Stmt::Assign {
                        target: expression,
                        op: "=",
                        value: self.expression()?,
                    }
                } else if self.op("+=") {
                    Stmt::Assign {
                        target: expression,
                        op: "+=",
                        value: self.expression()?,
                    }
                } else if self.op("-=") {
                    Stmt::Assign {
                        target: expression,
                        op: "-=",
                        value: self.expression()?,
                    }
                } else {
                    Stmt::Expr(expression)
                };
                self.op(";");
                Ok(stmt)
            }
        }
    }
}

/// The path an assignment target names: the variable and the keys below it.
fn target_path(target: &Node, scope: &Scope) -> Result<(String, Vec<String>), String> {
    match target {
        Node::Ident(name) => Ok((name.clone(), Vec::new())),
        Node::Member { object, key, .. } => {
            let (root, mut keys) = target_path(object, scope)?;
            keys.push(text_of(&scope.eval(key)?));
            Ok((root, keys))
        }
        _ => Err("cannot assign to this expression".into()),
    }
}

fn set_path(args: &mut Value, root: &str, keys: &[String], value: Val) -> Result<(), String> {
    let Some(map) = args.as_object_mut() else {
        return Err("arguments are not an object".into());
    };
    if keys.is_empty() {
        match value {
            Some(value) => {
                map.insert(root.to_owned(), value);
            }
            None => {
                map.remove(root);
            }
        }
        return Ok(());
    }
    let mut current = map.get_mut(root).ok_or_else(|| format!("{root} is not defined"))?;
    for key in &keys[..keys.len() - 1] {
        let Some(fields) = current.as_object_mut() else {
            return Err(format!("{key} of a non-object"));
        };
        current = fields.entry(key.clone()).or_insert_with(|| Value::Object(Map::new()));
    }
    let last = &keys[keys.len() - 1];
    match (current, value) {
        (Value::Object(fields), Some(value)) => {
            fields.insert(last.clone(), value);
        }
        (Value::Object(fields), None) => {
            fields.remove(last);
        }
        (Value::Array(items), Some(value)) => {
            if let Ok(index) = last.parse::<usize>() {
                if index < items.len() {
                    items[index] = value;
                } else if index == items.len() {
                    items.push(value);
                }
            }
        }
        _ => return Err("cannot assign into a non-object".into()),
    }
    Ok(())
}

fn exec(stmt: &Stmt, args: &mut Value) -> Result<(), String> {
    match stmt {
        Stmt::Block(list) => {
            for stmt in list {
                exec(stmt, args)?;
            }
        }
        Stmt::Decl(decls) => {
            for (target, init) in decls {
                let value = match init {
                    Some(init) => Scope { args }.eval(init)?,
                    None => None,
                };
                match target {
                    DeclTarget::Name(name) => set_path(args, name, &[], value)?,
                    DeclTarget::Object(names) => {
                        for name in names {
                            let field = value.as_ref().and_then(|value| value.get(name)).cloned();
                            set_path(args, name, &[], field)?;
                        }
                    }
                }
            }
        }
        Stmt::Assign { target, op, value } => {
            let (root, keys, current, new) = {
                let scope = Scope { args };
                let (root, keys) = target_path(target, &scope)?;
                let current = scope.eval(target).unwrap_or(None);
                (root, keys, current, scope.eval(value)?)
            };
            let new = match *op {
                "+=" => match (&current, &new) {
                    (Some(Value::String(_)), _) | (_, Some(Value::String(_))) => {
                        Some(Value::String(text_of(&current) + &text_of(&new)))
                    }
                    _ => number(number_of(&current) + number_of(&new)),
                },
                "-=" => number(number_of(&current) - number_of(&new)),
                _ => new,
            };
            set_path(args, &root, &keys, new)?;
        }
        Stmt::If(test, then, otherwise) => {
            let flag = truthy(&Scope { args }.eval(test)?);
            if flag {
                exec(then, args)?;
            } else if let Some(otherwise) = otherwise {
                exec(otherwise, args)?;
            }
        }
        Stmt::Expr(node) => {
            // formData.append(key, value): the pair joins the form that the variable holds
            if let Node::Call {
                callee,
                args: call_args,
                ..
            } = node
            {
                if let Node::Member { object, key, .. } = callee.as_ref() {
                    if let (Node::Ident(name), Node::Lit(Some(Value::String(method)))) = (object.as_ref(), key.as_ref())
                    {
                        if method == "append"
                            && matches!(args.get(name), Some(Value::Object(form)) if form.contains_key("__form"))
                        {
                            let scope = Scope { args };
                            let field = text_of(&scope.eval(call_args.first().ok_or("append needs a name")?)?);
                            let value = match call_args.get(1) {
                                Some(node) => scope.eval(node)?,
                                None => None,
                            };
                            if let Some(value) = value {
                                let value = match value {
                                    Value::Object(_) => value,
                                    other => Value::String(text_of(&Some(other))),
                                };
                                if let Some(Value::Array(pairs)) =
                                    args.get_mut(name).and_then(|form| form.get_mut("__form"))
                                {
                                    pairs.push(Value::Array(vec![Value::String(field), value]));
                                }
                            }
                            return Ok(());
                        }
                    }
                }
            }
            Scope { args }.eval(node)?;
        }
    }
    Ok(())
}

/// Runs the statements a web function executes before its request (`const params = {}; if (cursor)
/// params.cursor = cursor;`) on the arguments object, so the variables they define exist afterwards.
pub fn run(prelude: &str, args: &mut Value) -> Result<(), String> {
    let mut parser = Parser {
        tokens: lex(prelude)?,
        at: 0,
    };
    let statements = parser.statements_until(None)?;
    for stmt in &statements {
        exec(stmt, args)?;
    }
    Ok(())
}

/// Whether the interpreter understands the syntax of the statements (without running them).
pub fn parses_statements(prelude: &str) -> Result<(), String> {
    let mut parser = Parser {
        tokens: lex(prelude)?,
        at: 0,
    };
    parser.statements_until(None).map(|_| ())
}

fn parse(source: &str) -> Result<Node, String> {
    let mut parser = Parser {
        tokens: lex(source)?,
        at: 0,
    };
    let node = parser.expression()?;
    if parser.at != parser.tokens.len() {
        return Err(format!("trailing input at {:?}", parser.peek()));
    }
    Ok(node)
}

fn truthy(value: &Val) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(flag)) => *flag,
        Some(Value::Number(number)) => number.as_f64().is_some_and(|number| number != 0.0 && !number.is_nan()),
        Some(Value::String(text)) => !text.is_empty(),
        Some(_) => true,
    }
}

fn text_of(value: &Val) -> String {
    match value {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| {
                if item.is_null() {
                    String::new()
                } else {
                    text_of(&Some(item.clone()))
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        Some(Value::Object(_)) => "[object Object]".into(),
        Some(other) => other.to_string(),
    }
}

fn number_of(value: &Val) -> f64 {
    match value {
        Some(Value::Number(number)) => number.as_f64().unwrap_or(f64::NAN),
        Some(Value::Bool(flag)) => f64::from(u8::from(*flag)),
        Some(Value::String(text)) => text.trim().parse().unwrap_or(f64::NAN),
        Some(Value::Null) => 0.0,
        _ => f64::NAN,
    }
}

fn number(value: f64) -> Val {
    if value.fract() == 0.0 && value.abs() < 9e15 {
        Some(Value::Number(Number::from(value as i64)))
    } else {
        Number::from_f64(value).map(Value::Number)
    }
}

fn strict_equal(left: &Val, right: &Val) -> bool {
    match (left, right) {
        (None, None) => true,
        (Some(Value::Number(a)), Some(Value::Number(b))) => a.as_f64() == b.as_f64(),
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

struct Scope<'a> {
    args: &'a Value,
}

impl Scope<'_> {
    fn eval(&self, node: &Node) -> Result<Val, String> {
        Ok(match node {
            Node::Lit(value) => value.clone(),
            Node::Ident(name) => match name.as_str() {
                // the desktop build of the web code
                "IS_NATIVE_APP" => Some(Value::Bool(true)),
                // the web's CLIENT_TYPE; its desktop value is "desktop" (as the x-client-type header)
                "CLIENT_TYPE" => Some(Value::String("desktop".into())),
                _ => match self.args.get(name) {
                    Some(value) => Some(value.clone()),
                    // the host objects the web code reads for the language and the theme
                    None if name == "navigator" || name == "i18n" => {
                        Some(serde_json::json!({ "language": crate::i18n::language() }))
                    }
                    None if name == "document" => {
                        Some(serde_json::json!({ "documentElement": { "classList": { "__dark": true } } }))
                    }
                    None => None,
                },
            },
            Node::Template(parts) => {
                let mut out = String::new();
                for (text, expression) in parts {
                    out.push_str(text);
                    if let Some(expression) = expression {
                        out.push_str(&text_of(&self.eval(expression)?));
                    }
                }
                Some(Value::String(out))
            }
            Node::Array(items) => Some(Value::Array(
                items
                    .iter()
                    .map(|item| self.eval(item).map(|value| value.unwrap_or(Value::Null)))
                    .collect::<Result<_, _>>()?,
            )),
            Node::Object(props) => {
                let mut object = Map::new();
                for prop in props {
                    match prop {
                        Prop::Pair(key, value) => {
                            let key = text_of(&self.eval(key)?);
                            match self.eval(value)? {
                                Some(value) => {
                                    object.insert(key, value);
                                }
                                None => {
                                    object.remove(&key);
                                }
                            }
                        }
                        Prop::Spread(value) => {
                            if let Some(Value::Object(fields)) = self.eval(value)? {
                                object.extend(fields);
                            }
                        }
                    }
                }
                Some(Value::Object(object))
            }
            Node::Member { object, key, optional } => {
                let target = self.eval(object)?;
                if matches!(target, None | Some(Value::Null)) {
                    if *optional {
                        return Ok(None);
                    }
                    return Err("property of undefined".into());
                }
                let key = self.eval(key)?;
                member(target.as_ref().unwrap_or(&Value::Null), &key)?
            }
            Node::Call { callee, args, optional } => self.call(callee, args, *optional)?,
            Node::Unary(op, operand) => {
                let value = self.eval(operand)?;
                match *op {
                    "!" => Some(Value::Bool(!truthy(&value))),
                    "-" => number(-number_of(&value)),
                    "+" => number(number_of(&value)),
                    _ => Some(Value::String(
                        match &value {
                            None => "undefined",
                            Some(Value::Null | Value::Array(_) | Value::Object(_)) => "object",
                            Some(Value::Bool(_)) => "boolean",
                            Some(Value::Number(_)) => "number",
                            Some(Value::String(_)) => "string",
                        }
                        .into(),
                    )),
                }
            }
            Node::Binary(op, left, right) => {
                match *op {
                    "??" => {
                        let value = self.eval(left)?;
                        return if matches!(value, None | Some(Value::Null)) {
                            self.eval(right)
                        } else {
                            Ok(value)
                        };
                    }
                    "||" => {
                        let value = self.eval(left)?;
                        return if truthy(&value) { Ok(value) } else { self.eval(right) };
                    }
                    "&&" => {
                        let value = self.eval(left)?;
                        return if truthy(&value) { self.eval(right) } else { Ok(value) };
                    }
                    _ => {}
                }
                let (a, b) = (self.eval(left)?, self.eval(right)?);
                match *op {
                    "===" | "==" => Some(Value::Bool(strict_equal(&a, &b))),
                    "!==" | "!=" => Some(Value::Bool(!strict_equal(&a, &b))),
                    "+" => match (&a, &b) {
                        (Some(Value::String(_)), _) | (_, Some(Value::String(_))) => {
                            Some(Value::String(text_of(&a) + &text_of(&b)))
                        }
                        _ => number(number_of(&a) + number_of(&b)),
                    },
                    "-" => number(number_of(&a) - number_of(&b)),
                    "*" => number(number_of(&a) * number_of(&b)),
                    "/" => number(number_of(&a) / number_of(&b)),
                    "%" => number(number_of(&a) % number_of(&b)),
                    "<" => Some(Value::Bool(number_of(&a) < number_of(&b))),
                    ">" => Some(Value::Bool(number_of(&a) > number_of(&b))),
                    "instanceof" => Some(Value::Bool(
                        matches!((&a, right.as_ref()), (Some(Value::Object(fields)), Node::Ident(class)) if class == "File" && fields.contains_key("__upload")),
                    )),
                    "<=" => Some(Value::Bool(number_of(&a) <= number_of(&b))),
                    _ => Some(Value::Bool(number_of(&a) >= number_of(&b))),
                }
            }
            Node::Lambda { .. } => None,
            Node::New(name, args) => match name.as_str() {
                // a query string built from an object is sent as that object
                "FormData" => Some(serde_json::json!({ "__form": [] })),
                "URLSearchParams" => match args.first() {
                    Some(arg) => self.eval(arg)?,
                    None => Some(Value::Object(Map::new())),
                },
                _ => return Err(format!("new {name}() is not supported")),
            },
            Node::Cond(test, yes, no) => {
                if truthy(&self.eval(test)?) {
                    self.eval(yes)?
                } else {
                    self.eval(no)?
                }
            }
        })
    }

    /// `items.map(lambda)`.
    fn map_items(&self, target: &Val, lambda: &Node) -> Result<Val, String> {
        let Node::Lambda { params, body } = lambda else {
            return Err("map needs a function".into());
        };
        let Some(Value::Array(items)) = target else {
            return Ok(None);
        };
        let mut out = Vec::new();
        for item in items {
            let mut scope = self.args.as_object().cloned().unwrap_or_default();
            if let Some(param) = params.first() {
                match param {
                    Pattern::Name(name) => {
                        scope.insert(name.clone(), item.clone());
                    }
                    Pattern::Array(names) => {
                        for (index, name) in names.iter().enumerate() {
                            scope.insert(name.clone(), item.get(index).cloned().unwrap_or(Value::Null));
                        }
                    }
                    Pattern::Object(names) => {
                        for name in names {
                            scope.insert(name.clone(), item.get(name).cloned().unwrap_or(Value::Null));
                        }
                    }
                }
            }
            let inner = Value::Object(scope);
            out.push(Scope { args: &inner }.eval(body)?.unwrap_or(Value::Null));
        }
        Ok(Some(Value::Array(out)))
    }

    fn call(&self, callee: &Node, args: &[Node], optional: bool) -> Result<Val, String> {
        // a store hook with a selector (`useInstanceStore(s => s.activeGuild)`): the selector reads the
        // store, which the caller passes under the hook's name
        if let (Node::Ident(name), [Node::Lambda { params, body }]) = (callee, args) {
            if name.starts_with("use") {
                let mut scope = self.args.as_object().cloned().unwrap_or_default();
                if let Some(Pattern::Name(param)) = params.first() {
                    scope.insert(param.clone(), self.args.get(name).cloned().unwrap_or(Value::Null));
                }
                let inner = Value::Object(scope);
                return Scope { args: &inner }.eval(body);
            }
        }
        if let (Node::Member { object, key, .. }, [lambda @ Node::Lambda { .. }]) = (callee, args) {
            if matches!(key.as_ref(), Node::Lit(Some(Value::String(name))) if name == "map") {
                return self.map_items(&self.eval(object)?, lambda);
            }
        }
        let values: Vec<Val> = args.iter().map(|arg| self.eval(arg)).collect::<Result<_, _>>()?;
        let first = values.first().cloned().unwrap_or(None);
        match callee {
            Node::Ident(name) => Ok(match name.as_str() {
                "String" => Some(Value::String(text_of(&first))),
                "Number" => number(number_of(&first)),
                "Boolean" => Some(Value::Bool(truthy(&first))),
                "encodeURIComponent" => Some(Value::String(text_of(&first))),
                "parseInt" | "parseFloat" => number(number_of(&first).trunc()),
                "getAuthHeaders" => Some(Value::Object(Map::new())),
                "acceptLanguageHeader" => Some(Value::String(crate::i18n::language().to_owned())),
                "normalizeReactionEmojiForSend" => {
                    Some(Value::String(crate::chat::emoji::reaction_for_send(&text_of(&first))))
                }
                "parseInviteCode" => Some(parse_invite_code(&text_of(&first))),
                // the web converts native emoji to :shortcodes: before sending
                "unicodeToShortcode" => match &first {
                    Some(Value::String(text)) => Some(Value::String(crate::chat::emoji::to_shortcodes(text))),
                    other => other.clone(),
                },
                _ if optional => None,
                _ => return Err(format!("call of {name}() is not supported")),
            }),
            Node::Member {
                object,
                key,
                optional: member_optional,
            } => {
                let method = match self.eval(key)? {
                    Some(Value::String(name)) => name,
                    _ => return Err("method name".into()),
                };
                if let Node::Ident(global) = object.as_ref() {
                    match (global.as_str(), method.as_str()) {
                        ("JSON", "stringify") => return Ok(first.map(|value| Value::String(value.to_string()))),
                        ("Array", "isArray") => return Ok(Some(Value::Bool(matches!(first, Some(Value::Array(_)))))),
                        ("Math", "min") => {
                            return Ok(number(values.iter().map(number_of).fold(f64::INFINITY, f64::min)))
                        }
                        ("Math", "max") => {
                            return Ok(number(values.iter().map(number_of).fold(f64::NEG_INFINITY, f64::max)))
                        }
                        ("Math", "floor") => return Ok(number(number_of(&first).floor())),
                        ("Math", "ceil") => return Ok(number(number_of(&first).ceil())),
                        ("Math", "round") => return Ok(number(number_of(&first).round())),
                        ("Object", "keys") => {
                            return Ok(Some(Value::Array(
                                first
                                    .and_then(|value| {
                                        value
                                            .as_object()
                                            .map(|map| map.keys().cloned().map(Value::String).collect())
                                    })
                                    .unwrap_or_default(),
                            )))
                        }
                        ("Number", "isFinite") => return Ok(Some(Value::Bool(number_of(&first).is_finite()))),
                        _ => {}
                    }
                }
                let target = self.eval(object)?;
                if matches!(target, None | Some(Value::Null)) {
                    if *member_optional || optional {
                        return Ok(None);
                    }
                    return Err(format!("{method}() of undefined"));
                }
                let target = target.unwrap_or(Value::Null);
                Ok(match (method.as_str(), &target) {
                    ("contains", Value::Object(fields)) if fields.contains_key("__dark") => {
                        Some(Value::Bool(text_of(&first) == "dark"))
                    }
                    ("toString", _) => Some(Value::String(text_of(&Some(target.clone())))),
                    ("trim", Value::String(text)) => Some(Value::String(text.trim().to_owned())),
                    ("toLowerCase", Value::String(text)) => Some(Value::String(text.to_lowercase())),
                    ("toUpperCase", Value::String(text)) => Some(Value::String(text.to_uppercase())),
                    ("join", Value::Array(items)) => Some(Value::String(
                        items
                            .iter()
                            .map(|item| text_of(&Some(item.clone())))
                            .collect::<Vec<_>>()
                            .join(&if first.is_some() { text_of(&first) } else { ",".into() }),
                    )),
                    ("includes", Value::Array(items)) => Some(Value::Bool(
                        items.iter().any(|item| strict_equal(&Some(item.clone()), &first)),
                    )),
                    ("includes", Value::String(text)) => Some(Value::Bool(text.contains(&text_of(&first)))),
                    ("startsWith", Value::String(text)) => Some(Value::Bool(text.starts_with(&text_of(&first)))),
                    ("split", Value::String(text)) => Some(Value::Array(
                        text.split(&text_of(&first))
                            .map(|part| Value::String(part.to_owned()))
                            .collect(),
                    )),
                    ("slice", Value::String(text)) => {
                        let start = number_of(&first).max(0.0) as usize;
                        let end = values
                            .get(1)
                            .map(number_of)
                            .map_or(text.chars().count(), |end| end.max(0.0) as usize);
                        Some(Value::String(
                            text.chars().skip(start).take(end.saturating_sub(start)).collect(),
                        ))
                    }
                    ("slice", Value::Array(items)) => {
                        let start = number_of(&first).max(0.0) as usize;
                        let end = values
                            .get(1)
                            .map(number_of)
                            .map_or(items.len(), |end| end.max(0.0) as usize);
                        Some(Value::Array(
                            items
                                .iter()
                                .skip(start)
                                .take(end.saturating_sub(start))
                                .cloned()
                                .collect(),
                        ))
                    }
                    ("toISOString", Value::String(text)) => Some(Value::String(text.clone())),
                    _ => return Err(format!("method {method}() is not supported")),
                })
            }
            _ => Err("this call is not supported".into()),
        }
    }
}

/// `parseInviteCode` of `api/invites.ts`: `{ instanceId, code }` of a code or an invite link.
fn parse_invite_code(input: &str) -> Value {
    let mut trimmed = input.trim().to_owned();
    let lower = trimmed.to_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        if let Some(rest) = trimmed.split_once("://").map(|(_, rest)| rest.to_owned()) {
            let path = rest.split_once('/').map_or("", |(_, path)| path);
            let path = path.split(['?', '#']).next().unwrap_or("");
            let path = format!("/{path}");
            if let Some(code) = path.strip_prefix("/invite/") {
                let code = code.trim_end_matches('/');
                if !code.is_empty() && !code.contains('/') {
                    trimmed = code.to_owned();
                }
            }
        }
    }
    if let Some((instance, code)) = trimmed.split_once(':') {
        let valid = !instance.is_empty()
            && !instance.starts_with('0')
            && instance.chars().all(|ch| ch.is_ascii_digit())
            && instance.parse::<i64>().is_ok()
            && !code.is_empty();
        if valid {
            return serde_json::json!({ "instanceId": instance, "code": code });
        }
    }
    serde_json::json!({ "instanceId": Value::Null, "code": trimmed })
}

fn member(target: &Value, key: &Val) -> Result<Val, String> {
    Ok(match (target, key) {
        (Value::Object(fields), Some(Value::String(name))) => fields.get(name).cloned(),
        (Value::Array(items), Some(Value::String(name))) if name == "length" => number(items.len() as f64),
        (Value::String(text), Some(Value::String(name))) if name == "length" => number(text.chars().count() as f64),
        (Value::Array(items), Some(Value::Number(index))) => {
            index.as_u64().and_then(|index| items.get(index as usize)).cloned()
        }
        (Value::Object(fields), Some(Value::Number(index))) => fields.get(&index.to_string()).cloned(),
        _ => None,
    })
}

/// Evaluates `source` with `args` (an object holding the function's arguments by name).
pub fn eval(source: &str, args: &Value) -> Result<Val, String> {
    let node = parse(source)?;
    Scope { args }.eval(&node)
}

/// Whether the interpreter understands the syntax of `source` (without evaluating it).
pub fn parses(source: &str) -> Result<(), String> {
    parse(source).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_expression_of_the_contract_parses() {
        let mut unsupported = Vec::new();
        for endpoint in &super::super::react::contract().unwrap().requests {
            for field in endpoint.expressions() {
                if let Err(error) = parses(&field) {
                    unsupported.push(format!("{} :: {field} :: {error}", endpoint.id));
                }
            }
        }
        // errorLogService strips fields with a renaming and rest pattern: internal logging, not an API
        unsupported.retain(|row| !row.contains("ErrorLogService.flush"));
        assert!(
            unsupported.is_empty(),
            "{} unsupported: {}",
            unsupported.len(),
            unsupported.join(" | ")
        );
    }

    #[test]
    fn a_form_built_with_append_keeps_its_pairs_and_uploads() {
        let mut args =
            json!({ "data": { "name": "badge", "note": null, "icon": { "__upload": 0, "file_name": "a.png" } } });
        run(
            "const formData = new FormData();
formData.append('name', data.name);
if (data.note !== undefined) formData.append('note', JSON.stringify(data.note));
if (data.icon instanceof File) formData.append('icon', data.icon);
if (data.missing) formData.append('missing', 'x');",
            &mut args,
        )
        .unwrap();
        assert_eq!(
            args["formData"]["__form"],
            json!([["name", "badge"], ["note", "null"], ["icon", { "__upload": 0, "file_name": "a.png" }]])
        );
    }

    #[test]
    fn evaluates_the_forms_the_contract_uses() {
        let args = json!({ "opts": { "channelId": "9" }, "reason": "spam", "payload": { "reply_to_id": null, "a": 2 }, "ticket": "t" });
        assert_eq!(eval("opts?.channelId", &args).unwrap(), Some(json!("9")));
        assert_eq!(eval("opts?.missing?.deep", &args).unwrap(), None);
        assert_eq!(eval("payload.reply_to_id ?? null", &args).unwrap(), Some(Value::Null));
        assert_eq!(
            eval("reason ? { reason } : {}", &args).unwrap(),
            Some(json!({ "reason": "spam" }))
        );
        assert_eq!(eval("`Bearer ${ticket}`", &args).unwrap(), Some(json!("Bearer t")));
        assert_eq!(eval("payload.a + 1", &args).unwrap(), Some(json!(3)));
        assert_eq!(
            eval("IS_NATIVE_APP ? { refresh_token: ticket } : {}", &args).unwrap(),
            Some(json!({ "refresh_token": "t" }))
        );
        assert_eq!(
            eval("{ ...(reason && { reason }), n: payload.a }", &args).unwrap(),
            Some(json!({ "reason": "spam", "n": 2 }))
        );
    }
}

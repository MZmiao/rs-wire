use crate::packages::Index;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use tree_sitter::{Node, Parser};

#[derive(Default, Serialize, Deserialize)]
pub struct Package {
    pub variables: HashMap<String, ValueType>,
    pub lengths: HashMap<String, String>,
    pub funcs: HashMap<String, Signature>,
    pub sets: HashMap<String, Result<Members, String>>,
    pub injectors: Vec<Injector>,
    pub anonymous: std::collections::BTreeSet<String>,
    pub reserved: HashSet<String>,
    pub declarations: Vec<Declaration>,
    pub types: HashMap<String, TypeInfo>,
}

#[derive(Serialize, Deserialize)]
pub struct Injector {
    pub name: String,
    pub set: Members,
    pub file: String,
    pub doc: String,
}

#[derive(Serialize, Deserialize)]
pub struct Declaration {
    pub file: String,
    pub text: String,
    pub locals: Vec<(std::ops::Range<usize>, String)>,
    pub references: Vec<(std::ops::Range<usize>, String)>,
}

#[derive(Serialize, Deserialize)]
pub struct Signature {
    pub variadic: bool,
    pub args: Vec<(String, String)>,
    pub results: Vec<String>,
}

fn children(node: Node) -> Vec<Node> {
    node.named_children(&mut node.walk())
        .filter(|n| !n.is_extra())
        .collect()
}

fn params(node: Node, src: &str, scope: &Scope) -> Vec<(String, String)> {
    let mut out = vec![];
    for p in children(node) {
        let ty = p.child_by_field_name("type").unwrap();
        let mut names: Vec<_> = p
            .children_by_field_name("name", &mut p.walk())
            .map(|n| &src[n.byte_range()])
            .collect();
        if names.is_empty() {
            names.push("");
        }
        let ty = if p.kind() == "variadic_parameter_declaration" {
            format!("[]{}", scope.signature_type(ty, src))
        } else {
            scope.signature_type(ty, src)
        };
        for name in names {
            out.push((name.into(), ty.clone()));
        }
    }
    out
}

fn integer(text: &str) -> Option<String> {
    let literal = text.replace('_', "").to_ascii_lowercase();
    let (digits, radix) = match literal.get(..2) {
        Some("0x") => (&literal[2..], 16),
        Some("0o") => (&literal[2..], 8),
        Some("0b") => (&literal[2..], 2),
        _ if literal.starts_with('0') => (literal.as_str(), 8),
        _ => (literal.as_str(), 10),
    };
    usize::from_str_radix(digits, radix)
        .ok()
        .map(|v| v.to_string())
}

struct Scope<'a> {
    path: &'a str,
    imports: HashMap<&'a str, &'a str>,
}

impl Scope<'_> {
    fn qualify(&self, name: &str) -> String {
        if let Some((alias, member)) = name.split_once('.') {
            return match self.imports.get(alias) {
                Some(path) => format!("{path}.{member}"),
                None => format!("?{name}"),
            };
        }
        if self.path.is_empty() {
            name.into()
        } else {
            format!("{}.{name}", self.path)
        }
    }
    fn signature_type(&self, n: Node, src: &str) -> String {
        let child = |field| self.signature_type(n.child_by_field_name(field).unwrap(), src);
        let text = &src[n.byte_range()];
        let ty = match n.kind() {
            "parenthesized_type" => self.signature_type(children(n)[0], src),
            "pointer_type" => format!("*{}", self.signature_type(children(n)[0], src)),
            "slice_type" => format!("[]{}", child("element")),
            "map_type" => format!("map[{}]{}", child("key"), child("value")),
            "array_type" => {
                let len = n.child_by_field_name("length").unwrap();
                let raw = &src[len.byte_range()];
                let size = match len.kind() {
                    "int_literal" => integer(raw).unwrap_or_else(|| "?".into()),
                    "identifier" | "selector_expression" => format!("#{}", self.qualify(raw)),
                    _ => "?".into(),
                };
                format!("[{size}]{}", child("element"))
            }
            "struct_type" if text.split_whitespace().collect::<String>() == "struct{}" => {
                "struct{}".into()
            }
            "type_identifier" | "qualified_type" => self.ty(text),
            "function_type" if text == "func()" => text.into(),
            _ => return format!("?{text}"),
        };
        if ty.contains('?') {
            format!("?{text}")
        } else {
            ty
        }
    }

    fn ty(&self, ty: &str) -> String {
        let name = ty.trim_start_matches('*');
        if matches!(
            name,
            "bool"
                | "byte"
                | "rune"
                | "string"
                | "error"
                | "any"
                | "int"
                | "int8"
                | "int16"
                | "int32"
                | "int64"
                | "uint"
                | "uint8"
                | "uint16"
                | "uint32"
                | "uint64"
                | "uintptr"
                | "float32"
                | "float64"
                | "complex64"
                | "complex128"
                | "func()"
        ) {
            return ty.into();
        }
        if !name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '.')
        {
            return format!("?{ty}");
        }
        format!("{}{}", &ty[..ty.len() - name.len()], self.qualify(name))
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct Members {
    pub providers: Vec<String>,
    pub bindings: Vec<Binding>,
    pub structs: Vec<StructProvider>,
    pub projections: Vec<StructProvider>,
    pub values: Vec<Value>,
}

#[derive(Serialize, Deserialize)]
pub struct StructProvider {
    pub ty: String,
    pub pointer: String,
    pub names: Vec<String>,
}

#[derive(Serialize, Deserialize)]
pub struct Field {
    pub name: String,
    pub ty: String,
    pub ignored: bool,
    pub address: String,
}

#[derive(Serialize, Deserialize)]
pub struct Binding {
    pub interface: String,
    pub concrete: String,
}

#[derive(Default, Serialize, Deserialize)]
pub struct TypeInfo {
    pub interface: bool,
    pub underlying: String,
    pub fields: Option<Vec<Field>>,
    pub methods: HashMap<String, String>,
    pub embedded: Vec<String>,
}

fn provider_type(node: Node, src: &str, scope: &Scope, op: &str) -> Result<String, String> {
    let text = |n: Node| &src[n.byte_range()];
    let expr = text(node);
    let ty = if node.child_by_field_name("function").map(text) == Some("new") {
        let args = children(node.child_by_field_name("arguments").unwrap());
        if args.len() != 1 {
            return Err(format!("invalid wire.{op} argument: {expr}"));
        }
        text(args[0])
    } else if let Some(ty) = expr
        .strip_prefix("(*")
        .and_then(|s| s.strip_suffix(")(nil)"))
    {
        ty
    } else {
        return Err(format!("unsupported wire.{op} argument: {expr}"));
    };
    let ty = scope.ty(ty);
    if ty.starts_with('?') {
        return Err(format!("unsupported wire.{op} type: {expr}"));
    }
    Ok(ty)
}

fn members(call: Node, src: &str, scope: &Scope, alias: &str) -> Result<Members, String> {
    let mut set = Members::default();
    let bind = format!("{alias}.Bind");
    let structure = format!("{alias}.Struct");
    let fields_of = format!("{alias}.FieldsOf");
    for n in children(call.child_by_field_name("arguments").unwrap()) {
        let expr = &src[n.byte_range()];
        let function = n
            .child_by_field_name("function")
            .map(|f| &src[f.byte_range()]);
        if function == Some(structure.as_str()) || function == Some(fields_of.as_str()) {
            let projection = function == Some(fields_of.as_str());
            let args = children(n.child_by_field_name("arguments").unwrap());
            let (target, fields) = args
                .split_first()
                .ok_or("wire.Struct requires a struct type")?;
            let ty = provider_type(
                *target,
                src,
                scope,
                if projection { "FieldsOf" } else { "Struct" },
            )?;
            if ty.starts_with("**") || (!projection && ty.starts_with('*')) {
                return Err(format!("wire.Struct: {ty} is not a struct"));
            }
            let mut names = Vec::new();
            for field in fields {
                let value = &src[field.byte_range()];
                let name = value
                    .strip_prefix('"')
                    .and_then(|v| v.strip_suffix('"'))
                    .ok_or("wire.Struct requires quoted field names")?;
                names.push(name.to_owned());
            }
            if projection && (names.is_empty() || names.iter().any(|n| n == "*")) {
                return Err("wire.FieldsOf requires explicit fields".into());
            }
            let list = if projection {
                &mut set.projections
            } else {
                &mut set.structs
            };
            list.push(StructProvider {
                pointer: format!("*{ty}"),
                ty,
                names,
            });
        } else if let Some(op @ ("Value" | "InterfaceValue")) =
            function.and_then(|f| f.strip_prefix(alias)?.strip_prefix('.'))
        {
            set.values.push(value(n, src, scope, op)?);
        } else if function == Some(bind.as_str()) {
            let args = children(n.child_by_field_name("arguments").unwrap());
            let [i, c] = args.as_slice() else {
                return Err("wire.Bind takes exactly two arguments".into());
            };
            set.bindings.push(Binding {
                interface: provider_type(*i, src, scope, "Bind")?,
                concrete: provider_type(*c, src, scope, "Bind")?,
            });
        } else if matches!(n.kind(), "identifier" | "selector_expression")
            && expr.matches('.').count() <= 1
        {
            set.providers.push(scope.qualify(expr));
        } else {
            return Err(format!("unsupported provider: {expr}"));
        }
    }
    Ok(set)
}

fn method_type(n: Node, src: &str, scope: &Scope) -> String {
    let text = &src[n.byte_range()];
    match n.kind() {
        "type_identifier" | "qualified_type" => scope.ty(text),
        "parameter_list" => {
            let mut types = Vec::new();
            for p in children(n) {
                let ty = method_type(p.child_by_field_name("type").unwrap(), src, scope);
                let ty = if p.kind() == "variadic_parameter_declaration" {
                    format!("...{ty}")
                } else {
                    ty
                };
                let count = p
                    .children_by_field_name("name", &mut p.walk())
                    .count()
                    .max(1);
                types.extend(std::iter::repeat_n(ty, count));
            }
            format!("({})", types.join(","))
        }
        "method_elem" | "method_declaration" | "function_type" => {
            let args = method_type(n.child_by_field_name("parameters").unwrap(), src, scope);
            let results = match n.child_by_field_name("result") {
                None => "()".into(),
                Some(r) if r.kind() == "parameter_list" => method_type(r, src, scope),
                Some(r) => format!("({})", method_type(r, src, scope)),
            };
            format!("func{args}{results}")
        }
        _ => n
            .children(&mut n.walk())
            .filter(|c| !c.is_extra())
            .map(|c| {
                if c.is_named() && c.child_count() > 0 || c.kind() == "type_identifier" {
                    method_type(c, src, scope)
                } else {
                    src[c.byte_range()].to_owned()
                }
            })
            .collect(),
    }
}

fn method(info: &mut TypeInfo, n: Node, src: &str, scope: &Scope) {
    let name = &src[n.child_by_field_name("name").unwrap().byte_range()];
    let key = if name.starts_with(char::is_uppercase) {
        name.into()
    } else {
        scope.qualify(name)
    };
    info.methods.insert(key, method_type(n, src, scope));
}

pub fn parse(
    pkg: &mut Package,
    parser: &mut Parser,
    src: &str,
    index: &Index,
    path: &str,
    file: &str,
) -> Result<(), String> {
    let tree = parser.parse(src, None).ok_or("parse failed")?;
    let root = tree.root_node();
    if root.has_error() {
        return Err("invalid Go syntax".into());
    }
    let text = |n: Node| &src[n.byte_range()];
    let mut alias = None;
    let root_pkg = path == index.root;
    let start = pkg.injectors.len();
    let mut injected = HashSet::new();
    let mut scope = Scope {
        path: if root_pkg { "" } else { path },
        imports: HashMap::new(),
    };
    for decl in children(root) {
        if root_pkg {
            if decl.kind() == "function_declaration" {
                pkg.reserved
                    .insert(text(decl.child_by_field_name("name").unwrap()).into());
            } else if matches!(
                decl.kind(),
                "var_declaration" | "type_declaration" | "const_declaration"
            ) {
                let mut specs = children(decl);
                while let Some(spec) = specs.pop() {
                    if spec.kind() == "var_spec_list" {
                        specs.extend(children(spec));
                        continue;
                    }
                    pkg.reserved.extend(
                        spec.children_by_field_name("name", &mut spec.walk())
                            .map(|n| text(n).to_owned()),
                    );
                }
            }
        }
        match decl.kind() {
            "import_declaration" => {
                for item in children(decl) {
                    let specs = if item.kind() == "import_spec_list" {
                        children(item)
                    } else {
                        vec![item]
                    };
                    for s in specs {
                        let import =
                            text(s.child_by_field_name("path").unwrap()).trim_matches(['"', '`']);
                        let local = s
                            .child_by_field_name("name")
                            .map(text)
                            .or_else(|| index.sources.get(import).map(|p| p.name.as_str()));
                        if let Some(local) = local {
                            if root_pkg && local == "_" {
                                pkg.anonymous.insert(import.to_owned());
                            }
                            if import == "github.com/google/wire" {
                                alias = Some(local);
                            }
                            scope.imports.insert(local, import);
                        }
                    }
                }
            }
            "var_declaration" => {
                for item in children(decl) {
                    let specs = if item.kind() == "var_spec_list" {
                        children(item)
                    } else {
                        vec![item]
                    };
                    for spec in specs {
                        let values = spec
                            .child_by_field_name("value")
                            .map(children)
                            .unwrap_or_default();
                        let mut cursor = spec.walk();
                        let names = spec
                            .children_by_field_name("name", &mut cursor)
                            .filter(|n| n.is_named());
                        for (i, ident) in names.enumerate() {
                            let name = scope.qualify(text(ident));
                            if let Some(ty) = spec.child_by_field_name("type") {
                                pkg.variables.insert(
                                    name.clone(),
                                    ValueType::Known(scope.signature_type(ty, src)),
                                );
                            }
                            let Some(&expr) = values.get(i) else { continue };
                            let op = expr
                                .child_by_field_name("function")
                                .map(text)
                                .and_then(|f| f.strip_prefix(alias?)?.strip_prefix('.'));
                            match op {
                                Some("NewSet") => {
                                    pkg.sets
                                        .insert(name, members(expr, src, &scope, alias.unwrap()));
                                }
                                Some(op @ ("Value" | "InterfaceValue")) => {
                                    pkg.sets.insert(
                                        name,
                                        value(expr, src, &scope, op).map(|v| Members {
                                            values: vec![v],
                                            ..Members::default()
                                        }),
                                    );
                                }
                                _ => {
                                    if let Ok(ty) = value_type(expr, src, &scope) {
                                        pkg.variables.entry(name).or_insert(ty);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            "const_declaration" => {
                for spec in children(decl) {
                    let Some(values) = spec.child_by_field_name("value") else {
                        continue;
                    };
                    let mut cursor = spec.walk();
                    let names = spec
                        .children_by_field_name("name", &mut cursor)
                        .filter(|n| n.is_named());
                    for (name, value) in names.zip(children(values)) {
                        if let Some(ty) = spec
                            .child_by_field_name("type")
                            .map(|n| ValueType::Known(scope.signature_type(n, src)))
                            .or_else(|| value_type(value, src, &scope).ok())
                        {
                            pkg.variables.insert(scope.qualify(text(name)), ty);
                        }
                        if value.kind() == "int_literal"
                            && let Some(size) = integer(text(value))
                        {
                            pkg.lengths.insert(scope.qualify(text(name)), size);
                        }
                    }
                }
            }
            "type_declaration" => {
                for spec in children(decl) {
                    if spec.kind() != "type_spec" {
                        continue;
                    }
                    let ty = spec.child_by_field_name("type").unwrap();
                    let key = scope.qualify(text(spec.child_by_field_name("name").unwrap()));
                    let info = pkg.types.entry(key).or_default();
                    info.underlying = scope.signature_type(ty, src);
                    match ty.kind() {
                        "interface_type" => {
                            info.interface = true;
                            for elem in children(ty) {
                                if elem.kind() == "method_elem" {
                                    method(info, elem, src, &scope);
                                } else {
                                    info.embedded.push(scope.ty(text(elem)));
                                }
                            }
                        }
                        "struct_type" => {
                            let mut fields = Vec::new();
                            for field in children(ty).into_iter().flat_map(children) {
                                let node = field.child_by_field_name("type").unwrap();
                                let mut ty = scope.signature_type(node, src);
                                let mut names: Vec<_> = field
                                    .children_by_field_name("name", &mut field.walk())
                                    .map(text)
                                    .collect();
                                if names.is_empty() {
                                    if text(field).starts_with('*') {
                                        ty.insert(0, '*');
                                    }
                                    info.embedded.push(ty.clone());
                                    names.push(text(node).rsplit('.').next().unwrap());
                                }
                                let ignored = field.child_by_field_name("tag").is_some_and(|tag| {
                                    text(tag)
                                        .trim_matches('`')
                                        .split_whitespace()
                                        .any(|t| t == r#"wire:"-""#)
                                });
                                for name in names {
                                    fields.push(Field {
                                        name: name.into(),
                                        ty: ty.clone(),
                                        ignored,
                                        address: String::new(),
                                    });
                                }
                            }
                            info.fields = Some(fields);
                        }
                        _ => {}
                    }
                }
            }
            "method_declaration" => {
                let receiver = decl.child_by_field_name("receiver").unwrap();
                let ty = params(receiver, src, &scope).remove(0).1;
                method(pkg.types.entry(ty).or_default(), decl, src, &scope);
            }
            "function_declaration" => {
                let name = text(decl.child_by_field_name("name").unwrap());
                let parameters = decl.child_by_field_name("parameters").unwrap();
                let variadic = children(parameters)
                    .last()
                    .is_some_and(|n| n.kind() == "variadic_parameter_declaration");
                let args = params(parameters, src, &scope);
                let results = match decl.child_by_field_name("result") {
                    None => vec![],
                    Some(r) if r.kind() == "parameter_list" => params(r, src, &scope)
                        .into_iter()
                        .map(|(_, ty)| ty)
                        .collect(),
                    Some(r) => vec![scope.signature_type(r, src)],
                };
                pkg.funcs.insert(
                    scope.qualify(name),
                    Signature {
                        args,
                        results,
                        variadic,
                    },
                );
                if !root_pkg {
                    continue;
                }
                if let (Some(a), Some(body)) = (alias, decl.child_by_field_name("body")) {
                    if let Some(call) = injector_call(body, src, a)? {
                        injected.insert(decl.start_byte());
                        pkg.injectors.push(Injector {
                            name: name.into(),
                            set: members(call, src, &scope, a)?,
                            file: file.into(),
                            doc: doc(decl, src).into(),
                        });
                    }
                }
            }
            _ => {}
        }
    }
    if pkg.injectors.len() > start {
        for decl in children(root) {
            if matches!(
                decl.kind(),
                "function_declaration"
                    | "method_declaration"
                    | "type_declaration"
                    | "const_declaration"
                    | "var_declaration"
            ) && !injected.contains(&decl.start_byte())
            {
                pkg.declarations.push(declaration(decl, src, &scope, file));
            }
        }
    }
    Ok(())
}

fn doc<'a>(decl: Node, src: &'a str) -> &'a str {
    let mut prev = decl;
    while let Some(c) = prev.prev_named_sibling() {
        if c.kind() != "comment" || c.end_position().row + 1 != prev.start_position().row {
            break;
        }
        prev = c;
    }
    src[prev.start_byte()..decl.start_byte()].trim_end()
}

fn injector_call<'a>(body: Node<'a>, src: &str, alias: &str) -> Result<Option<Node<'a>>, String> {
    let build = format!("{alias}.Build");
    let text = |n: Node| &src[n.byte_range()];
    let mut stack = vec![body];
    let mut calls = vec![];
    while let Some(n) = stack.pop() {
        if n.kind() == "call_expression"
            && n.child_by_field_name("function").map(text) == Some(build.as_str())
        {
            calls.push(n);
        }
        stack.extend(children(n));
    }
    if calls.is_empty() {
        return Ok(None);
    }
    let invalid = "injector must consist of only the wire.Build call and an optional return";
    let statements = children(body)
        .into_iter()
        .flat_map(children)
        .filter(|s| s.kind() != "empty_statement")
        .collect::<Vec<_>>();
    let [first, rest @ ..] = statements.as_slice() else {
        return Err(invalid.into());
    };
    if calls.len() != 1
        || first.kind() != "expression_statement"
        || rest.len() > 1
        || rest.first().is_some_and(|s| s.kind() != "return_statement")
    {
        return Err(invalid.into());
    }
    let expr = children(*first)[0];
    if expr != calls[0]
        && !(expr.child_by_field_name("function").map(text) == Some("panic")
            && expr
                .child_by_field_name("arguments")
                .is_some_and(|args| children(args) == calls))
    {
        return Err(invalid.into());
    }
    Ok(Some(calls[0]))
}

fn declaration(decl: Node, src: &str, scope: &Scope, file: &str) -> Declaration {
    let doc = if file.is_empty() { "" } else { doc(decl, src) };
    let start = decl.start_byte() - if doc.is_empty() { 0 } else { doc.len() + 1 };
    let mut references = Vec::new();
    let mut locals = Vec::new();
    let mut stack = vec![decl];
    while let Some(n) = stack.pop() {
        let range = n.start_byte() - start..n.end_byte() - start;
        let text = &src[n.byte_range()];
        if matches!(n.kind(), "selector_expression" | "qualified_type")
            && text.matches('.').count() == 1
            && text
                .split_once('.')
                .is_some_and(|(p, _)| scope.imports.contains_key(p))
        {
            references.push((range, scope.qualify(text)));
        } else {
            if !is_key(n)
                && n.kind() == "identifier"
                && n != decl.child_by_field_name("name").unwrap_or(decl)
            {
                locals.push((range, text.into()));
            }
            stack.extend(children(n));
        }
    }
    let text = if doc.is_empty() {
        src[decl.byte_range()].to_owned()
    } else {
        format!("{doc}\n{}", &src[decl.byte_range()])
    };
    Declaration {
        file: file.into(),
        text,
        references,
        locals,
    }
}

#[derive(Serialize, Deserialize)]
pub enum ValueType {
    Known(String),
    Variable(String),
    Call(String),
}

impl ValueType {
    pub fn dependency(&self) -> Option<&str> {
        match self {
            Self::Known(ty) if ty.contains(['[', '?', '{']) => None,
            Self::Known(ty) => Some(ty.trim_start_matches('*')),
            Self::Variable(name) | Self::Call(name) => Some(name),
        }
    }
    pub fn resolve<'a>(&'a self, pkg: &'a Package, allow_call: bool) -> Result<&'a str, String> {
        let mut current = self;
        let mut seen = HashSet::new();
        loop {
            match current {
                Self::Known(t) => return Ok(t),
                Self::Variable(name) => {
                    if !seen.insert(name) {
                        return Err(format!("cyclic value: {name}"));
                    }
                    current = pkg
                        .variables
                        .get(name)
                        .ok_or_else(|| format!("not a package variable: {name}"))?;
                }
                Self::Call(name) => {
                    if let Some(sig) = pkg.funcs.get(name) {
                        if (!allow_call && seen.is_empty()) || sig.results.len() != 1 {
                            return Err(format!("invalid value call: {name}"));
                        }
                        return Ok(&sig.results[0]);
                    }
                    if pkg.types.contains_key(name) || crate::names::is_basic(name) {
                        return Ok(name);
                    }
                    return Err(format!("unknown value type: {name}"));
                }
            }
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct Value {
    pub ty: ValueType,
    pub interface: Option<String>,
    pub expr: Declaration,
}

fn value_type(n: Node, src: &str, scope: &Scope) -> Result<ValueType, String> {
    use ValueType::*;
    let raw = &src[n.byte_range()];
    let ty = match n.kind() {
        "interpreted_string_literal" | "raw_string_literal" => "string".into(),
        "int_literal" => "int".into(),
        "float_literal" => "float64".into(),
        "rune_literal" => "rune".into(),
        "true" | "false" => "bool".into(),
        "identifier" | "selector_expression" => {
            let name = scope.qualify(raw);
            if name.starts_with('?') {
                return Err(format!("wire.Value: {raw} is not in package scope"));
            }
            return Ok(Variable(name));
        }
        "composite_literal" => scope.signature_type(n.child_by_field_name("type").unwrap(), src),
        "type_conversion_expression" => {
            scope.signature_type(n.child_by_field_name("type").unwrap(), src)
        }
        "call_expression" => {
            let f = &src[n.child_by_field_name("function").unwrap().byte_range()];
            if f == "new" {
                return Ok(Known(format!(
                    "*{}",
                    provider_type(n, src, scope, "Value")?
                )));
            }
            return Ok(Call(scope.ty(f)));
        }
        "unary_expression" if raw.starts_with('&') => {
            let Known(t) = value_type(children(n)[0], src, scope)? else {
                return Err(format!("unsupported address: {raw}"));
            };
            format!("*{t}")
        }
        "parenthesized_expression" => return value_type(children(n)[0], src, scope),
        "unary_expression" if raw.starts_with(['+', '-']) => {
            return value_type(children(n)[0], src, scope);
        }
        _ => return Err(format!("unsupported value: {raw}")),
    };
    Ok(Known(ty))
}

fn value(n: Node, src: &str, scope: &Scope, op: &str) -> Result<Value, String> {
    let args = children(n.child_by_field_name("arguments").unwrap());
    let (interface, expr) = match (op, args.as_slice()) {
        ("Value", [v]) => (None, *v),
        ("InterfaceValue", [i, v]) => (Some(provider_type(*i, src, scope, op)?), *v),
        _ => return Err(format!("invalid wire.{op} arguments")),
    };
    let ty = value_type(expr, src, scope)?;
    let mut code = declaration(expr, src, scope, "");
    if !scope.path.is_empty() {
        let mut nodes = vec![expr];
        while let Some(node) = nodes.pop() {
            if matches!(node.kind(), "qualified_type" | "selector_expression") {
                continue;
            }
            let name = &src[node.byte_range()];
            if matches!(node.kind(), "type_identifier" | "identifier")
                && !crate::names::is_basic(name)
                && name != "new"
                && !is_key(node)
            {
                code.references.push((
                    node.start_byte() - expr.start_byte()..node.end_byte() - expr.start_byte(),
                    scope.qualify(name),
                ));
            }
            nodes.extend(children(node));
        }
    }
    Ok(Value {
        ty,
        interface,
        expr: code,
    })
}

fn is_key(n: Node) -> bool {
    n.parent()
        .and_then(|p| p.parent())
        .is_some_and(|p| p.kind() == "keyed_element" && p.child_by_field_name("key") == n.parent())
}

impl Package {
    pub fn merge(&mut self, other: Self) {
        self.variables.extend(other.variables);
        self.lengths.extend(other.lengths);
        self.funcs.extend(other.funcs);
        self.sets.extend(other.sets);
        self.injectors.extend(other.injectors);
        self.anonymous.extend(other.anonymous);
        self.reserved.extend(other.reserved);
        self.declarations.extend(other.declarations);
        self.types.extend(other.types);
    }
}

use crate::packages::Index;
use std::collections::HashMap;
use tree_sitter::{Node, Parser};

#[derive(Default)]
pub struct Package {
    pub lengths: HashMap<String, String>,
    pub funcs: HashMap<String, Signature>,
    pub sets: HashMap<String, Result<Members, String>>,
    pub injectors: Vec<(String, Members)>,
    pub types: HashMap<String, TypeInfo>,
}

pub struct Signature {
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
            "?variadic".into()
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

#[derive(Default)]
pub struct Members {
    pub providers: Vec<String>,
    pub bindings: Vec<Binding>,
    pub structs: Vec<StructProvider>,
}

pub struct StructProvider {
    pub ty: String,
    pub pointer: String,
    pub names: Vec<String>,
}

pub struct Field {
    pub name: String,
    pub ty: String,
    pub ignored: bool,
}

pub struct Binding {
    pub interface: String,
    pub concrete: String,
}

#[derive(Default)]
pub struct TypeInfo {
    pub interface: bool,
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
    for n in children(call.child_by_field_name("arguments").unwrap()) {
        let expr = &src[n.byte_range()];
        let function = n
            .child_by_field_name("function")
            .map(|f| &src[f.byte_range()]);
        if function == Some(structure.as_str()) {
            let args = children(n.child_by_field_name("arguments").unwrap());
            let (target, fields) = args
                .split_first()
                .ok_or("wire.Struct requires a struct type")?;
            let ty = provider_type(*target, src, scope, "Struct")?;
            let mut names = Vec::new();
            for field in fields {
                let value = &src[field.byte_range()];
                let name = value
                    .strip_prefix('"')
                    .and_then(|v| v.strip_suffix('"'))
                    .ok_or("wire.Struct requires quoted field names")?;
                names.push(name.to_owned());
            }
            set.structs.push(StructProvider {
                pointer: format!("*{ty}"),
                ty,
                names,
            });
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
) -> Result<(), String> {
    let tree = parser.parse(src, None).ok_or("parse failed")?;
    let root = tree.root_node();
    if root.has_error() {
        return Err("invalid Go syntax".into());
    }
    let text = |n: Node| &src[n.byte_range()];
    let mut alias = None;
    let root_pkg = path == index.root;
    let mut scope = Scope {
        path: if root_pkg { "" } else { path },
        imports: HashMap::new(),
    };
    for decl in children(root) {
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
                            if import == "github.com/google/wire" {
                                alias = Some(local);
                            }
                            scope.imports.insert(local, import);
                        }
                    }
                }
            }
            "var_declaration" if alias.is_some() => {
                for item in children(decl) {
                    let specs = if item.kind() == "var_spec_list" {
                        children(item)
                    } else {
                        vec![item]
                    };
                    for spec in specs {
                        let Some(values) = spec.child_by_field_name("value") else {
                            continue;
                        };
                        for call in children(values) {
                            if call.child_by_field_name("function").map(text)
                                == Some(&format!("{}.NewSet", alias.unwrap()))
                            {
                                if children(values).len() != 1 {
                                    return Err("unsupported grouped assignment".into());
                                }
                                let name = text(spec.child_by_field_name("name").unwrap());
                                pkg.sets.insert(
                                    scope.qualify(name),
                                    members(call, src, &scope, alias.unwrap()),
                                );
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
                let args = params(decl.child_by_field_name("parameters").unwrap(), src, &scope);
                let results = match decl.child_by_field_name("result") {
                    None => vec![],
                    Some(r) if r.kind() == "parameter_list" => params(r, src, &scope)
                        .into_iter()
                        .map(|(_, ty)| ty)
                        .collect(),
                    Some(r) => vec![scope.signature_type(r, src)],
                };
                pkg.funcs
                    .insert(scope.qualify(name), Signature { args, results });
                if !root_pkg {
                    continue;
                }
                if let (Some(a), Some(body)) = (alias, decl.child_by_field_name("body")) {
                    let build = format!("{a}.Build");
                    let mut stack = vec![body];
                    while let Some(n) = stack.pop() {
                        if n.kind() == "call_expression"
                            && n.child_by_field_name("function").map(text) == Some(build.as_str())
                        {
                            pkg.injectors
                                .push((name.into(), members(n, src, &scope, a)?));
                        } else {
                            stack.extend(children(n));
                        }
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

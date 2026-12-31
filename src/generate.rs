use crate::names::Names;
use crate::packages::{Imports, Index};
use crate::parse::{Binding, Field, Members, Package, Signature, StructProvider};
use crate::parse::{Declaration, Value};
use std::collections::{HashMap, HashSet};

type Result<T> = std::result::Result<T, String>;

struct Output<'a> {
    ty: &'a str,
    cleanup: bool,
    error: bool,
}

fn output<'a>(name: &str, sig: &'a Signature) -> Result<Output<'a>> {
    let Some((ty, tail)) = sig.results.split_first() else {
        return Err(format!("no result: {name}"));
    };
    let cleanup = tail.first().is_some_and(|t| t == "func()");
    let error = tail.last().is_some_and(|t| t == "error");
    if tail.len() != cleanup as usize + error as usize
        || ty.starts_with('?')
        || sig.args.iter().any(|(_, t)| t.starts_with('?'))
    {
        return Err(format!("unsupported signature: {name}"));
    }
    Ok(Output { ty, cleanup, error })
}

impl Package {
    fn methods(&self, ty: &str, seen: &mut HashSet<String>) -> Result<HashMap<String, String>> {
        if !seen.insert(ty.into()) {
            return Ok(HashMap::new());
        }
        let base = ty.strip_prefix('*').unwrap_or(ty);
        if base.starts_with('*')
            || (ty != base && self.types.get(base).is_some_and(|info| info.interface))
        {
            return Ok(HashMap::new());
        }
        let mut methods = HashMap::new();
        if let Some(info) = self.types.get(base) {
            for embedded in &info.embedded {
                if info.interface && !self.types.get(embedded).is_some_and(|t| t.interface) {
                    return Err(format!(
                        "wire.Bind: unsupported embedded interface {embedded}"
                    ));
                }
                let child = if ty.starts_with('*')
                    && !embedded.starts_with('*')
                    && !self.types.get(embedded).is_some_and(|t| t.interface)
                {
                    format!("*{embedded}")
                } else {
                    embedded.clone()
                };
                methods.extend(self.methods(&child, seen)?);
            }
            methods.extend(info.methods.clone());
        }
        if ty != base
            && let Some(info) = self.types.get(ty)
        {
            methods.extend(info.methods.clone());
        }
        Ok(methods)
    }

    fn check_binding(&self, b: &Binding, op: &str) -> Result<()> {
        let Binding {
            interface,
            concrete,
        } = b;
        if interface == concrete {
            return Err("cannot bind interface to itself".into());
        }
        if !self.types.get(interface).is_some_and(|info| info.interface) {
            return Err(format!("wire.{op}: {interface} is not a named interface"));
        }
        let required = self.methods(interface, &mut HashSet::new())?;
        let actual = self.methods(concrete, &mut HashSet::new())?;
        for (name, sig) in required {
            if actual.get(&name) != Some(&sig) {
                return Err(format!(
                    "wire.{op}: {concrete} does not implement {interface}: expected {name} {sig}"
                ));
            }
        }
        Ok(())
    }
}

impl StructProvider {
    fn inputs<'a>(&self, pkg: &'a Package) -> Result<Vec<&'a Field>> {
        let fields = pkg
            .types
            .get(self.ty.trim_start_matches('*'))
            .and_then(|t| t.fields.as_ref())
            .ok_or_else(|| format!("wire.Struct: {} is not a struct", self.ty))?;
        let selected: Vec<_> = if self.names == ["*"] {
            fields.iter().filter(|f| !f.ignored).collect()
        } else {
            let mut selected = Vec::new();
            for name in &self.names {
                let field = fields
                    .iter()
                    .find(|f| f.name == *name)
                    .or_else(|| fields.iter().find(|f| f.name.eq_ignore_ascii_case(name)))
                    .ok_or_else(|| format!("wire.Struct: unknown field {}.{name}", self.ty))?;
                if field.ignored {
                    return Err(format!("wire.Struct: ignored field {}.{name}", self.ty));
                }
                selected.push(field);
            }
            selected
        };
        let mut seen = HashSet::new();
        for field in &selected {
            if field.name == "_"
                || (self.ty.contains('.') && !field.name.starts_with(char::is_uppercase))
            {
                return Err(format!(
                    "wire.Struct: inaccessible field {}.{}",
                    self.ty, field.name
                ));
            }
            if field.ty.starts_with('?') {
                return Err(format!(
                    "wire.Struct: unsupported field type {}.{}",
                    self.ty, field.name
                ));
            }
            if !seen.insert(&field.ty) {
                return Err(format!(
                    "wire.Struct: {} has multiple fields of type {}",
                    self.ty, field.ty
                ));
            }
        }
        Ok(selected)
    }
}

#[derive(Clone, Copy)]
enum Provider<'a> {
    Function(&'a str),
    Struct(&'a StructProvider),
    Projection {
        parent: &'a str,
        field: &'a Field,
        address: bool,
    },
    Value(&'a Value),
}

#[derive(Default)]
struct Globals<'a> {
    values: Vec<(&'a Value, String)>,
}

impl<'a> Globals<'a> {
    fn name(&mut self, value: &'a Value, ty: &str, imports: &mut Imports) -> String {
        if let Some((_, name)) = self.values.iter().find(|(v, _)| std::ptr::eq(*v, value)) {
            return name.clone();
        }
        let ty = ty.strip_prefix('*').unwrap_or(ty);
        let base = if ty.contains(['[', '*', '{']) {
            ""
        } else {
            ty.rsplit('.').next().unwrap()
        };
        let mut chars = base.chars();
        let first = chars
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_default();
        let name = imports
            .names
            .claim(&format!("_wire{first}{}Value", chars.as_str()));
        self.values.push((value, name.clone()));
        name
    }
}

struct Plan<'a, 'b> {
    globals: &'b mut Globals<'a>,
    imports: &'b mut Imports<'a>,
    names: Names,
    err: String,
    result: String,
    pkg: &'a Package,
    target: Output<'a>,
    providers: HashMap<&'a str, Provider<'a>>,
    struct_fields: HashMap<&'a str, Vec<&'a Field>>,
    bindings: HashMap<&'a str, &'a str>,
    values: HashMap<&'a str, String>,
    visiting: HashSet<&'a str>,
    cleanups: Vec<String>,
    body: String,
}

impl<'a> Plan<'a, '_> {
    fn provide(&mut self, ty: &'a str, provider: Provider<'a>) -> Result<()> {
        if self.values.contains_key(ty)
            || self.bindings.contains_key(ty)
            || self.providers.insert(ty, provider).is_some()
        {
            return Err(format!("duplicate provider: {ty}"));
        }
        Ok(())
    }

    fn register(
        &mut self,
        set: &'a Members,
        mut available: HashSet<&'a str>,
    ) -> Result<HashSet<&'a str>> {
        for name in &set.providers {
            if let Some(child) = self.pkg.sets.get(name) {
                if !self.visiting.insert(name) {
                    return Err(format!("set cycle: {name}"));
                }
                available
                    .extend(self.register(child.as_ref().map_err(Clone::clone)?, HashSet::new())?);
                self.visiting.remove(name.as_str());
            } else {
                let sig = self
                    .pkg
                    .funcs
                    .get(name)
                    .ok_or_else(|| format!("unknown provider: {name}"))?;
                let ty = output(name, sig)?.ty;
                self.provide(ty, Provider::Function(name))?;
                available.insert(ty);
            }
        }
        for spec in &set.structs {
            let fields = spec.inputs(self.pkg)?;
            let provider = Provider::Struct(spec);
            for ty in [spec.ty.as_str(), spec.pointer.as_str()] {
                self.provide(ty, provider)?;
                available.insert(ty);
            }
            self.struct_fields.insert(&spec.ty, fields);
        }
        for item in &set.values {
            let actual = item.ty.resolve(self.pkg, item.interface.is_some())?;
            let ty = if let Some(interface) = &item.interface {
                self.pkg.check_binding(
                    &Binding {
                        interface: interface.clone(),
                        concrete: actual.to_owned(),
                    },
                    "InterfaceValue",
                )?;
                interface.as_str()
            } else {
                if self.pkg.types.get(actual).is_some_and(|t| t.interface)
                    || matches!(actual, "error" | "any")
                {
                    return Err(
                        "wire.Value cannot provide an interface; use wire.InterfaceValue".into(),
                    );
                }
                actual
            };
            self.provide(ty, Provider::Value(item))?;
            available.insert(ty);
        }
        for spec in &set.projections {
            for field in spec.inputs(self.pkg)? {
                let parent = spec.ty.as_str();
                self.provide(
                    &field.ty,
                    Provider::Projection {
                        parent,
                        field,
                        address: false,
                    },
                )?;
                available.insert(&field.ty);
                if parent.starts_with('*') {
                    self.provide(
                        &field.address,
                        Provider::Projection {
                            parent,
                            field,
                            address: true,
                        },
                    )?;
                    available.insert(&field.address);
                }
            }
        }
        for binding in &set.bindings {
            self.pkg.check_binding(binding, "Bind")?;
            let interface = binding.interface.as_str();
            let concrete = binding.concrete.as_str();
            if !available.contains(concrete) {
                return Err(format!(
                    "wire.Bind: missing provider for {concrete} in this set"
                ));
            }
            if self.values.contains_key(interface)
                || self.providers.contains_key(interface)
                || self.bindings.insert(interface, concrete).is_some()
            {
                return Err(format!("duplicate provider: {interface}"));
            }
            available.insert(interface);
        }
        Ok(available)
    }

    fn check_used(&self, set: &Members) -> Result<()> {
        for name in &set.providers {
            if let Some(sig) = self.pkg.funcs.get(name)
                && !self.values.contains_key(sig.results[0].as_str())
            {
                return Err(format!("unused provider: {name}"));
            }
        }
        for item in &set.values {
            let ty = match &item.interface {
                Some(i) => i.as_str(),
                None => item.ty.resolve(self.pkg, false)?,
            };
            if !self.values.contains_key(ty) {
                return Err(format!("unused value: {ty}"));
            }
        }
        for spec in &set.structs {
            if !self.values.contains_key(spec.ty.as_str())
                && !self.values.contains_key(spec.pointer.as_str())
            {
                return Err(format!("unused provider: {}", spec.ty));
            }
        }
        for b in &set.bindings {
            if !self.values.contains_key(b.interface.as_str()) {
                return Err(format!("unused interface binding: {}", b.interface));
            }
        }
        Ok(())
    }

    fn cleanup(&self) -> String {
        self.cleanups
            .iter()
            .rev()
            .map(|name| format!("{name}()\n"))
            .collect()
    }

    fn zero(&self) -> String {
        let mut ty = self.target.ty;
        let mut visited = HashSet::new();
        while !ty.starts_with('*')
            && let Some(info) = self.pkg.types.get(ty)
        {
            if info.interface || info.fields.is_some() || !visited.insert(ty) {
                break;
            }
            ty = &info.underlying;
        }
        let info = self.pkg.types.get(ty);
        if ty.starts_with('*')
            || ty.starts_with("[]")
            || ty.starts_with("map[")
            || matches!(ty, "any" | "error")
            || info.is_some_and(|i| i.interface)
        {
            return "nil".into();
        }
        if ty.starts_with('[') || info.is_some_and(|i| i.fields.is_some()) {
            return format!("{}{{}}", self.result);
        }
        match ty {
            "bool" => "false".into(),
            "string" => "\"\"".into(),
            "byte" | "rune" | "int" | "int8" | "int16" | "int32" | "int64" | "uint" | "uint8"
            | "uint16" | "uint32" | "uint64" | "uintptr" | "float32" | "float64" | "complex64"
            | "complex128" => "0".into(),
            _ => format!("*new({})", self.result),
        }
    }

    fn resolve(&mut self, ty: &'a str) -> Result<String> {
        if let Some(v) = self.values.get(ty) {
            return Ok(v.clone());
        }
        if !self.visiting.insert(ty) {
            return Err(format!("dependency cycle: {ty}"));
        }
        let value = if let Some(&concrete) = self.bindings.get(ty) {
            self.resolve(concrete)?
        } else {
            match self
                .providers
                .get(ty)
                .copied()
                .ok_or_else(|| format!("missing provider: {ty}"))?
            {
                Provider::Function(name) => self.construct(name)?,
                Provider::Value(item) => {
                    let actual = item.ty.resolve(self.pkg, item.interface.is_some())?;
                    let global = self.globals.name(item, actual, self.imports);
                    let local = self.names.variable(ty, "v", self.imports.index);
                    self.body.push_str(&format!("{local} := {global}\n"));
                    local
                }
                Provider::Projection {
                    parent,
                    field,
                    address,
                } => {
                    let parent = self.resolve(parent)?;
                    let local = self.names.variable(ty, "v", self.imports.index);
                    let prefix = if address { "&" } else { "" };
                    self.body
                        .push_str(&format!("{local} := {prefix}{parent}.{}\n", field.name));
                    local
                }
                Provider::Struct(spec) => {
                    let mut entries = Vec::new();
                    for field in self.struct_fields[spec.ty.as_str()].clone() {
                        entries.push(format!("{}: {},\n", field.name, self.resolve(&field.ty)?));
                    }
                    let value = self.names.variable(ty, "v", self.imports.index);
                    let addr = if ty == spec.pointer { "&" } else { "" };
                    let name = self.imports.render(&spec.ty)?;
                    self.body.push_str(&format!(
                        "{value} := {addr}{name}{{{}}}\n",
                        if entries.is_empty() {
                            String::new()
                        } else {
                            format!("\n{}", entries.concat())
                        }
                    ));
                    value
                }
            }
        };
        self.visiting.remove(ty);
        self.values.insert(ty, value.clone());
        Ok(value)
    }

    fn construct(&mut self, name: &str) -> Result<String> {
        let sig = &self.pkg.funcs[name];
        let out = output(name, sig)?;
        if out.error && !self.target.error || out.cleanup && !self.target.cleanup {
            return Err(format!("injector cannot propagate results of {name}"));
        }
        let mut args = sig
            .args
            .iter()
            .map(|(_, t)| self.resolve(t))
            .collect::<Result<Vec<_>>>()?
            .join(", ");
        if sig.variadic {
            args.push_str("...");
        }
        let value = self.names.variable(out.ty, "v", self.imports.index);
        let mut lhs = value.clone();
        let cleanup = out.cleanup.then(|| self.names.claim("cleanup"));
        if let Some(c) = &cleanup {
            lhs.push_str(&format!(", {c}"));
        }
        let err = &self.err;
        if out.error {
            lhs.push_str(&format!(", {err}"));
        }
        let name = self.imports.render(name)?;
        self.body.push_str(&format!("{lhs} := {name}({args})\n"));
        if out.error {
            let nil = if self.target.cleanup { ", nil" } else { "" };
            self.body.push_str(&format!(
                "if {err} != nil {{\n{}return {}{nil}, {err}\n}}\n",
                self.cleanup(),
                self.zero()
            ));
        }
        if let Some(c) = cleanup {
            self.cleanups.push(c);
        }
        Ok(value)
    }
}

fn injector<'a>(
    pkg: &'a Package,
    globals: &mut Globals<'a>,
    imports: &mut Imports<'a>,
    name: &str,
    members: &'a Members,
) -> Result<String> {
    let sig = &pkg.funcs[name];
    let target = output(name, sig)?;
    let mut names = imports.names.clone();
    let err = names.claim("err");
    let mut values = HashMap::new();
    let mut args = Vec::new();
    for (i, (original, ty)) in sig.args.iter().enumerate() {
        let param = if original.is_empty() || original == "_" {
            names.variable(ty, "arg", imports.index)
        } else {
            names.claim(original)
        };
        let rendered = imports.render(ty)?;
        if sig.variadic && i + 1 == sig.args.len() {
            args.push(format!("{param} ...{}", &rendered[2..]));
        } else {
            args.push(format!("{param} {rendered}"));
        }
        if values.insert(ty.as_str(), param).is_some() {
            return Err(format!("duplicate parameter: {ty}"));
        }
    }
    let result = imports.render(target.ty)?;
    let mut results = sig.results.clone();
    results[0] = result.clone();
    let mut plan = Plan {
        globals,
        imports,
        names,
        err,
        result,
        pkg,
        target,
        providers: HashMap::new(),
        bindings: HashMap::new(),
        struct_fields: HashMap::new(),
        values,
        visiting: HashSet::new(),
        cleanups: vec![],
        body: String::new(),
    };
    plan.register(members, plan.values.keys().copied().collect())?;
    let value = plan.resolve(plan.target.ty)?;
    plan.check_used(members)?;
    let cleanup = if plan.target.cleanup {
        format!(", func() {{\n{}}}", plan.cleanup())
    } else {
        String::new()
    };
    let err = if plan.target.error { ", nil" } else { "" };
    let result = if results.len() == 1 {
        results.remove(0)
    } else {
        format!("({})", results.join(", "))
    };
    Ok(format!(
        "func {name}({}) {result} {{\n{}return {value}{cleanup}{err}\n}}\n\n",
        args.join(", "),
        plan.body
    ))
}

pub fn generate(pkg: &Package, index: &Index) -> Result<String> {
    let package = &index.sources[&index.root].name;
    let mut imports = Imports {
        index,
        aliases: Default::default(),
        names: Names::new(&pkg.reserved),
    };
    let mut globals = Globals::default();
    let mut code = String::new();
    let mut file = "";
    for item in &pkg.injectors {
        if file != item.file {
            file = &item.file;
            code.push_str(&format!("// Injectors from {file}:\n\n"));
        }
        if !item.doc.is_empty() {
            code.push_str(&item.doc);
            code.push('\n');
        }
        let first = globals.values.len();
        let before = imports.aliases.len();
        let mut body = injector(pkg, &mut globals, &mut imports, &item.name, &item.set)?;
        // 新导入的包名可能与局部变量冲突，按完整的当前作用域重新命名。
        if imports.aliases.len() != before {
            body = injector(pkg, &mut globals, &mut imports, &item.name, &item.set)?;
        }
        code.push_str(&body);
        if first < globals.values.len() {
            code.push_str("var (\n");
            for (item, name) in &globals.values[first..] {
                let expr = render_declaration(&item.expr, &mut imports)?;
                code.push_str(&format!("{name} = {expr}\n"));
            }
            code.push_str(")\n\n");
        }
    }
    file = "";
    for decl in &pkg.declarations {
        if file != decl.file {
            file = &decl.file;
            code.push_str(&format!("// {file}:\n\n"));
        }
        let text = render_declaration(decl, &mut imports)?;
        code.push_str(&format!("{text}\n\n"));
    }
    let mut header = format!(
        "// Code generated by Wire. DO NOT EDIT.\n\n//go:generate go run -mod=mod github.com/google/wire/cmd/wire\n//go:build !wireinject\n// +build !wireinject\n\npackage {package}\n\n"
    );
    if !imports.aliases.is_empty() {
        header.push_str("import (\n");
        for (path, alias) in imports.aliases {
            if alias != index.sources[&path].name {
                header.push_str(&alias);
                header.push(' ');
            }
            header.push_str(&format!("{path:?}\n"));
        }
        header.push_str(")\n\n");
    }
    if !pkg.anonymous.is_empty() {
        header.push_str("import (\n");
        for path in &pkg.anonymous {
            header.push_str(&format!("_ {path:?}\n"));
        }
        header.push_str(")\n\n");
    }
    Ok(header + &code)
}

fn render_declaration(decl: &Declaration, imports: &mut Imports) -> Result<String> {
    let mut text = decl.text.clone();
    let mut edits = Vec::new();
    for (range, symbol) in decl.references.iter().rev() {
        edits.push((range.clone(), imports.render(symbol)?));
    }
    let mut names = imports.names.clone();
    let mut renamed = HashMap::new();
    for (_, local) in &decl.locals {
        names.reserve(local);
    }
    for (range, local) in &decl.locals {
        if imports.aliases.values().any(|alias| alias == local) {
            let name = renamed.entry(local).or_insert_with(|| names.claim(local));
            edits.push((range.clone(), name.clone()));
        }
    }
    edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    for (range, value) in edits {
        text.replace_range(range, &value);
    }
    Ok(text)
}

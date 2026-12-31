use crate::packages::{Imports, Index};
use crate::parse::{Binding, Members, Package, Signature};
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

    fn check_binding(&self, b: &Binding) -> Result<()> {
        let Binding {
            interface,
            concrete,
        } = b;
        if interface == concrete {
            return Err("cannot bind interface to itself".into());
        }
        if !self.types.get(interface).is_some_and(|info| info.interface) {
            return Err(format!("wire.Bind: {interface} is not a named interface"));
        }
        let required = self.methods(interface, &mut HashSet::new())?;
        let actual = self.methods(concrete, &mut HashSet::new())?;
        for (name, sig) in required {
            if actual.get(&name) != Some(&sig) {
                return Err(format!(
                    "wire.Bind: {concrete} does not implement {interface}: expected {name} {sig}"
                ));
            }
        }
        Ok(())
    }
}

struct Plan<'a, 'b> {
    imports: &'b mut Imports<'a>,
    result: String,
    pkg: &'a Package,
    target: Output<'a>,
    providers: HashMap<&'a str, &'a str>,
    bindings: HashMap<&'a str, &'a str>,
    values: HashMap<&'a str, String>,
    visiting: HashSet<&'a str>,
    cleanups: Vec<String>,
    body: String,
}

impl<'a> Plan<'a, '_> {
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
                if self.values.contains_key(ty)
                    || self.bindings.contains_key(ty)
                    || self.providers.insert(ty, name).is_some()
                {
                    return Err(format!("duplicate provider: {ty}"));
                }
                available.insert(ty);
            }
        }
        for binding in &set.bindings {
            self.pkg.check_binding(binding)?;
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

    fn cleanup(&self) -> String {
        self.cleanups
            .iter()
            .rev()
            .map(|c| {
                format!(
                    "{c}()
"
                )
            })
            .collect()
    }

    fn resolve(&mut self, ty: &'a str) -> Result<String> {
        if let Some(v) = self.values.get(ty) {
            return Ok(v.clone());
        }
        if !self.visiting.insert(ty) {
            return Err(format!("dependency cycle: {ty}"));
        }
        if let Some(&concrete) = self.bindings.get(ty) {
            let v = self.resolve(concrete)?;
            self.visiting.remove(ty);
            self.values.insert(ty, v.clone());
            return Ok(v);
        }
        let name = *self
            .providers
            .get(ty)
            .ok_or_else(|| format!("missing provider: {ty}"))?;
        let sig = &self.pkg.funcs[name];
        let out = output(name, sig)?;
        if out.error && !self.target.error || out.cleanup && !self.target.cleanup {
            return Err(format!("injector cannot propagate results of {name}"));
        }
        let args = sig
            .args
            .iter()
            .map(|(_, t)| self.resolve(t))
            .collect::<Result<Vec<_>>>()?
            .join(", ");
        let i = self.values.len();
        let value = format!("wireValue{i}");
        let cleanup = format!("wireCleanup{i}");
        let mut lhs = value.clone();
        if out.cleanup {
            lhs.push_str(&format!(", {cleanup}"));
        }
        if out.error {
            lhs.push_str(", wireErr");
        }
        let name = self.imports.render(name)?;
        self.body.push_str(&format!(
            "{lhs} := {name}({args})
"
        ));
        if out.error {
            let nil = if self.target.cleanup { ", nil" } else { "" };
            self.body.push_str(&format!(
                "if wireErr != nil {{
{}var zero {}
return zero{nil}, wireErr
}}
",
                self.cleanup(),
                self.result
            ));
        }
        if out.cleanup {
            self.cleanups.push(cleanup);
        }
        self.visiting.remove(ty);
        self.values.insert(ty, value.clone());
        Ok(value)
    }
}

pub fn generate(pkg: &Package, index: &Index) -> Result<String> {
    if pkg.injectors.is_empty() {
        return Err("no wire.Build found".into());
    }
    let package = &index.sources[&index.root].name;
    let mut imports = Imports {
        index,
        aliases: Default::default(),
    };
    let header = format!(
        "// Code generated by rs-wire. DO NOT EDIT.

//go:build !wireinject

package {package}
"
    );
    let mut code = String::new();
    for (name, members) in &pkg.injectors {
        let sig = &pkg.funcs[name];
        let target = output(name, sig)?;
        let result = imports.render(target.ty)?;
        let mut results = sig.results.clone();
        results[0] = result.clone();
        let mut plan = Plan {
            result,
            imports: &mut imports,
            pkg,
            target,
            providers: HashMap::new(),
            bindings: HashMap::new(),
            values: HashMap::new(),
            visiting: HashSet::new(),
            cleanups: vec![],
            body: String::new(),
        };
        let mut args = vec![];
        for (i, (_, ty)) in sig.args.iter().enumerate() {
            let param = format!("wireArg{i}");
            args.push(format!("{param} {}", plan.imports.render(ty)?));
            if plan.values.insert(ty, param).is_some() {
                return Err(format!("duplicate parameter: {ty}"));
            }
        }
        plan.register(members, plan.values.keys().copied().collect())?;
        let value = plan.resolve(plan.target.ty)?;
        for b in &members.bindings {
            if !plan.values.contains_key(b.interface.as_str()) {
                return Err(format!("unused interface binding: {}", b.interface));
            }
        }
        let cleanup = if plan.target.cleanup {
            format!(
                ", func() {{
{}}}",
                plan.cleanup()
            )
        } else {
            String::new()
        };
        let err = if plan.target.error { ", nil" } else { "" };
        code.push_str(&format!(
            "
func {name}({}) ({}) {{
{}return {value}{cleanup}{err}
}}
",
            args.join(", "),
            results.join(", "),
            plan.body
        ));
    }
    let mut file = header;
    for (path, alias) in imports.aliases {
        file.push_str(&format!("import {alias} {path:?}\n"));
    }
    Ok(file + &code)
}

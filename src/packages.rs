use crate::cache::Cache;
use crate::parse::{self, Package};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Source {
    pub name: String,
    pub dir: PathBuf,
    pub module: Option<PathBuf>,
    files: Vec<String>,
    imports: Vec<String>,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Index {
    pub root: String,
    pub sources: HashMap<String, Source>,
}

impl Index {
    pub fn list(dir: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        let list = Command::new("go")
            .current_dir(dir)
            .args([
                "list",
                "-tags=wireinject",
                "-deps",
                "-f",
                r#"{{.DepOnly}}	{{.ImportPath}}	{{.Name}}	{{.Dir}}	{{if not .Standard}}{{if .Module}}{{if or .Module.Main (and .Module.Replace (not .Module.Replace.Version))}}{{.Module.GoMod}}{{end}}{{end}}{{end}}	{{join .Imports " "}}{{range .GoFiles}}	{{.}}{{end}}"#,
                ".",
            ])
            .output()?;
        if !list.status.success() {
            return Err(String::from_utf8_lossy(&list.stderr).into_owned().into());
        }
        let mut sources = HashMap::new();
        let mut root = None;
        for line in String::from_utf8(list.stdout)?.lines() {
            let mut fields = line.split('\t');
            let dep = fields.next();
            let path = fields.next().ok_or("missing import path")?;
            if dep == Some("false") {
                root = Some(path.to_owned());
            }
            sources.insert(
                path.to_owned(),
                Source {
                    name: fields.next().ok_or("missing package name")?.into(),
                    dir: fields.next().ok_or("missing directory")?.into(),
                    module: fields.next().filter(|s| !s.is_empty()).map(PathBuf::from),
                    imports: fields
                        .next()
                        .ok_or("missing imports")?
                        .split_whitespace()
                        .map(String::from)
                        .collect(),
                    files: fields.map(String::from).collect(),
                },
            );
        }
        Ok(Self {
            root: root.ok_or("empty package")?,
            sources,
        })
    }

    pub fn load(&self, cache: &mut Cache) -> Result<Package, String> {
        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&tree_sitter_go::LANGUAGE.into())
            .map_err(|e| e.to_string())?;
        let mut pkg = Package::default();
        let mut seen = HashSet::new();
        let mut loaded = HashSet::new();
        let mut pending = vec![String::new()];
        while let Some(symbol) = pending.pop() {
            if !seen.insert(symbol.clone()) {
                continue;
            }
            let path = symbol
                .rsplit_once('.')
                .map_or(self.root.as_str(), |(p, _)| p);
            if loaded.insert(path.to_owned()) {
                let source = self
                    .sources
                    .get(path)
                    .ok_or_else(|| format!("unknown package: {path}"))?;
                let files = source
                    .files
                    .iter()
                    .map(|file| {
                        let src = fs::read_to_string(source.dir.join(file))
                            .map_err(|e| format!("{path}/{file}: {e}"))?;
                        Ok((file, src))
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                let imports = source
                    .imports
                    .iter()
                    .map(|p| (p, self.sources.get(p).map(|s| &s.name)))
                    .collect::<Vec<_>>();
                let key = (&source.dir, path, path == self.root);
                let parsed = cache.package(key, (key, &files, imports), || {
                    let mut part = Package::default();
                    for (file, src) in &files {
                        parse::parse(&mut part, &mut parser, src, self, path, file)
                            .map_err(|e| format!("{path}/{file}: {e}"))?;
                    }
                    Ok(part)
                })?;
                pkg.merge(parsed);
            }
            let mut enqueue = |set: &parse::Members| {
                pending.extend(set.providers.iter().cloned());
                pending.extend(set.structs.iter().map(|s| s.ty.clone()));
                pending.extend(
                    set.projections
                        .iter()
                        .map(|s| s.ty.trim_start_matches('*').to_owned()),
                );
                for value in &set.values {
                    pending.extend(value.interface.iter().cloned());
                    if let Some(name) = value.ty.dependency() {
                        pending.push(name.to_owned());
                    }
                }
                for binding in &set.bindings {
                    pending.push(binding.interface.clone());
                    pending.push(binding.concrete.trim_start_matches('*').to_owned());
                }
            };
            if symbol.is_empty() {
                for injector in &pkg.injectors {
                    enqueue(&injector.set);
                }
                pending.extend(pkg.injectors.iter().map(|i| i.name.clone()));
            } else if let Some(set) = pkg.sets.get(&symbol) {
                enqueue(set.as_ref().map_err(Clone::clone)?);
            } else if let Some(sig) = pkg.funcs.get(&symbol) {
                for ty in sig.args.iter().map(|(_, t)| t).chain(&sig.results) {
                    pending.extend(array_constants(ty));
                }
            } else if let Some(var) = pkg.variables.get(&symbol) {
                if let Some(name) = var.dependency() {
                    pending.push(name.into());
                }
            } else if let Some(info) = pkg.types.get(&symbol) {
                for field in info.fields.iter().flatten().filter(|f| !f.ignored) {
                    pending.extend(array_constants(&field.ty));
                }
                pending.extend(
                    info.embedded
                        .iter()
                        .filter(|t| !t.starts_with('?'))
                        .map(|t| t.trim_start_matches('*').to_owned()),
                );
            }
        }
        cache.report();
        let signatures = pkg
            .funcs
            .values_mut()
            .flat_map(|sig| sig.args.iter_mut().map(|(_, t)| t).chain(&mut sig.results));
        let fields = pkg
            .types
            .values_mut()
            .filter_map(|info| info.fields.as_mut())
            .flatten()
            .map(|f| &mut f.ty);
        for ty in signatures.chain(fields) {
            while let Some(start) = ty.find("[#") {
                let Some((name, _)) = ty[start + 2..].split_once(']') else {
                    break;
                };
                let Some(size) = pkg.lengths.get(name) else {
                    ty.insert(0, '?');
                    break;
                };
                ty.replace_range(start + 1..start + 2 + name.len(), size);
            }
        }
        for field in pkg
            .types
            .values_mut()
            .filter_map(|t| t.fields.as_mut())
            .flatten()
        {
            field.address = format!("*{}", field.ty);
        }
        Ok(pkg)
    }
}

fn array_constants(ty: &str) -> impl Iterator<Item = String> + '_ {
    ty.split("[#")
        .skip(1)
        .filter_map(|part| part.split_once(']').map(|(name, _)| name.to_owned()))
}

pub struct Imports<'a> {
    pub index: &'a Index,
    pub aliases: BTreeMap<String, String>,
    pub names: crate::names::Names,
}

impl Imports<'_> {
    pub fn render(&mut self, symbol: &str) -> Result<String, String> {
        let mut rendered = String::new();
        for part in symbol.split_inclusive(['[', ']', '*']) {
            if part.ends_with(['[', ']', '*']) {
                let (name, delimiter) = part.split_at(part.len() - 1);
                rendered.push_str(&self.render_name(name)?);
                rendered.push_str(delimiter);
            } else {
                rendered.push_str(&self.render_name(part)?);
            }
        }
        Ok(rendered)
    }

    fn render_name(&mut self, symbol: &str) -> Result<String, String> {
        let Some((path, name)) = symbol.rsplit_once('.') else {
            return Ok(symbol.into());
        };
        if !name.starts_with(char::is_uppercase) {
            return Err(format!("unexported symbol: {symbol}"));
        }
        if !self.aliases.contains_key(path) {
            let package = &self.index.sources[path].name;
            let alias = self.names.claim(package);
            self.aliases.insert(path.to_owned(), alias);
        }
        Ok(format!("{}.{name}", self.aliases[path]))
    }
}

use std::collections::HashSet;

use crate::packages::Index;

#[derive(Clone)]
pub struct Names(HashSet<String>);

impl Names {
    pub fn new(reserved: &HashSet<String>) -> Self {
        let mut names = reserved.clone();
        let builtin = "break default func interface select case defer go map struct chan else goto package switch const fallthrough if range type continue for import return bool byte complex64 complex128 error float32 float64 int int8 int16 int32 int64 rune string uint uint8 uint16 uint32 uint64 uintptr any comparable true false iota nil append cap clear close complex copy delete imag len make max min new panic print println real recover";
        names.extend(builtin.split_whitespace().map(str::to_owned));
        Self(names)
    }

    pub fn reserve(&mut self, name: &str) {
        self.0.insert(name.into());
    }

    pub fn claim(&mut self, base: &str) -> String {
        if self.0.insert(base.into()) {
            return base.into();
        }
        let sep = if base.ends_with(|c: char| c.is_ascii_digit()) {
            "_"
        } else {
            ""
        };
        let mut n = 2;
        loop {
            let candidate = format!("{base}{sep}{n}");
            if self.0.insert(candidate.clone()) {
                return candidate;
            }
            n += 1;
        }
    }

    pub fn variable(&mut self, ty: &str, default: &str, index: &Index) -> String {
        let ty = ty.strip_prefix('*').unwrap_or(ty);
        if ty.contains(['[', '*', '(', '{']) {
            return self.claim(default);
        }
        let (path, name) = ty.rsplit_once('.').unwrap_or((&index.root, ty));
        let base = lower_initial(name);
        if self.0.contains(&base) && !is_basic(ty) {
            let mut chars = name.chars();
            let prefix = &index.sources[path].name;
            let alt = lower_initial(&format!(
                "{prefix}{}{}",
                chars.next().unwrap().to_uppercase(),
                chars.as_str()
            ));
            if self.0.insert(alt.clone()) {
                return alt;
            }
        }
        self.claim(&base)
    }
}

pub fn is_basic(ty: &str) -> bool {
    matches!(
        ty,
        "bool"
            | "byte"
            | "complex64"
            | "complex128"
            | "float32"
            | "float64"
            | "int"
            | "int8"
            | "int16"
            | "int32"
            | "int64"
            | "rune"
            | "string"
            | "uint"
            | "uint8"
            | "uint16"
            | "uint32"
            | "uint64"
            | "uintptr"
            | "error"
            | "any"
    )
}

fn lower_initial(name: &str) -> String {
    let mut chars = name.char_indices().peekable();
    let mut result = String::new();
    while let Some((i, ch)) = chars.next() {
        if !ch.is_uppercase()
            || (i > 0 && chars.peek().is_some_and(|(_, next)| next.is_lowercase()))
        {
            result.push_str(&name[i..]);
            break;
        }
        result.extend(ch.to_lowercase());
    }
    result
}

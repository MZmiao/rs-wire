use crate::{
    cache::{self, Cache, digest},
    packages::Index,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, HashMap},
    env, fs,
    hash::{DefaultHasher, Hash, Hasher},
    io,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Serialize, Deserialize)]
struct Graph {
    environment: u64,
    inputs: u64,
    index: Index,
}

struct Environment {
    key: u64,
    configs: BTreeSet<PathBuf>,
}

impl Environment {
    fn read(dir: &Path) -> Option<Self> {
        let output = Command::new("go")
            .current_dir(dir)
            .args([
                "env",
                "-json",
                "GOMOD",
                "GOWORK",
                "GOENV",
                "GOROOT",
                "GOVERSION",
                "GOOS",
                "GOARCH",
                "GOFLAGS",
                "GOEXPERIMENT",
                "GOAMD64",
                "GOARM",
                "GOARM64",
                "GO386",
                "GOMIPS",
                "GOMIPS64",
                "GOPPC64",
                "GORISCV64",
                "GOWASM",
                "CGO_ENABLED",
                "GOMODCACHE",
                "GOPATH",
                "GO111MODULE",
                "GOTOOLCHAIN",
            ])
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let vars: HashMap<String, String> = serde_json::from_slice(&output.stdout).ok()?;
        let module = Path::new(vars.get("GOMOD")?);
        let flags = vars.get("GOFLAGS")?;
        if !module.is_file()
            || flags.contains("-overlay")
            || flags.contains("-modfile")
            || flags.contains("-mod=vendor")
        {
            return None;
        }
        let mut configs = BTreeSet::from([module.to_owned()]);
        if let Some(work) = vars.get("GOWORK").filter(|v| !v.is_empty() && *v != "off") {
            let work = Path::new(work);
            if work.with_file_name("vendor/modules.txt").exists() {
                return None;
            }
            configs.insert(work.to_owned());
            configs.insert(work.with_extension("work.sum"));
            let result = Command::new("go")
                .current_dir(dir)
                .args(["work", "edit", "-json"])
                .output()
                .ok()?;
            let json: serde_json::Value = serde_json::from_slice(&result.stdout).ok()?;
            for entry in json["Use"].as_array()? {
                configs.insert(
                    work.parent()?
                        .join(entry["DiskPath"].as_str()?)
                        .join("go.mod"),
                );
            }
        }
        Some(Self {
            key: digest((dir, output.stdout)),
            configs,
        })
    }
}

fn hash_config(path: &Path, h: &mut DefaultHasher) -> io::Result<()> {
    path.hash(h);
    match fs::read(path) {
        Ok(data) => data.hash(h),
        Err(e) if e.kind() == io::ErrorKind::NotFound => false.hash(h),
        Err(e) => return Err(e),
    }
    Ok(())
}

#[derive(Default)]
struct Scan {
    dirs: HashMap<PathBuf, Fingerprint>,
}

#[derive(Clone, Copy)]
struct Fingerprint {
    graph: u64,
    source: u64,
}

fn fingerprint(index: &Index, env: &Environment, scan: &mut Scan) -> io::Result<Fingerprint> {
    let mut configs = env.configs.clone();
    let mut dirs = BTreeSet::new();
    for source in index.sources.values() {
        if let Some(module) = &source.module {
            configs.insert(module.clone());
            dirs.insert(&source.dir);
            if let Some(root) = module.parent() {
                for parent in source
                    .dir
                    .ancestors()
                    .take_while(|d| d.starts_with(root) && *d != root)
                {
                    configs.insert(parent.join("go.mod"));
                }
            }
        }
    }
    let mut hash = DefaultHasher::new();
    for path in configs {
        hash_config(&path, &mut hash)?;
        if path.ends_with("go.mod") {
            hash_config(&path.with_extension("sum"), &mut hash)?;
            if path.with_file_name("vendor/modules.txt").exists() {
                return Err(io::ErrorKind::Unsupported.into());
            }
        }
    }
    let mut source = DefaultHasher::new();
    for dir in dirs {
        dir.hash(&mut hash);
        let value = match scan.dirs.get(dir) {
            Some(value) => *value,
            None => {
                let value = directory_digest(dir)?;
                scan.dirs.insert(dir.clone(), value);
                value
            }
        };
        value.graph.hash(&mut hash);
        value.source.hash(&mut source);
    }
    Ok(Fingerprint {
        graph: hash.finish(),
        source: source.finish(),
    })
}

fn directory_digest(dir: &Path) -> io::Result<Fingerprint> {
    let mut hash = DefaultHasher::new();
    let mut source = DefaultHasher::new();
    let mut files = Vec::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().is_some_and(|x| x == "go")
            && !path.to_string_lossy().ends_with("_test.go")
        {
            files.push(path);
        }
    }
    files.sort_unstable();
    for file in files {
        let data = fs::read(&file)?;
        let head = metadata_part(&data);
        if file.ends_with("wire_gen.go")
            && head
                .split(|&b| b == b'\n')
                .any(|l| l == b"//go:build !wireinject")
        {
            continue;
        }
        file.hash(&mut hash);
        head.hash(&mut hash);
        data.hash(&mut source);
    }
    Ok(Fingerprint {
        graph: hash.finish(),
        source: source.finish(),
    })
}

// 只在确认遇到顶层声明时截断。非标准排版保守地多比较源码。
fn metadata_part(data: &[u8]) -> &[u8] {
    let mut offset = 0;
    let mut package = false;
    for line in data.split_inclusive(|&b| b == b'\n') {
        if line.windows(2).any(|w| w == b"/*") || line.contains(&b'`') {
            return data;
        }
        if line.starts_with(b"package ") {
            package = true;
        }
        if package
            && ["func ", "type ", "var ", "const "]
                .iter()
                .any(|s| line.starts_with(s.as_bytes()))
        {
            return &data[..offset];
        }
        offset += line.len();
    }
    data
}

pub struct Loaded {
    pub index: Index,
    pub result_key: Option<u64>,
}

impl Loaded {
    fn new(index: Index, env: &Environment, inputs: Fingerprint) -> Self {
        let key = digest((env.key, inputs.graph, inputs.source));
        Self {
            index,
            result_key: Some(key),
        }
    }
}

fn cached(slot: &Path, env: &Environment, scan: &mut Scan) -> Option<Loaded> {
    let snapshot: Graph = serde_json::from_slice(&fs::read(slot).ok()?).ok()?;
    if snapshot.environment != env.key {
        return None;
    }
    let inputs = fingerprint(&snapshot.index, env, scan).ok()?;
    if inputs.graph != snapshot.inputs {
        return None;
    }
    Some(Loaded::new(snapshot.index, env, inputs))
}

pub fn load(dir: &Path, cache: &Cache) -> Result<Loaded, Box<dyn std::error::Error>> {
    let key = dir.canonicalize()?;
    let Some((slot, env)) = cache
        .metadata_path(&key)
        .and_then(|p| Some((p, Environment::read(dir)?)))
    else {
        return Ok(Loaded {
            index: Index::list(dir)?,
            result_key: None,
        });
    };
    // 包图失效后只扫描新加入的目录，复用本轮已有的目录指纹。
    let mut scan = Scan::default();
    let cached = cached(&slot, &env, &mut scan);
    if env::var_os("RS_WIRE_CACHE_STATS").is_some_and(|v| v == "1") {
        eprintln!(
            "rs-wire: metadata {}",
            if cached.is_some() { "hit" } else { "miss" }
        );
    }
    if let Some(loaded) = cached {
        return Ok(loaded);
    }
    let index = Index::list(dir)?;
    if let Ok(inputs) = fingerprint(&index, &env, &mut scan) {
        let graph = Graph {
            environment: env.key,
            inputs: inputs.graph,
            index,
        };
        cache::store(&slot, &graph);
        return Ok(Loaded::new(graph.index, &env, inputs));
    }
    Ok(Loaded {
        index,
        result_key: None,
    })
}

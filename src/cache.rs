use crate::parse::Package;
use std::{
    env, fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
};

pub fn digest(data: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    data.hash(&mut h);
    h.finish()
}

fn directory() -> Option<PathBuf> {
    if let Some(dir) = env::var_os("RS_WIRE_CACHE_DIR") {
        return (!dir.is_empty() && dir != "off").then(|| PathBuf::from(dir));
    }
    let base = if cfg!(windows) {
        PathBuf::from(env::var_os("LOCALAPPDATA")?)
    } else if cfg!(target_os = "macos") {
        PathBuf::from(env::var_os("HOME")?).join("Library/Caches")
    } else if let Some(base) = env::var_os("XDG_CACHE_HOME") {
        PathBuf::from(base)
    } else {
        PathBuf::from(env::var_os("HOME")?).join(".cache")
    };
    Some(base.join("rs-wire/index"))
}

pub struct Cache {
    dir: Option<PathBuf>,
    hits: usize,
    misses: usize,
}

impl Cache {
    pub fn new() -> Self {
        let dir = directory().and_then(|dir| {
            let binary = fs::read(env::current_exe().ok()?).ok()?;
            let dir = dir.join(format!("{:016x}", digest(binary)));
            fs::create_dir_all(&dir).ok()?;
            Some(dir)
        });
        Self {
            dir,
            hits: 0,
            misses: 0,
        }
    }

    pub fn metadata_path(&self, dir: &Path) -> Option<PathBuf> {
        if env::var_os("RS_WIRE_L2").is_some_and(|v| v == "off") {
            return None;
        }
        Some(
            self.dir
                .as_ref()?
                .join(format!("graph-{:016x}.json", digest(dir))),
        )
    }

    pub fn result(&self, dir: &Path, inputs: u64, header: &str) -> Option<ResultEntry> {
        if env::var_os("RS_WIRE_L3").is_some_and(|v| v == "off") {
            return None;
        }
        let dir = dir.canonicalize().ok()?;
        let slot = self
            .dir
            .as_ref()?
            .join(format!("result-{:016x}.json", digest(dir)));
        let fmt = env::split_paths(&env::var_os("PATH")?)
            .map(|p| p.join(format!("gofmt{}", env::consts::EXE_SUFFIX)))
            .find(|p| p.is_file())?;
        let meta = fmt.metadata().ok()?;
        let key = digest((
            inputs,
            header,
            fmt.canonicalize().ok()?,
            meta.len(),
            meta.modified().ok()?,
        ));
        Some(ResultEntry { slot, key })
    }

    pub fn package(
        &mut self,
        key: impl Hash,
        inputs: impl Hash,
        parse: impl FnOnce() -> Result<Package, String>,
    ) -> Result<Package, String> {
        let Some(dir) = &self.dir else {
            self.misses += 1;
            return parse();
        };
        let slot = dir.join(format!("{:016x}.json", digest(key)));
        let fingerprint = digest(inputs);
        if let Some(pkg) = read(&slot, fingerprint) {
            self.hits += 1;
            return Ok(pkg);
        }
        self.misses += 1;
        let pkg = parse()?;
        // 每个包保留一份快照，缓存写入失败不影响生成。
        store(&slot, &(fingerprint, &pkg));
        Ok(pkg)
    }

    pub fn report(&self) {
        if env::var_os("RS_WIRE_CACHE_STATS").is_some_and(|v| v == "1") {
            eprintln!("rs-wire: cache hits={} misses={}", self.hits, self.misses);
        }
    }
}

pub fn store(slot: &Path, value: &impl serde::Serialize) {
    if let Ok(data) = serde_json::to_vec(value) {
        let temp = slot.with_extension(format!("{}.tmp", std::process::id()));
        if fs::write(&temp, data)
            .and_then(|_| fs::rename(&temp, slot))
            .is_err()
        {
            let _ = fs::remove_file(temp);
        }
    }
}

fn read(path: &Path, fingerprint: u64) -> Option<Package> {
    let data = fs::read(path).ok()?;
    let (saved, pkg): (u64, Package) = serde_json::from_slice(&data).ok()?;
    (saved == fingerprint).then_some(pkg)
}

// 只存成功发布的格式化结果。校验内容，避免损坏的缓存覆盖已有文件。
pub struct ResultEntry {
    slot: PathBuf,
    key: u64,
}

impl ResultEntry {
    pub fn read(&self) -> Option<Vec<u8>> {
        let result = fs::read(&self.slot).ok().and_then(|data| {
            let (key, checksum, code): (u64, u64, String) = serde_json::from_slice(&data).ok()?;
            (key == self.key && digest(code.as_bytes()) == checksum).then(|| code.into_bytes())
        });
        if env::var_os("RS_WIRE_CACHE_STATS").is_some_and(|v| v == "1") {
            eprintln!(
                "rs-wire: result {}",
                if result.is_some() { "hit" } else { "miss" }
            );
        }
        result
    }

    pub fn store(&self, bytes: &[u8]) {
        if let Ok(code) = std::str::from_utf8(bytes) {
            store(&self.slot, &(self.key, digest(bytes), code));
        }
    }
}

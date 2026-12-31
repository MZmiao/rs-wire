mod cache;
mod generate;
mod metadata;
mod names;
mod packages;
mod parse;

use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
};

const USAGE: &str = "rs-wire [gen] [-header_file path] [package-pattern ...]";

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let argv: Vec<_> = env::args().skip(1).collect();
    let args = match argv.as_slice() {
        [cmd, rest @ ..] if cmd == "gen" => rest,
        other => other,
    };
    let (header, args) = match args {
        [flag, path, rest @ ..] if flag == "-header_file" || flag == "--header-file" => {
            (fs::read_to_string(path)?, rest)
        }
        [flag, rest @ ..] if flag.starts_with("-header_file=") => {
            (fs::read_to_string(&flag[13..])?, rest)
        }
        other => (String::new(), other),
    };
    match args {
        [arg] if arg == "--version" => {
            println!("rs-wire {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        [arg] if arg == "--help" || arg == "-h" => {
            println!("{USAGE}");
            return Ok(());
        }
        _ if args.iter().any(|a| a.starts_with('-')) => {
            return Err(format!("usage: {USAGE}").into());
        }
        _ => {}
    }
    let mut cache = cache::Cache::new();
    let dirs = match args {
        [] => vec![PathBuf::from(".")],
        [arg] if !arg.contains("...") && Path::new(arg).is_dir() => vec![PathBuf::from(arg)],
        _ => package_dirs(args)?,
    };
    let mut failed = false;
    for dir in dirs {
        if let Err(err) = generate_package(&dir, &header, &mut cache) {
            eprintln!("rs-wire: {}: {err}", dir.display());
            failed = true;
        }
    }
    if failed {
        return Err("at least one generate failure".into());
    }
    Ok(())
}

fn package_dirs(patterns: &[String]) -> Result<Vec<PathBuf>, Box<dyn std::error::Error>> {
    // 由 Go 根据工作区和构建约束展开模式并去重，避免扫描未参与构建的文件。
    const FORMAT: &str = r#"{{range .Imports}}{{if eq . "github.com/google/wire"}}{{$.Dir}}{{range $.GoFiles}}	{{.}}{{end}}{{end}}{{end}}"#;
    let list = Command::new("go")
        .args(["list", "-tags=wireinject", "-f", FORMAT])
        .args(patterns)
        .output()?;
    if !list.status.success() {
        return Err(String::from_utf8_lossy(&list.stderr).into_owned().into());
    }
    let mut dirs = Vec::new();
    for line in String::from_utf8(list.stdout)?
        .lines()
        .filter(|line| !line.is_empty())
    {
        let mut fields = line.split('\t');
        let dir = PathBuf::from(fields.next().unwrap());
        for file in fields {
            let src = fs::read_to_string(dir.join(file))?;
            if src.contains("github.com/google/wire") && src.contains("Build") {
                dirs.push(dir);
                break;
            }
        }
    }
    Ok(dirs)
}

fn generate_package(
    dir: &Path,
    header: &str,
    cache: &mut cache::Cache,
) -> Result<(), Box<dyn std::error::Error>> {
    let metadata::Loaded { index, result_key } = metadata::load(dir, cache)?;
    let path = dir.join("wire_gen.go");
    let result = result_key.and_then(|key| cache.result(dir, key, header));
    if let Some(entry) = &result {
        if let Some(bytes) = entry.read() {
            return publish(&path, &bytes);
        }
    }
    let pkg = index.load(cache)?;
    if pkg.injectors.is_empty() {
        return Ok(());
    }
    let code = header.to_owned() + &generate::generate(&pkg, &index)?;
    let mut fmt = Command::new("gofmt")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    fmt.stdin.take().unwrap().write_all(code.as_bytes())?;
    let formatted = fmt.wait_with_output()?;
    if !formatted.status.success() {
        return Err("gofmt failed".into());
    }
    publish(&path, &formatted.stdout)?;
    if let Some(entry) = result {
        entry.store(&formatted.stdout);
    }
    Ok(())
}

fn publish(path: &Path, bytes: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
    if fs::read(path).is_ok_and(|data| data == bytes) {
        eprintln!("rs-wire: unchanged {}", path.display());
        return Ok(());
    }
    fs::write(path, bytes)?;
    eprintln!("rs-wire: wrote {}", path.display());
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("rs-wire: {e}");
            ExitCode::FAILURE
        }
    }
}

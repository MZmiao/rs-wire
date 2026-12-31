mod generate;
mod names;
mod packages;
mod parse;

use std::{
    env, fs,
    io::Write,
    path::Path,
    process::{Command, ExitCode, Stdio},
};

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let argv: Vec<_> = env::args().skip(1).collect();
    let (header, args) = match argv.as_slice() {
        [flag, path, rest @ ..] if flag == "-header_file" || flag == "--header-file" => {
            (fs::read_to_string(path)?, rest)
        }
        [flag, rest @ ..] if flag.starts_with("-header_file=") => {
            (fs::read_to_string(&flag[13..])?, rest)
        }
        other => (String::new(), other),
    };
    let dir = match args {
        [] => ".",
        [arg] if arg == "--version" => {
            println!("rs-wire {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        [arg] if arg == "--help" => {
            println!("rs-wire [-header_file path] [package-directory]");
            return Ok(());
        }
        [arg] if !arg.starts_with('-') => arg,
        _ => return Err("usage: rs-wire [-header_file path] [package-directory]".into()),
    };
    let dir = Path::new(dir);
    let index = packages::Index::list(dir)?;
    let pkg = index.load()?;
    if pkg.injectors.is_empty() {
        return Ok(());
    }
    let code = header + &generate::generate(&pkg, &index)?;
    let mut fmt = Command::new("gofmt")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    fmt.stdin.take().unwrap().write_all(code.as_bytes())?;
    let formatted = fmt.wait_with_output()?;
    if !formatted.status.success() {
        return Err("gofmt failed".into());
    }
    let path = dir.join("wire_gen.go");
    fs::write(&path, formatted.stdout)?;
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

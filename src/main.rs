mod generate;
mod packages;
mod parse;

use std::{
    env, fs,
    io::Write,
    path::Path,
    process::{Command, ExitCode, Stdio},
};

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    let dir = match args.as_slice() {
        [] => ".",
        [arg] if arg == "--version" => {
            println!("rs-wire {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        [arg] if arg == "--help" => {
            println!("rs-wire [package-directory]");
            return Ok(());
        }
        [arg] if !arg.starts_with('-') => arg,
        _ => return Err("usage: rs-wire [package-directory]".into()),
    };
    let dir = Path::new(dir);
    let index = packages::Index::list(dir)?;
    let pkg = index.load()?;
    let code = generate::generate(&pkg, &index)?;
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

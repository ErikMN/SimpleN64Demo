mod elf;
mod output;
mod rom;
mod spec;

use std::ffi::{OsStr, OsString};
use std::process::{Command, ExitCode};

const STARTUP: &str = include_str!("startup.s");

const USAGE: &str = "Usage: n64rom <inspect-spec|emit-linker-script|emit-raw> <spec> [-I <dir> ...]\n       n64rom emit-startup\n       n64rom build -r <rom> -e <elf> [-s <megabits>] [-o] <spec> [-I <dir> ...]\n       n64rom fix-header <rom> ...";

fn main() -> ExitCode {
    let mut args = std::env::args_os();
    let executable = args.next().unwrap_or_default();
    let name = std::path::Path::new(&executable).file_name();
    let args: Vec<_> = args.collect();
    let result = match name.and_then(OsStr::to_str) {
        Some("mild") => rom::build(&args, true),
        Some("makemask") => rom::fix_headers(&args),
        _ => run(args),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("n64rom: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Vec<OsString>) -> Result<(), String> {
    if args.is_empty()
        || args == ["--help"]
        || args.get(1).is_some_and(|arg| arg == "--help") && args.len() == 2
    {
        println!("{USAGE}");
        return Ok(());
    }

    if let Some((command, options)) = args.split_first()
        && command == "build"
    {
        return rom::build(options, false);
    }

    if let Some((command, options)) = args.split_first()
        && command == "fix-header"
    {
        return rom::fix_headers(options);
    }

    if args == ["emit-startup"] {
        print!("{STARTUP}");
        return Ok(());
    }

    let [subcommand, path, options @ ..] = args.as_slice() else {
        return Err(USAGE.into());
    };
    if !matches!(
        subcommand.to_str(),
        Some("inspect-spec" | "emit-linker-script" | "emit-raw")
    ) || path.is_empty()
        || path.as_encoded_bytes().starts_with(b"-")
    {
        return Err(USAGE.into());
    }

    let mut cpp = spec_preprocessor();
    let mut options = options.iter();
    while let Some(option) = options.next() {
        if matches!(option.to_str(), Some("-I" | "-D" | "-U")) {
            let dir = options
                .next()
                .filter(|dir| !dir.is_empty() && !dir.as_encoded_bytes().starts_with(b"-"))
                .ok_or_else(|| format!("{option:?} needs a value"))?;
            cpp.arg(option).arg(dir);
        } else if [b"-I", b"-D", b"-U"]
            .iter()
            .any(|prefix| option.as_encoded_bytes().starts_with(*prefix))
        {
            cpp.arg(option);
        } else {
            return Err(format!("unknown option: {}", option.to_string_lossy()));
        }
    }

    let label = path.to_string_lossy();
    let source = preprocess(cpp, path)?;
    let spec = spec::parse(&source).map_err(|error| format!("{label}: {error}"))?;
    if subcommand == "inspect-spec" {
        print!("{spec}");
    } else {
        let root = std::env::var("ROOT").ok();
        let layout = spec::linker::emit(&spec, root.as_deref())
            .map_err(|error| format!("{label}: {error}"))?;
        if subcommand == "emit-raw" {
            print!("{}", layout.raw_assembly);
        } else {
            print!("{}", layout.script);
        }
    }
    Ok(())
}

fn spec_preprocessor() -> Command {
    Command::new(std::env::var_os("N64ROM_CPP").unwrap_or_else(|| "mips64-elf-cpp".into()))
}

fn preprocess(mut cpp: Command, path: &OsStr) -> Result<String, String> {
    cpp.args(["-P", "-U_LANGUAGE_C", "-D_LANGUAGE_MAKEROM"]);
    let label = path.to_string_lossy();
    let program = cpp.get_program().to_string_lossy().into_owned();
    let output = cpp
        .arg(path)
        .output()
        .map_err(|error| format!("could not run {program}: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "{program} failed ({})\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim_end()
        ));
    }
    if !output.stderr.is_empty() {
        eprint!("{}", String::from_utf8_lossy(&output.stderr));
    }

    String::from_utf8(output.stdout)
        .map_err(|error| format!("{label}: cpp output is not UTF-8: {error}"))
}

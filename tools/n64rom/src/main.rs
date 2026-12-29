// n64rom builds Nintendo 64 ROMs without the original SDK's mild and makemask tools.
// It reads a spec file to learn which compiled objects and assets to include and where
// to place them in ROM and RAM. It generates startup code and a linker script, runs
// the MIPS tools, and produces a ROM with checksums and a linked ELF for debugging.
//
// This file handles the command line. The same executable can be called as n64rom,
// mild, or makemask so existing SDK Makefiles can keep their familiar commands.

mod elf;
mod help;
mod output;
mod rom;
mod scratch;
mod spec;

use std::ffi::{OsStr, OsString};
use std::process::{Command, ExitCode};

const STARTUP: &str = include_str!("startup.s");

fn main() -> ExitCode {
    let mut args = std::env::args_os();
    let executable = args.next().unwrap_or_default();
    let name = std::path::Path::new(&executable).file_name();
    let args: Vec<_> = args.collect();
    let name = match name.and_then(OsStr::to_str) {
        Some("mild.exe") => Some("mild"),
        Some("makemask.exe") => Some("makemask"),
        name => name,
    };
    if help::requested(&args) || (args.is_empty() && name != Some("makemask")) {
        help::overview(name);
        return ExitCode::SUCCESS;
    }
    let result = match name {
        Some("mild") => rom::build(&args, true),
        Some("makemask") => rom::fix_headers(&args, true),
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
    let Some((command, options)) = args.split_first() else {
        return Err("expected a command. See 'n64rom --help'".into());
    };
    if help::requested(options) {
        return help::command(command);
    }

    match command.to_str() {
        Some("build") => return rom::build(options, false),
        Some("fix-header") => return rom::fix_headers(options, false),
        Some("emit-startup") => {
            if !options.is_empty() {
                return Err(
                    "emit-startup takes no arguments. See 'n64rom emit-startup --help'".into(),
                );
            }
            print!("{STARTUP}");
            return Ok(());
        }
        Some("inspect-spec" | "emit-linker-script" | "emit-raw") => {}
        _ => return Err(help::unknown_command(command)),
    }

    let Some((path, options)) = options
        .split_first()
        .filter(|(path, _)| !path.is_empty() && !path.as_encoded_bytes().starts_with(b"-"))
    else {
        return Err(format!(
            "expected a spec file. See 'n64rom {} --help'",
            command.to_string_lossy()
        ));
    };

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
    let spec = spec::parse(&source, &label)?;
    if command == "inspect-spec" {
        print!("{spec}");
    } else {
        let root = std::env::var("ROOT").ok();
        let layout = spec::linker::emit(&spec, root.as_deref())?;
        if command == "emit-raw" {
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
    cpp.args(["-U_LANGUAGE_C", "-D_LANGUAGE_MAKEROM"]);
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

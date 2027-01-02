// Defines the command-line help for n64rom and its two legacy names.
// Shows what each command needs, what it writes, and how to run it.

use std::ffi::{OsStr, OsString};

const OVERVIEW: &str = "\
Build Nintendo 64 ROMs from compiled objects and a spec file.

Usage: n64rom <command> [arguments]

Commands:
  build               Build a ROM and a linked ELF for debugging
  inspect-spec        List segments and waves in source order
  emit-linker-script  Print a GNU ld script
  emit-raw            Print assembly that includes RAW assets
  emit-startup        Print MIPS startup assembly
  fix-header          Update the checksums in an existing ROM

Example: n64rom build -r demo.n64 -e demo.out spec

Use 'n64rom <command> --help' for options and examples.
Legacy Makefiles can invoke this binary as 'mild' or 'makemask'.";

const CPP_OPTIONS: &str = "\
\x20 -I <dir>            Search this directory for spec includes
  -D <name[=value]>   Define a preprocessor macro
  -U <name>           Undefine a preprocessor macro";

pub fn requested(args: &[OsString]) -> bool {
    matches!(args, [flag] if flag == "-h" || flag == "--help")
}

pub fn overview(name: Option<&str>) {
    match name {
        Some("mild") => build(true),
        Some("makemask") => fix_header("makemask"),
        _ => println!("{OVERVIEW}"),
    }
}

pub fn command(name: &OsStr) -> Result<(), String> {
    match name.to_str() {
        Some("build") => build(false),
        Some("fix-header") => fix_header("n64rom fix-header"),
        Some("emit-startup") => println!(
            "Usage: n64rom emit-startup\n\nPrint the MIPS startup assembly to standard output.\n\n\
             Example: n64rom emit-startup > startup.s"
        ),
        Some("inspect-spec") => spec(
            "inspect-spec",
            "Show the preprocessed spec in source order without checking the final layout.\n\
             Use 'n64rom build -m' to print the linker map.",
            "",
        ),
        Some("emit-linker-script") => spec(
            "emit-linker-script",
            "Print a GNU ld script for a single-wave spec.",
            " > build.ld",
        ),
        Some("emit-raw") => spec(
            "emit-raw",
            "Print the assembly that includes RAW assets from a single-wave spec.",
            " > raw.s",
        ),
        _ => return Err(unknown_command(name)),
    }
    Ok(())
}

pub fn unknown_command(name: &OsStr) -> String {
    format!("unknown command {name:?}. See 'n64rom --help'")
}

fn build(legacy: bool) {
    let (name, outputs, rom, elf, overlap) = if legacy {
        (
            "mild",
            "[-r <rom>] [-e <elf>]",
            " (default: rom)",
            " (default: <first wave>.out)",
            "warns",
        )
    } else {
        (
            "n64rom build",
            "-r <rom> -e <elf>",
            " (required)",
            " (required)",
            "fails",
        )
    };
    let mode_options = if legacy {
        concat!(
            "  -E                  Stop on unresolved symbols (already the default)\n",
            "  -o                  Accepted for compatibility, has no effect\n",
            "  -w                  Suppress RAM overlap warnings\n",
            "\n-r, -e, and -s also accept attached values, such as -s9.\n",
        )
    } else {
        "  -o                  Allow intentional RAM overlap without warnings\n"
    };
    println!(
        "Usage: {name} {outputs} [options] <spec>\n\n\
         Build a ROM and a linked ELF from a spec and its compiled objects.\n\
         Run from the demo directory with the MIPS toolchain on PATH.\n\n\
         Options:\n\
         \x20 -r <rom>            Write the ROM to this path{rom}\n\
         \x20 -e <elf>            Write the linked ELF to this path{elf}\n\
         \x20 -s <megabits>       Pad the ROM to at least this size\n\
         \x20 -m                  Print the linker map\n\
         {CPP_OPTIONS}\n{mode_options}\n\
         With overlapping RAM addresses, the build {overlap} by default.\n\
         A multi-wave spec writes one ELF per wave beside the -e file.\n\
         The -e file contains the first wave's ELF.\n\
         A separate checksum step is not needed.\n\n\
         Example: {name} -r demo.n64 -e demo.out spec"
    );
}

fn spec(name: &str, description: &str, redirect: &str) {
    println!(
        "Usage: n64rom {name} <spec> [options]\n\n{description}\n\n\
         Spec preprocessor options:\n{CPP_OPTIONS}\n\nExample: n64rom {name} spec{redirect}"
    );
}

fn fix_header(name: &str) {
    let behavior = if name == "makemask" {
        "Accepts the installed boot.6102 or replaces stock MILD 1.01 boot code with it.\n\
         Pads short ROMs to 0x101008 bytes with 0xff before computing checksums."
    } else {
        "Requires at least 0x101000 bytes and boot code matching the installed boot.6102.\n\
         Leaves the boot code and file size unchanged."
    };
    println!(
        "Usage: {name} <rom>...\n\n\
         Update the checksums in a big-endian ROM in place.\n\
         {behavior}\n\
         ROMs built with n64rom already have these checksums.\n\n\
         Example: {name} demo.n64"
    );
}

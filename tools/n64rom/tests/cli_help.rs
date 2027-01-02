#![cfg(unix)]

// Checks the help text and errors through the actual command-line executable.
// Also runs it under the mild and makemask names to check their options and defaults.

use std::os::unix::process::CommandExt;
use std::process::Command;

fn run(name: &str, args: &[&str]) -> (bool, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_n64rom"))
        .arg0(name)
        .args(args)
        .output()
        .unwrap();
    (
        output.status.success(),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

fn help(name: &str, args: &[&str]) -> String {
    let (ok, stdout, stderr) = run(name, args);
    assert!(ok, "{name} {args:?}: {stderr}");
    assert!(stderr.is_empty());
    stdout
}

#[test]
fn overview_lists_the_commands_and_points_to_more_help() {
    let stdout = help("n64rom", &["--help"]);
    for command in [
        "build",
        "inspect-spec",
        "emit-linker-script",
        "emit-raw",
        "emit-startup",
        "fix-header",
    ] {
        assert!(stdout.contains(command));
        let detail = help("n64rom", &[command, "--help"]);
        assert!(detail.starts_with(&format!("Usage: n64rom {command}")));
        assert!(detail.contains("Example:"));
        assert_eq!(detail, help("n64rom", &[command, "-h"]));
    }
    assert!(stdout.contains("n64rom <command> --help"));
    assert_eq!(stdout, help("n64rom", &["-h"]));
    assert_eq!(stdout, help("n64rom", &[]));
}

#[test]
fn build_help_shows_real_options_and_legacy_defaults() {
    let native = help("n64rom", &["build", "--help"]);
    let legacy = help("mild", &["--help"]);
    for option in ["-r", "-e", "-s", "-m", "-o", "-I", "-D", "-U"] {
        assert!(native.contains(option));
        assert!(legacy.contains(option));
    }
    assert!(native.contains("one ELF per wave beside the -e file"));
    assert!(native.contains("fails by default"));
    assert!(legacy.contains("warns by default"));
    assert!(legacy.contains("default: rom)"));
    assert!(legacy.contains("default: <first wave>.out)"));
    assert_eq!(legacy, help("mild", &["-h"]));
    assert_eq!(legacy, help("mild.exe", &["--help"]));
    assert!(legacy.contains("-s9"));
    assert!(legacy.contains("Stop on unresolved symbols"));
}

#[test]
fn mild_fails_when_the_spec_argument_is_missing() {
    for name in ["mild", "mild.exe"] {
        let (ok, stdout, stderr) = run(name, &[]);
        assert!(!ok);
        assert!(stdout.is_empty());
        assert!(stderr.contains("build needs a spec file"));
    }
}

#[test]
fn checksum_help_describes_in_place_changes() {
    for stdout in [
        help("n64rom", &["fix-header", "--help"]),
        help("makemask", &["-h"]),
    ] {
        assert!(stdout.contains("in place"));
        assert!(stdout.contains("big-endian"));
        assert!(stdout.contains("boot.6102"));
    }
    assert!(!run("makemask", &[]).0);
    assert!(help("makemask.exe", &["--help"]).contains("MILD 1.01"));
    assert!(help("n64rom", &["fix-header", "--help"]).contains("file size unchanged"));
}

#[test]
fn help_does_not_hide_a_misspelled_command() {
    for args in [&["buid"][..], &["buid", "--help"]] {
        let (ok, stdout, stderr) = run("n64rom", args);
        assert!(!ok);
        assert!(stdout.is_empty());
        assert!(stderr.contains("unknown command"));
        assert!(stderr.contains("buid"));
    }
}

#[test]
fn missing_spec_points_to_the_right_command_help() {
    for command in ["inspect-spec", "emit-linker-script", "emit-raw"] {
        let (ok, stdout, stderr) = run("n64rom", &[command]);
        assert!(!ok);
        assert!(stdout.is_empty());
        assert!(stderr.contains("expected a spec file"));
        assert!(stderr.contains(&format!("n64rom {command} --help")));
    }
}

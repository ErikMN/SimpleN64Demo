// Checks spec parsing and linker script output through the command line.
// Uses the host preprocessor to test macros, placement rules, and source locations without the SDK.

use std::path::Path;
use std::process::{Command, Output};

fn inspect(spec: &str, options: &[&str]) -> Output {
    run("inspect-spec", spec, options)
}

fn run(command: &str, spec: &str, options: &[&str]) -> Output {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    Command::new(env!("CARGO_BIN_EXE_n64rom"))
        .current_dir(fixtures)
        .env("N64ROM_CPP", "cpp")
        .args([command, spec])
        .args(options)
        .output()
        .unwrap()
}

#[test]
fn expands_macros_and_preserves_wave_order() {
    let result = inspect("demo.spec", &["-I", "headers"]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        String::from_utf8(result.stdout).unwrap(),
        concat!(
            "segment data\n  number: 2\n  include: $(ROOT)/data file.o\n\n",
            "segment main\n  flags: BOOT OBJECT\n  address: 0x80000400\n",
            "  entry: start\n  stack: mainStack + 0x1000\n  include: main.o\n\n",
            "wave demo\n  include: main\n  include: data\n",
        ),
    );
}

#[test]
fn reports_missing_header_without_printing_partial_spec() {
    let result = inspect("demo.spec", &[]);
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
    assert!(String::from_utf8_lossy(&result.stderr).contains("layout.h"));
}

#[test]
fn emits_linker_script_in_wave_order() {
    let result = run("emit-linker-script", "link.spec", &[]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let script = String::from_utf8(result.stdout).unwrap();
    let code = script.find(".n64.code 0x80002500 : AT(_rom)").unwrap();
    let data = script.find(".n64.data 0x02000000 : AT(_rom)").unwrap();
    assert!(code < data);
    assert!(script.contains("_BootBssStart = _codeSegmentBssStart;"));
    assert!(script.contains("_BootBssEnd = _codeSegmentBssEnd;"));
    assert!(script.contains("_BootStack = stack + 0x1000;"));
    assert!(script.contains("_RomStart = _codeSegmentRomStart;"));
    assert!(script.contains("_RomSize = _RomEnd;"));
    assert!(script.contains("_codeSegmentRomEnd <= LOADADDR(.startup) + 1048576"));
    assert!(
        script.contains("_BootEntry >= _codeSegmentTextStart && _BootEntry < _codeSegmentTextEnd")
    );
    assert!(script.contains("(_BootEntry & 3) == 0"));
    assert!(script.contains("(_BootStack & 7) == 0"));
    assert!(script.contains("_rom = LOADADDR(.startup) + (0x80002500 - ADDR(.startup));"));
    assert!(script.contains("_rom += SIZEOF(.n64.data);"));
    assert!(script.contains(".n64.data.bss ADDR(.n64.data) + SIZEOF(.n64.data) (NOLOAD)"));
    assert!(!script.contains("_rom += SIZEOF(.n64.data.bss)"));
    assert!(script.contains("\"assets/data file.o\"(.data .data.*)"));
}

#[test]
fn refuses_a_wave_without_a_boot_segment() {
    let result = run(
        "emit-linker-script",
        "no-boot-first.spec",
        &["-I", "headers"],
    );
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
    assert!(String::from_utf8_lossy(&result.stderr).contains("wave needs a BOOT segment"));
}

#[test]
fn emits_startup_without_a_spec() {
    let output = Command::new(env!("CARGO_BIN_EXE_n64rom"))
        .arg("emit-startup")
        .output()
        .unwrap();
    assert!(output.status.success());
    let source = String::from_utf8(output.stdout).unwrap();
    assert!(source.contains("_start:"));
    for symbol in ["_BootBssStart", "_BootBssEnd", "_BootStack", "_BootEntry"] {
        assert!(source.contains(&format!("%hi({symbol})")));
        assert!(source.contains(&format!("%lo({symbol})")));
    }
}

#[test]
fn emit_startup_rejects_a_spec_argument() {
    let output = run("emit-startup", "link.spec", &[]);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
}

#[test]
fn emits_after_alignment_and_size_limit() {
    let output = run("emit-linker-script", "placement.spec", &[]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let script = String::from_utf8(output.stdout).unwrap();
    assert!(script.contains(".n64.data ALIGN(_codeSegmentEnd, 64) : AT(_rom)"));
    assert!(script.contains("_rom = ALIGN(_rom, 64);"));
    assert!(script.contains("_dataSegmentEnd - _dataSegmentStart <= 512"));
}

#[test]
fn accepts_single_token_names_and_paths_from_macros() {
    let output = inspect(
        "macro-names.spec",
        &["-D", "OBJECT=main.o", "-DNAME=demo.out"],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let spec = String::from_utf8(output.stdout).unwrap();
    assert!(spec.contains("include: main.o"));
    assert!(spec.contains("wave demo.out"));
}

#[test]
fn rejects_standalone_object_collisions_without_printing_output() {
    for (spec, conflict) in [
        (
            "startup-object-collision.spec",
            "generated startup object startup.o",
        ),
        ("raw-object-collision.spec", "generated RAW object raw.o"),
    ] {
        for command in ["emit-linker-script", "emit-raw"] {
            let result = run(command, spec, &[]);
            assert!(!result.status.success(), "{command} {spec}");
            assert!(result.stdout.is_empty());
            let error = String::from_utf8_lossy(&result.stderr);
            assert!(error.contains(conflict), "{error}");
        }
    }
}

#[test]
fn syntax_error_points_back_to_the_spec_after_an_include() {
    let output = inspect("bad-directive.spec", &[]);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&output.stderr).trim(),
        r#"n64rom: bad-directive.spec:9: segment "code": unknown directive "aliggn""#
    );
}

#[test]
fn layout_error_names_the_directive_in_the_included_file() {
    for command in ["emit-linker-script", "build"] {
        let options: &[&str] = if command == "build" {
            &["-r", "never-created.n64", "-e", "never-created.elf"]
        } else {
            &[]
        };
        let output = run(command, "bad included placement.spec", options);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert_eq!(
            String::from_utf8_lossy(&output.stderr).trim(),
            r#"n64rom: headers/bad placement.h:6: segment "stage01": after refers to unknown segment "cod""#
        );
    }
}

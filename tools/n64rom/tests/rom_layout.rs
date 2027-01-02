// Builds small ROMs with the MIPS tools and checks the actual ELF and ROM bytes.
// Also tests early build errors that should be caught without running the cross-toolchain.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

const SPEC: &str = r#"
beginseg name "boot" flags BOOT OBJECT entry boot stack 0x80020000 include "boot.o" endseg
beginseg name "repeat" flags RAW include "shared data.bin" endseg
beginseg name "object" flags OBJECT address 0x80010000 include "data.o" endseg
beginseg name "asset" flags RAW align 64 maxsize 5 include "shared data.bin" include "tail.bin" endseg
beginwave name "demo" include "asset" include "object" include "boot" include "repeat" endwave
"#;

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("n64rom-raw-{}-{nonce}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn write(&self, name: &str, data: impl AsRef<[u8]>) {
        fs::write(self.0.join(name), data).unwrap();
    }

    fn run(&self, program: &str, args: &[&str]) -> Output {
        Command::new(program)
            .current_dir(&self.0)
            .env("N64ROM_IPL3", self.0.join("fixture.ipl3"))
            .args(args)
            .output()
            .unwrap_or_else(|error| panic!("{program}: {error}"))
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn stdout(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
#[ignore = "requires the MIPS cross-tools on PATH"]
fn packs_raw_files_in_wave_order_without_allocating_ram() {
    let dir = Fixture::new();
    dir.write("spec", SPEC);
    dir.write("boot.s", ".text\n.globl boot\nboot:\n nop\n");
    dir.write("data.s", ".data\n.word 0xcafebabe\n");
    dir.write("shared data.bin", [0x11, 0x22, 0x33]);
    dir.write("tail.bin", [0x44, 0x55]);
    dir.write("fixture.ipl3", [0; 4032]);

    for (input, output) in [("boot.s", "boot.o"), ("data.s", "data.o")] {
        stdout(dir.run(
            "mips64-elf-as",
            &["-EB", "-march=vr4300", "-mabi=32", "-o", output, input],
        ));
    }
    let tool = env!("CARGO_BIN_EXE_n64rom");
    let build = ["build", "-r", "demo.n64", "-e", "demo.elf", "spec"];
    stdout(dir.run(tool, &build));

    let symbols = stdout(dir.run("mips64-elf-nm", &["demo.elf"]));
    let symbols: HashMap<_, _> = symbols
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let value = usize::from_str_radix(fields.next()?, 16).ok()?;
            fields.next()?;
            Some((fields.next()?, value))
        })
        .collect();
    let rom = fs::read(dir.0.join("demo.n64")).unwrap();
    let (a, b) = (
        symbols["_assetSegmentRomStart"],
        symbols["_assetSegmentRomEnd"],
    );
    let object = symbols["_objectSegmentRomStart"];
    let (c, d) = (
        symbols["_repeatSegmentRomStart"],
        symbols["_repeatSegmentRomEnd"],
    );
    assert_eq!(a % 64, 0);
    assert_eq!(&rom[a..b], &[0x11, 0x22, 0x33, 0x44, 0x55]);
    assert_eq!(object, b.next_multiple_of(16));
    assert!(rom[b..object].iter().all(|&byte| byte == 0));
    assert_eq!(&rom[object..object + 4], &[0xca, 0xfe, 0xba, 0xbe]);
    assert_eq!(c, symbols["_objectSegmentRomEnd"]);
    assert_eq!(&rom[c..d], &[0x11, 0x22, 0x33]);

    let sections = stdout(dir.run("mips64-elf-objdump", &["-h", "demo.elf"]));
    for name in [".n64raw.asset", ".n64raw.repeat"] {
        let flags = sections
            .lines()
            .skip_while(|line| !line.contains(name))
            .nth(1)
            .unwrap();
        assert!(!flags.contains("ALLOC") && !flags.contains("LOAD"));
    }

    dir.write("spec", SPEC.replace("maxsize 5", "maxsize 4"));
    let result = dir.run(tool, &build);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("asset exceeds maxsize"));
    assert_eq!(fs::read(dir.0.join("demo.n64")).unwrap(), rom);
}

#[test]
#[ignore = "requires the MIPS cross-tools on PATH"]
fn boot_shorthand_and_smaller_alignments_keep_the_normal_layout() {
    let dir = Fixture::new();
    dir.write("fixture.ipl3", [0; 4032]);
    dir.write("boot.s", ".text\n.globl boot\nboot:\n nop\n");
    dir.write("asset.bin", b"abc");
    stdout(dir.run(
        "mips64-elf-as",
        &["-EB", "-march=vr4300", "-mabi=32", "-o", "boot.o", "boot.s"],
    ));
    let spec = r#"
beginseg name code flags BOOT OBJECT align 16 entry boot stack 0x80020000 include boot.o endseg
beginseg name one flags RAW align 16 include asset.bin endseg
beginseg name two flags RAW align 16 include asset.bin endseg
beginwave name first include code include one include two endwave
"#;
    let build = |source: &str| {
        dir.write("spec", source);
        stdout(dir.run(
            env!("CARGO_BIN_EXE_n64rom"),
            &["build", "-r", "demo.n64", "-e", "demo.elf", "spec"],
        ));
        fs::read(dir.0.join("demo.n64")).unwrap()
    };
    let expected = build(spec);
    assert_eq!(&expected[0x1060..0x1063], b"abc");
    let shorthand = spec.replace("BOOT OBJECT", "BOOT");
    for alignment in ["align 4", "align 8"] {
        let single = shorthand.replace("align 16", alignment);
        assert_eq!(build(&single), expected);
        let multiple =
            format!("{single}beginwave name second include code include one include two endwave");
        assert_eq!(build(&multiple), expected);
    }
}

#[test]
#[ignore = "requires the MIPS cross-tools on PATH"]
fn puts_a_distant_boot_segment_in_the_initial_rom_copy() {
    let dir = Fixture::new();
    dir.write("fixture.ipl3", [0; 4032]);
    dir.write(
        "spec",
        r#"
beginseg name "boot" flags BOOT OBJECT address 0x80200000 entry boot stack 0x80280000 include "boot.o" endseg
beginwave name "demo" include "boot" endwave
"#,
    );
    let tool = env!("CARGO_BIN_EXE_n64rom");
    let build = ["build", "-r", "demo.n64", "-e", "demo.elf", "spec"];

    dir.write("boot.s", ".text\n.globl boot\nboot:\n .word 0x24020042\n");
    stdout(dir.run(
        "mips64-elf-as",
        &["-EB", "-march=vr4300", "-mabi=32", "-o", "boot.o", "boot.s"],
    ));
    stdout(dir.run(tool, &build));
    let rom = fs::read(dir.0.join("demo.n64")).unwrap();
    let elf = fs::read(dir.0.join("demo.elf")).unwrap();
    let entry = u32::from_be_bytes(rom[8..12].try_into().unwrap());
    assert_eq!(entry, 0x801f_ffc0);
    assert_eq!(rom[8..12], elf[24..28]);
    let offset = 0x1000 + (0x8020_0000 - entry) as usize;
    assert_eq!(&rom[offset..offset + 4], &[0x24, 0x02, 0x00, 0x42]);

    dir.write(
        "boot.s",
        ".text\n.globl boot\nboot:\n nop\n .space 0x100000\n",
    );
    stdout(dir.run(
        "mips64-elf-as",
        &["-EB", "-march=vr4300", "-mabi=32", "-o", "boot.o", "boot.s"],
    ));
    let result = dir.run(tool, &build);
    assert!(!result.status.success());
    assert!(
        String::from_utf8_lossy(&result.stderr)
            .contains("BOOT data exceeds the initial 1 MiB ROM load")
    );
    assert_eq!(fs::read(dir.0.join("demo.n64")).unwrap(), rom);
}

#[test]
#[ignore = "requires the MIPS cross-tools on PATH"]
fn overlays_at_the_same_address_keep_distinct_rom_bytes() {
    check_overlay_layout(0x80100000);
}

#[test]
#[ignore = "requires the MIPS cross-tools on PATH"]
fn partially_overlapping_ram_keeps_distinct_rom_bytes() {
    check_overlay_layout(0x80108000);
}

fn check_overlay_layout(second_address: usize) {
    let dir = Fixture::new();
    dir.write("fixture.ipl3", [0; 4032]);
    dir.write(
        "spec",
        format!(
            r#"
beginseg name "boot" flags BOOT OBJECT entry boot stack 0x80020000 include "boot.o" endseg
beginseg name "first" flags OBJECT address 0x80100000 include "first.o" endseg
beginseg name "second" flags OBJECT address {second_address:#010x} include "second.o" endseg
beginwave name "demo" include "boot" include "first" include "second" endwave
"#
        ),
    );
    for (name, source) in [
        ("boot", ".text\n.globl boot\nboot:\n nop\n"),
        ("first", ".data\n.word 0x11223344\n.space 0xfffc\n"),
        ("second", ".data\n.word 0x55667788\n.space 0xfffc\n"),
    ] {
        dir.write(&format!("{name}.s"), source);
        stdout(dir.run(
            "mips64-elf-as",
            &[
                "-EB",
                "-march=vr4300",
                "-mabi=32",
                "-o",
                &format!("{name}.o"),
                &format!("{name}.s"),
            ],
        ));
    }
    let tool = env!("CARGO_BIN_EXE_n64rom");
    let build = ["-r", "demo.n64", "-e", "demo.elf", "spec"];
    let result = dir.run(tool, &[&["build"][..], &build].concat());
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("memory overlap"));
    assert!(!dir.0.join("demo.n64").exists());

    let mild = dir.0.join("mild");
    std::os::unix::fs::symlink(tool, &mild).unwrap();
    let result = dir.run(mild.to_str().unwrap(), &build);
    assert!(String::from_utf8_lossy(&result.stderr).contains("warning: memory overlap"));
    stdout(result);
    let rom = fs::read(dir.0.join("demo.n64")).unwrap();
    let symbols = stdout(dir.run("mips64-elf-nm", &["demo.elf"]));
    let symbol = |name| {
        let line = symbols
            .lines()
            .find(|line| line.split_whitespace().last() == Some(name))
            .unwrap();
        usize::from_str_radix(line.split_whitespace().next().unwrap(), 16).unwrap()
    };
    assert_eq!(
        symbol("_secondSegmentStart") - symbol("_firstSegmentStart"),
        second_address - 0x80100000
    );
    let first = symbol("_firstSegmentRomStart");
    let second = symbol("_secondSegmentRomStart");
    assert!(second >= symbol("_firstSegmentRomEnd"));
    assert_eq!(&rom[first..first + 4], &[0x11, 0x22, 0x33, 0x44]);
    assert_eq!(&rom[second..second + 4], &[0x55, 0x66, 0x77, 0x88]);

    let result = dir.run(mild.to_str().unwrap(), &[&["-o"][..], &build].concat());
    assert!(String::from_utf8_lossy(&result.stderr).contains("warning: memory overlap"));
    stdout(result);
    assert_eq!(fs::read(dir.0.join("demo.n64")).unwrap(), rom);

    for (command, prefix) in [
        (tool, &["build", "-o"][..]),
        (mild.to_str().unwrap(), &["-w"][..]),
    ] {
        let result = dir.run(command, &[prefix, &build].concat());
        assert!(!String::from_utf8_lossy(&result.stderr).contains("memory overlap"));
        stdout(result);
        assert_eq!(fs::read(dir.0.join("demo.n64")).unwrap(), rom);
    }
}

#[test]
#[ignore = "requires the MIPS cross-tools on PATH"]
fn linker_script_rejects_rom_overlap_when_ld_overlap_checks_are_disabled() {
    let dir = Fixture::new();
    dir.write("spec", SPEC);
    let script = stdout(dir.run(
        env!("CARGO_BIN_EXE_n64rom"),
        &["emit-linker-script", "spec"],
    ));
    let script = script.replace(
        "_objectSegmentRomStart = _rom;",
        "_rom = 0x1000;\n  _objectSegmentRomStart = _rom;",
    );
    assert!(script.contains("_rom = 0x1000;\n  _objectSegmentRomStart"));
    dir.write("link.ld", script);
    for (name, source) in [
        ("startup", ".text\n.globl _start\n_start:\n nop\n"),
        ("boot", ".text\n.globl boot\nboot:\n nop\n"),
        ("data", ".data\n.word 1\n"),
        (
            "raw",
            ".section .n64raw.repeat\n.word 2\n.section .n64raw.asset\n.word 3\n",
        ),
    ] {
        dir.write(&format!("{name}.s"), source);
        stdout(dir.run(
            "mips64-elf-as",
            &[
                "-EB",
                "-march=vr4300",
                "-mabi=32",
                "-o",
                &format!("{name}.o"),
                &format!("{name}.s"),
            ],
        ));
    }
    let result = dir.run(
        "mips64-elf-ld",
        &["--no-check-sections", "-T", "link.ld", "-o", "demo.elf"],
    );
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("object overlaps earlier ROM data"));
}

#[test]
#[ignore = "requires the MIPS cross-tools on PATH"]
fn packs_multiple_waves_and_resolves_cross_wave_symbols() {
    let dir = Fixture::new();
    dir.write("fixture.ipl3", [0; 4032]);
    let spec = r#"
beginseg name "boot" flags BOOT OBJECT entry boot stack 0x80020000 include "boot.o" endseg
beginseg name "first" flags OBJECT after "boot" include "first.o" endseg
beginseg name "second" flags OBJECT after "boot" include "second.o" endseg
beginseg name "asset" flags RAW align 64 include "asset.bin" endseg
beginwave name "before.elf" include "boot" include "first" include "asset" endwave
beginwave name "after.elf" include "boot" include "second" include "asset" endwave
"#;
    dir.write("spec", spec);
    dir.write("asset.bin", b"asset");
    for (name, source) in [
        (
            "boot",
            ".text\n.globl boot\nboot:\n nop\n .word _firstSegmentRomStart, _secondSegmentRomStart, draw, _RomEnd\n",
        ),
        ("first", ".text\n.globl draw\ndraw:\n .word 0x11223344\n"),
        ("second", ".text\n.globl draw\ndraw:\n .word 0x55667788\n"),
    ] {
        dir.write(&format!("{name}.s"), source);
        stdout(dir.run(
            "mips64-elf-as",
            &[
                "-EB",
                "-march=vr4300",
                "-mabi=32",
                "-o",
                &format!("{name}.o"),
                &format!("{name}.s"),
            ],
        ));
    }
    let tool = env!("CARGO_BIN_EXE_n64rom");
    let build = ["build", "-r", "demo.n64", "-e", "demo.elf", "spec"];
    stdout(dir.run(tool, &build));

    let symbols = |filename: &str| {
        stdout(dir.run("mips64-elf-nm", &["-P", filename]))
            .lines()
            .filter_map(|line| {
                let mut fields = line.split_whitespace();
                let name = fields.next()?.to_owned();
                fields.next()?;
                let value = u64::from_str_radix(fields.next()?, 16).ok()? as u32;
                Some((name, value))
            })
            .collect::<HashMap<_, _>>()
    };
    let before = symbols("before.elf");
    let after = symbols("after.elf");
    let rom = fs::read(dir.0.join("demo.n64")).unwrap();
    let offset = before["_bootSegmentRomStart"] as usize;
    let first = before["_firstSegmentRomStart"];
    let second = after["_secondSegmentRomStart"];
    let asset = before["_assetSegmentRomStart"] as usize;

    assert_eq!(before["draw"], after["draw"]);
    assert_eq!(before["_secondSegmentRomStart"], second);
    assert_eq!(before["_RomEnd"], after["_secondSegmentRomEnd"]);
    assert_eq!(after["_RomEnd"], before["_RomEnd"]);
    for symbols in [&before, &after] {
        assert_eq!(symbols["_RomStart"], symbols["_bootSegmentRomStart"]);
        assert_eq!(symbols["_RomSize"], symbols["_RomEnd"]);
    }
    assert_eq!(
        &rom[offset + 16..offset + 20],
        &after["_RomEnd"].to_be_bytes()
    );
    assert_eq!(after["_firstSegmentRomStart"], first);
    assert_eq!(after["_assetSegmentRomStart"] as usize, asset);
    assert!(first < asset as u32 && second >= before["_assetSegmentRomEnd"]);
    assert_eq!(asset % 64, 0);
    assert_eq!(&rom[asset..asset + 5], b"asset");
    assert_eq!(&rom[offset + 4..offset + 8], &first.to_be_bytes());
    assert_eq!(&rom[offset + 8..offset + 12], &second.to_be_bytes());
    assert_eq!(
        &rom[offset + 12..offset + 16],
        &before["draw"].to_be_bytes()
    );
    assert_eq!(
        &rom[first as usize..first as usize + 4],
        &[0x11, 0x22, 0x33, 0x44]
    );
    assert_eq!(
        &rom[second as usize..second as usize + 4],
        &[0x55, 0x66, 0x77, 0x88]
    );

    let first_elf = fs::read(dir.0.join("before.elf")).unwrap();
    let second_elf = fs::read(dir.0.join("after.elf")).unwrap();
    assert_eq!(fs::read(dir.0.join("demo.elf")).unwrap(), first_elf);
    assert_ne!(first_elf, second_elf);

    // BOOT references draw from each wave. Different addresses would produce
    // different BOOT bytes, which cannot both occupy the one BOOT slot.
    dir.write(
        "spec",
        spec.replace(
            r#"name "second" flags OBJECT after "boot""#,
            r#"name "second" flags OBJECT address 0x80010000"#,
        ),
    );
    let result = dir.run(tool, &build);
    assert!(!result.status.success());
    assert!(
        String::from_utf8_lossy(&result.stderr)
            .contains("shared segment \"boot\" has different ROM bytes")
    );
    assert_eq!(fs::read(dir.0.join("before.elf")).unwrap(), first_elf);
    assert_eq!(fs::read(dir.0.join("after.elf")).unwrap(), second_elf);
    assert_eq!(fs::read(dir.0.join("demo.n64")).unwrap(), rom);

    dir.write("spec", spec.replace("before.elf", "boot.o"));
    let input = fs::read(dir.0.join("boot.o")).unwrap();
    let result = dir.run(tool, &build);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("wave output would replace"));
    assert_eq!(fs::read(dir.0.join("boot.o")).unwrap(), input);
}

#[test]
#[ignore = "requires the MIPS cross-tools on PATH"]
fn multi_wave_boot_without_initialized_bytes_is_rejected_without_panicking() {
    let dir = Fixture::new();
    dir.write("fixture.ipl3", [0; 4032]);
    dir.write("spec", concat!(
        "beginseg name boot flags BOOT OBJECT entry boot stack 0x80020000 include boot.o endseg\n",
        "beginseg name first flags OBJECT address 0x80100000 include scratch.o endseg\n",
        "beginseg name second flags OBJECT address 0x80100000 include scratch.o endseg\n",
        "beginwave name first.elf include boot include first endwave\n",
        "beginwave name second.elf include boot include second endwave\n",
    ));
    for (name, source) in [
        ("boot", ".bss\n.globl boot\nboot:\n .space 16\n"),
        ("scratch", ".bss\n.space 16\n"),
    ] {
        dir.write(&format!("{name}.s"), source);
        stdout(dir.run(
            "mips64-elf-as",
            &[
                "-EB",
                "-march=vr4300",
                "-mabi=32",
                "-o",
                &format!("{name}.o"),
                &format!("{name}.s"),
            ],
        ));
    }
    dir.write("demo.n64", b"existing ROM");
    dir.write("demo.elf", b"existing ELF");
    let result = dir.run(
        env!("CARGO_BIN_EXE_n64rom"),
        &["build", "-r", "demo.n64", "-e", "demo.elf", "spec"],
    );
    let error = String::from_utf8_lossy(&result.stderr);
    assert!(!result.status.success());
    assert!(
        error.contains("BOOT segment has no initialized ROM data"),
        "{error}"
    );
    assert!(!error.contains("panicked"), "{error}");
    assert_eq!(fs::read(dir.0.join("demo.n64")).unwrap(), b"existing ROM");
    assert_eq!(fs::read(dir.0.join("demo.elf")).unwrap(), b"existing ELF");
}

#[test]
#[ignore = "requires the MIPS cross-tools on PATH"]
fn cross_wave_jump_and_stack_use_real_addresses_in_the_final_link() {
    let dir = Fixture::new();
    dir.write("fixture.ipl3", [0; 4032]);
    for (name, source) in [
        (
            "boot",
            ".text\n.set noreorder\n.globl boot\nboot:\n.rept 25\n jal _levelSegmentTextStart\n nop\n.endr\n",
        ),
        ("level", ".text\n nop\n"),
        ("pool", ".bss\n.space 16\n"),
    ] {
        dir.write(&format!("{name}.s"), source);
        stdout(dir.run(
            "mips64-elf-as",
            &[
                "-EB",
                "-march=vr4300",
                "-mabi=32",
                "-o",
                &format!("{name}.o"),
                &format!("{name}.s"),
            ],
        ));
    }
    let spec = concat!(
        "beginseg name boot flags BOOT OBJECT entry boot stack _poolSegmentEnd include boot.o endseg\n",
        "beginseg name level flags OBJECT address 0x80200000 include level.o endseg\n",
        "beginseg name pool flags OBJECT address 0x80210000 include pool.o endseg\n",
        "beginwave name first.elf include boot endwave\n",
        "beginwave name second.elf include boot include level include pool endwave\n",
    );
    dir.write("spec", spec);
    let args = ["build", "-r", "demo.n64", "-e", "demo.elf", "spec"];
    let tool = env!("CARGO_BIN_EXE_n64rom");
    let result = dir.run(tool, &args);
    assert!(
        result.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    stdout(result);
    let rom = fs::read(dir.0.join("demo.n64")).unwrap();
    // The JAL encoding includes the real 0x80200000 destination, not the measurement value.
    for call in 0..25 {
        let start = 0x1040 + call * 8;
        assert_eq!(&rom[start..start + 4], &0x0c08_0000_u32.to_be_bytes());
    }
    for name in ["first.elf", "second.elf"] {
        let symbols = stdout(dir.run("mips64-elf-nm", &["-P", name]));
        let stack = symbols
            .lines()
            .find(|line| line.starts_with("_BootStack "))
            .unwrap();
        let address = u64::from_str_radix(stack.split_whitespace().nth(2).unwrap(), 16).unwrap();
        assert_eq!(address as u32, 0x8021_0010);
    }

    dir.write(
        "spec",
        spec.replace("stack _poolSegmentEnd", "stack _poolSegmentEnd + 4"),
    );
    let result = dir.run(tool, &args);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("BOOT stack must be 8-byte aligned"));
    assert_eq!(fs::read(dir.0.join("demo.n64")).unwrap(), rom);
    // This jump cannot reach the resolved target in a different address region.
    dir.write(
        "spec",
        spec.replace("address 0x80200000", "address 0xa0200000"),
    );
    let result = dir.run(tool, &args);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("R_MIPS_26"));
    assert_eq!(fs::read(dir.0.join("demo.n64")).unwrap(), rom);
}

#[test]
#[ignore = "requires the MIPS cross-tools on PATH"]
fn rom_end_excludes_alignment_after_the_last_raw_asset() {
    let dir = Fixture::new();
    dir.write("fixture.ipl3", [0; 4032]);
    dir.write(
        "boot.s",
        ".text\n.globl boot\nboot:\n .word _RomStart, _bootSegmentRomStart, _RomEnd, _RomSize\n",
    );
    dir.write("tail.bin", vec![0x5a; 0x100008]);
    let spec = concat!(
        "beginseg name boot flags BOOT OBJECT entry boot stack 0x80020000 include boot.o endseg\n",
        "beginseg name tail flags RAW include tail.bin endseg\n",
        "beginwave name first.elf include boot include tail endwave\n",
    );
    stdout(dir.run(
        "mips64-elf-as",
        &["-EB", "-march=vr4300", "-mabi=32", "-o", "boot.o", "boot.s"],
    ));
    let build = |spec: &str| {
        dir.write("spec", spec);
        stdout(dir.run(
            env!("CARGO_BIN_EXE_n64rom"),
            &["build", "-r", "demo.n64", "-e", "demo.elf", "spec"],
        ));
        let rom = fs::read(dir.0.join("demo.n64")).unwrap();
        let symbols = stdout(dir.run("mips64-elf-nm", &["-P", "demo.elf"]));
        let end = symbols
            .lines()
            .find(|line| line.starts_with("_RomEnd "))
            .unwrap();
        assert_eq!(
            usize::from_str_radix(end.split_whitespace().nth(2).unwrap(), 16).unwrap(),
            rom.len()
        );
        // Check the addresses that code in the ROM will actually read.
        let start = 0x1040_u32.to_be_bytes();
        let size = (rom.len() as u32).to_be_bytes();
        assert_eq!(rom[0x1040..0x1050], [start, start, size, size].concat());
        assert_eq!(rom.last(), Some(&0x5a));
        rom
    };
    let single = build(spec);
    let multiple = build(&format!(
        "{spec}beginwave name second.elf include boot include tail endwave"
    ));
    assert_eq!(single, multiple);
}

#[test]
#[ignore = "requires the MIPS cross-tools on PATH"]
fn trailing_bss_does_not_extend_the_rom_payload() {
    let dir = Fixture::new();
    dir.write("fixture.ipl3", [0; 4032]);
    for (name, source) in [
        ("boot", ".text\n.globl boot\nboot:\n .word _RomEnd\n"),
        ("buffer", ".bss\n.space 16\n"),
    ] {
        dir.write(&format!("{name}.s"), source);
        stdout(dir.run(
            "mips64-elf-as",
            &[
                "-EB",
                "-march=vr4300",
                "-mabi=32",
                "-o",
                &format!("{name}.o"),
                &format!("{name}.s"),
            ],
        ));
    }
    let spec = concat!(
        "beginseg name boot flags BOOT OBJECT entry boot stack 0x80020000 include boot.o endseg\n",
        "beginseg name raw flags RAW include tail.bin endseg\n",
        "beginseg name buffer flags OBJECT address 0x80200000 align 64 include buffer.o endseg\n",
        "beginwave name first.elf include boot include raw include buffer endwave\n",
    );
    let two_waves =
        format!("{spec}beginwave name second.elf include boot include raw include buffer endwave");
    let build = |spec: &str, size: &[&str], end: usize| {
        dir.write("spec", spec);
        let args = ["build", "-r", "demo.n64", "-e", "demo.elf", "spec"];
        stdout(dir.run(env!("CARGO_BIN_EXE_n64rom"), &[&args[..], size].concat()));
        let rom = fs::read(dir.0.join("demo.n64")).unwrap();
        let symbols = stdout(dir.run("mips64-elf-nm", &["-P", "demo.elf"]));
        assert!(
            symbols
                .lines()
                .any(|line| line.starts_with(&format!("_RomEnd A {end:x} ")))
        );
        assert_eq!(rom[end - 1], 0x5a);
        rom
    };
    dir.write("tail.bin", vec![0x5a; 0x100008]);
    let single = build(spec, &[], 0x101058);
    assert_eq!(single.len(), 0x101058);
    assert_eq!(single, build(&two_waves, &[], 0x101058));

    dir.write("tail.bin", [0x5a; 8]);
    let padded = build(spec, &["-s", "9"], 0x1058);
    assert!(padded[0x1058..].iter().all(|&byte| byte == 0xff));
    assert_eq!(padded, build(&two_waves, &["-s", "9"], 0x1058));
}

#[test]
#[ignore = "requires the MIPS cross-tools on PATH"]
fn empty_aligned_input_sections_do_not_add_initialized_rom_bytes() {
    let dir = Fixture::new();
    dir.write("fixture.ipl3", [0; 4032]);
    dir.write("boot.s", ".text\n.globl boot\nboot:\n .word _RomEnd\n");
    dir.write("tail.bin", [0x5a; 4]);
    let spec = concat!(
        "beginseg name boot flags BOOT OBJECT entry boot stack 0x80020000 include boot.o endseg\n",
        "beginseg name tail flags RAW include tail.bin endseg\n",
        "beginseg name buffer flags OBJECT address 0x80200010 include buffer.o endseg\n",
        "beginwave name first.elf include boot include tail include buffer endwave\n",
    );
    let assemble = |name| {
        stdout(dir.run(
            "mips64-elf-as",
            &[
                "-EB",
                "-march=vr4300",
                "-mabi=32",
                "-o",
                &format!("{name}.o"),
                &format!("{name}.s"),
            ],
        ))
    };
    assemble("boot");
    let build = |spec: &str, buffer: &str| {
        dir.write("spec", spec);
        dir.write("buffer.s", buffer);
        assemble("buffer");
        stdout(dir.run(
            env!("CARGO_BIN_EXE_n64rom"),
            &[
                "build", "-s", "9", "-r", "demo.n64", "-e", "demo.elf", "spec",
            ],
        ));
        let rom = fs::read(dir.0.join("demo.n64")).unwrap();
        let symbols = stdout(dir.run("mips64-elf-nm", &["-P", "demo.elf"]));
        (rom, symbols)
    };
    let two_waves =
        format!("{spec}beginwave name second.elf include boot include tail include buffer endwave");
    let (reference, _) = build(spec, ".bss\n.space 16\n");
    for spec in [spec, two_waves.as_str()] {
        let (rom, symbols) = build(spec, ".data\n.balign 64\n.bss\n.space 16\n");
        assert!(symbols.contains("_RomEnd A 1054 "), "{symbols}");
        assert!(symbols.contains("_bufferSegmentBssSize A 10 "), "{symbols}");
        assert!(rom[0x1054..].iter().all(|&byte| byte == 0xff));
        assert_eq!(rom, reference);
    }

    let (rom, symbols) = build(
        spec,
        ".data\n.balign 64\n.word 0x10203040\n.bss\n.space 16\n",
    );
    // Real data still starts at the input's requested alignment, 48 bytes past its segment start.
    assert!(
        symbols.contains("_bufferSegmentRomStart A 1060 "),
        "{symbols}"
    );
    assert_eq!(&rom[0x1090..0x1094], &[0x10, 0x20, 0x30, 0x40]);
}

#[test]
fn checks_the_full_boot_transfer_in_physical_ram() {
    let dir = Fixture::new();
    let tool = env!("CARGO_BIN_EXE_n64rom");
    for (address, expected_error) in [
        ("0x80000400", None),
        ("0xa0000400", None),
        ("0x80700040", None),
        ("0xa0700040", None),
        ("0x80700050", Some("does not fit in RDRAM")),
        ("0x80780000", Some("does not fit in RDRAM")),
        ("0xa0000340", Some("boot parameters and NMI buffer")),
        ("0x80000360", Some("boot parameters and NMI buffer")),
        ("0xa0000360", Some("boot parameters and NMI buffer")),
    ] {
        dir.write(
            "spec",
            format!(
                "beginseg name boot flags BOOT OBJECT address {address} entry boot stack 0x80020000 include boot.o endseg\n                 beginwave name demo include boot endwave"
            ),
        );
        let result = Command::new(tool)
            .current_dir(&dir.0)
            .env("N64ROM_CPP", "cpp")
            .args(["emit-linker-script", "spec"])
            .output()
            .unwrap();
        match expected_error {
            Some(message) => {
                let error = String::from_utf8_lossy(&result.stderr);
                assert!(
                    !result.status.success() && result.stdout.is_empty(),
                    "{address}"
                );
                assert!(
                    error.contains("spec:1: segment \"boot\"") && error.contains(message),
                    "{error}"
                );
            }
            None => {
                stdout(result);
            }
        }
    }
}

#[test]
#[ignore = "requires the MIPS cross-tools on PATH"]
fn fixed_boot_does_not_spend_its_load_window_on_a_gap() {
    let dir = Fixture::new();
    dir.write("fixture.ipl3", [0; 4032]);
    dir.write(
        "spec",
        r#"
beginseg name boot flags BOOT OBJECT address 0x80080000 entry boot stack 0x80200000 include boot.o endseg
beginwave name demo include boot endwave
"#,
    );
    dir.write(
        "boot.s",
        ".text\n.globl boot\nboot:\n .word 0x24020042\n .space 0x90000\n",
    );
    stdout(dir.run(
        "mips64-elf-as",
        &["-EB", "-march=vr4300", "-mabi=32", "-o", "boot.o", "boot.s"],
    ));
    stdout(dir.run(
        env!("CARGO_BIN_EXE_n64rom"),
        &["build", "-r", "demo.n64", "-e", "demo.elf", "spec"],
    ));
    let rom = fs::read(dir.0.join("demo.n64")).unwrap();
    assert_eq!(rom[8..12], 0x8007_ffc0_u32.to_be_bytes());
    assert_eq!(rom[0x1040..0x1044], [0x24, 0x02, 0x00, 0x42]);
}

#[test]
#[ignore = "requires the MIPS cross-tools on PATH"]
fn fixed_boot_keeps_startup_clear_of_a_buffer_below_it() {
    let dir = Fixture::new();
    dir.write("fixture.ipl3", [0; 4032]);
    dir.write(
        "spec",
        r#"
beginseg name boot flags BOOT OBJECT address 0x80080000 entry boot stack 0x80200000 include boot.o endseg
beginseg name buffer flags OBJECT address 0x80070000 include buffer.o endseg
beginwave name demo include boot include buffer endwave
"#,
    );
    for (name, source) in [
        ("boot", ".text\n.globl boot\nboot:\n .word 0x24020042\n"),
        ("buffer", ".bss\n.space 0x10000\n"),
    ] {
        dir.write(&format!("{name}.s"), source);
        stdout(dir.run(
            "mips64-elf-as",
            &[
                "-EB",
                "-march=vr4300",
                "-mabi=32",
                "-o",
                &format!("{name}.o"),
                &format!("{name}.s"),
            ],
        ));
    }
    let result = dir.run(
        env!("CARGO_BIN_EXE_n64rom"),
        &["build", "-r", "demo.n64", "-e", "demo.elf", "spec"],
    );
    assert!(
        result.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    stdout(result);
    let rom = fs::read(dir.0.join("demo.n64")).unwrap();
    assert_eq!(rom[8..12], 0x8000_0400_u32.to_be_bytes());
    assert_eq!(rom[0x80c00..0x80c04], [0x24, 0x02, 0x00, 0x42]);
}

#[test]
#[ignore = "requires the MIPS cross-tools on PATH"]
fn fixed_boot_selects_startup_from_the_linked_ram_ranges() {
    let dir = Fixture::new();
    dir.write("fixture.ipl3", [0; 4032]);
    for (name, source) in [
        (
            "large",
            ".text\n.globl boot\nboot:\n nop\n .space 0x90000\n",
        ),
        ("small", ".text\n.globl boot\nboot:\n nop\n"),
        ("early", ".bss\n.space 16\n"),
        ("middle", ".bss\n.space 16\n"),
        ("below", ".bss\n.space 0x10000\n"),
    ] {
        dir.write(&format!("{name}.s"), source);
        stdout(dir.run(
            "mips64-elf-as",
            &[
                "-EB",
                "-march=vr4300",
                "-mabi=32",
                "-o",
                &format!("{name}.o"),
                &format!("{name}.s"),
            ],
        ));
    }
    let build = |boot, waves, expected: u32| {
        dir.write("spec", format!(concat!(
            "beginseg name boot flags BOOT OBJECT address 0x80080000 entry boot stack 0x80200000 include {}.o endseg\n",
            "beginseg name early flags OBJECT address 0x80000400 include early.o endseg\n",
            "beginseg name middle flags OBJECT address 0x80010000 include middle.o endseg\n",
            "beginseg name below flags OBJECT address 0x80070000 include below.o endseg\n",
            "{}",
        ), boot, waves));
        stdout(dir.run(
            env!("CARGO_BIN_EXE_n64rom"),
            &["build", "-r", "demo.n64", "-e", "demo.elf", "spec"],
        ));
        let rom = fs::read(dir.0.join("demo.n64")).unwrap();
        assert_eq!(rom[8..12], expected.to_be_bytes());
    };
    build(
        "large",
        "beginwave name first.elf include boot include middle endwave",
        0x8007ffc0,
    );
    build(
        "small",
        "beginwave name first.elf include boot include early include middle endwave",
        0x8007ffc0,
    );
    build(
        "small",
        concat!(
            "beginwave name first.elf include boot include middle endwave\n",
            "beginwave name second.elf include boot include below endwave\n",
        ),
        0x80000400,
    );
    for name in ["first.elf", "second.elf"] {
        let elf = fs::read(dir.0.join(name)).unwrap();
        assert_eq!(elf[24..28], 0x80000400_u32.to_be_bytes());
    }
}

#[test]
#[ignore = "requires the MIPS cross-tools on PATH"]
fn startup_conflicts_in_both_locations_follow_the_overlap_policy() {
    let dir = Fixture::new();
    dir.write("fixture.ipl3", [0; 4032]);
    for (name, source) in [
        ("boot", ".text\n.globl boot\nboot:\n nop\n"),
        ("buffer", ".bss\n.space 64\n"),
    ] {
        dir.write(&format!("{name}.s"), source);
        stdout(dir.run(
            "mips64-elf-as",
            &[
                "-EB",
                "-march=vr4300",
                "-mabi=32",
                "-o",
                &format!("{name}.o"),
                &format!("{name}.s"),
            ],
        ));
    }
    let spec = concat!(
        "beginseg name boot flags BOOT OBJECT address 0x80000450 entry boot stack 0x80020000 include boot.o endseg\n",
        "beginseg name buffer flags OBJECT address 0x80000400 include buffer.o endseg\n",
        "beginwave name first.elf include boot include buffer endwave\n",
    );
    let tool = env!("CARGO_BIN_EXE_n64rom");
    let mild = dir.0.join("mild");
    std::os::unix::fs::symlink(tool, &mild).unwrap();
    let mild = mild.to_str().unwrap();
    for spec in [
        spec.to_owned(),
        format!("{spec}beginwave name second.elf include boot endwave"),
    ] {
        dir.write("spec", spec);
        let args = ["-r", "demo.n64", "-e", "demo.elf", "spec"];
        let strict = dir.run(tool, &[&["build"][..], &args].concat());
        assert!(!strict.status.success());
        assert!(String::from_utf8_lossy(&strict.stderr).contains("memory overlap"));
        let warning = dir.run(mild, &args);
        assert!(String::from_utf8_lossy(&warning.stderr).contains("warning: memory overlap"));
        stdout(warning);
        for (command, prefix) in [(tool, &["build", "-o"][..]), (mild, &["-w"][..])] {
            let result = dir.run(command, &[prefix, &args].concat());
            assert!(
                result.stderr.is_empty(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
            stdout(result);
            let rom = fs::read(dir.0.join("demo.n64")).unwrap();
            assert_eq!(rom[8..12], 0x80000410_u32.to_be_bytes());
        }
    }
}

#[test]
#[ignore = "requires the MIPS cross-tools on PATH"]
fn multi_wave_fallback_must_link_with_resolved_rom_offsets() {
    let dir = Fixture::new();
    dir.write("fixture.ipl3", [0; 4032]);
    for (name, source) in [
        (
            "boot",
            // BOOT starts at ROM offset 0x1040 with compact startup.
            // The fallback puts it at 0x80c00, which does not fit this 16-bit relocation.
            ".text\n.globl boot\nboot:\n .half _codeSegmentRomStart\n .half 0\n",
        ),
        ("buffer", ".bss\n.space 0x10000\n"),
    ] {
        dir.write(&format!("{name}.s"), source);
        stdout(dir.run(
            "mips64-elf-as",
            &[
                "-EB",
                "-march=vr4300",
                "-mabi=32",
                "-o",
                &format!("{name}.o"),
                &format!("{name}.s"),
            ],
        ));
    }
    dir.write("asset.bin", [1, 2, 3, 4]);
    dir.write("spec", concat!(
        "beginseg name code flags BOOT OBJECT address 0x80080000 entry boot stack 0x80200000 include boot.o endseg\n",
        "beginseg name buffer flags OBJECT address 0x80070000 include buffer.o endseg\n",
        "beginseg name asset flags RAW include asset.bin endseg\n",
        "beginwave name first.elf include code include buffer endwave\n",
        "beginwave name second.elf include code include asset endwave\n",
    ));
    let tool = env!("CARGO_BIN_EXE_n64rom");
    let mild = dir.0.join("mild");
    std::os::unix::fs::symlink(tool, &mild).unwrap();
    let args = ["-r", "demo.n64", "-e", "demo.elf", "spec"];
    for (command, prefix) in [
        (tool, &["build", "-o"][..]),
        (mild.to_str().unwrap(), &["-w"][..]),
    ] {
        let result = dir.run(command, &[prefix, &args].concat());
        assert!(
            result.stderr.is_empty(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        stdout(result);
        let rom = fs::read(dir.0.join("demo.n64")).unwrap();
        assert_eq!(rom[8..12], 0x8007ffc0_u32.to_be_bytes());
        assert_eq!(rom[0x1040..0x1044], 0x1040_u32.to_be_bytes());
    }
}

#[test]
#[ignore = "requires the MIPS cross-tools on PATH"]
fn fixed_boot_at_default_startup_address_keeps_its_address() {
    let dir = Fixture::new();
    dir.write("fixture.ipl3", [0; 4032]);
    dir.write(
        "spec",
        r#"
beginseg name "boot" flags BOOT OBJECT address 0x80000400 entry boot stack 0x80020000 include "boot.o" endseg
beginwave name "demo" include "boot" endwave
"#,
    );
    dir.write("boot.s", ".text\n.globl boot\nboot:\n .word 0x24020042\n");
    stdout(dir.run(
        "mips64-elf-as",
        &["-EB", "-march=vr4300", "-mabi=32", "-o", "boot.o", "boot.s"],
    ));
    stdout(dir.run(
        env!("CARGO_BIN_EXE_n64rom"),
        &["build", "-r", "demo.n64", "-e", "demo.elf", "spec"],
    ));
    let rom = fs::read(dir.0.join("demo.n64")).unwrap();
    assert_eq!(rom[8..12], 0x8000_03c0_u32.to_be_bytes());
    assert_eq!(rom[0x1040..0x1044], [0x24, 0x02, 0x00, 0x42]);
    let symbols = stdout(dir.run("mips64-elf-nm", &["demo.elf"]));
    assert!(
        symbols
            .lines()
            .any(|line| line.ends_with("80000400 T boot"))
    );
}

#[test]
#[ignore = "requires the MIPS cross-tools on PATH"]
fn preserves_source_lines_in_the_elf_without_changing_the_rom() {
    let dir = Fixture::new();
    dir.write("fixture.ipl3", [0; 4032]);
    dir.write(
        "spec",
        r#"
beginseg name "boot" flags BOOT OBJECT entry boot stack 0x80020000 include "boot.o" endseg
beginwave name "demo" include "boot" endwave
"#,
    );
    dir.write("boot.s", ".text\n.globl boot\nboot:\n nop\n");
    let assemble = ["-EB", "-march=vr4300", "-mabi=32", "-o", "boot.o", "boot.s"];
    let tool = env!("CARGO_BIN_EXE_n64rom");
    let build = ["build", "-r", "demo.n64", "-e", "demo.elf", "spec"];

    stdout(dir.run("mips64-elf-as", &assemble));
    stdout(dir.run(tool, &build));
    let baseline = fs::read(dir.0.join("demo.n64")).unwrap();
    let no_debug = stdout(dir.run("mips64-elf-objdump", &["-h", "demo.elf"]));
    assert!(!no_debug.contains(".debug_line"));

    stdout(dir.run("mips64-elf-as", &[&["--gdwarf-2"][..], &assemble].concat()));
    stdout(dir.run(tool, &build));
    let lines = stdout(dir.run("mips64-elf-objdump", &["--dwarf=decodedline", "demo.elf"]));
    assert!(lines.contains("boot.s"));
    assert_eq!(fs::read(dir.0.join("demo.n64")).unwrap(), baseline);
}

#[cfg(unix)]
#[test]
fn makemask_pads_before_checksumming_and_preserves_longer_roms() {
    let dir = Fixture::new();
    let tool = env!("CARGO_BIN_EXE_n64rom");
    std::os::unix::fs::symlink(tool, dir.0.join("makemask.exe")).unwrap();
    let boot = [0x55; 4032];
    dir.write("fixture.ipl3", boot);
    let mut rom = vec![0; 0x1000];
    rom[..4].copy_from_slice(&[0x80, 0x37, 0x12, 0x40]);
    rom[0x40..].copy_from_slice(&boot);
    dir.write("demo.n64", &rom);
    let file = dir.0.join("demo.n64");
    assert!(!dir.run(tool, &["fix-header", "demo.n64"]).status.success());
    assert_eq!(fs::read(&file).unwrap(), rom);

    // MAKEMASK 2.02 produced these words for a checksum region filled with 0xff.
    rom[0x10..0x18].copy_from_slice(&0xf8c24ddc_c1544ddc_u64.to_be_bytes());
    rom.resize(0x101008, 0xff);
    stdout(dir.run("./makemask.exe", &["demo.n64"]));
    assert_eq!(fs::read(&file).unwrap(), rom);

    // The final eight bytes are outside the checksum region.
    dir.write("demo.n64", &rom[..0x101000]);
    stdout(dir.run(tool, &["fix-header", "demo.n64"]));
    assert_eq!(fs::read(&file).unwrap(), rom[..0x101000]);
    stdout(dir.run("./makemask.exe", &["demo.n64"]));
    assert_eq!(fs::read(&file).unwrap(), rom);

    rom.extend_from_slice(b"keep this tail");
    dir.write("demo.n64", &rom);
    stdout(dir.run("./makemask.exe", &["demo.n64"]));
    assert_eq!(fs::read(&file).unwrap(), rom);

    rom[0x40] ^= 1;
    dir.write("demo.n64", &rom);
    assert!(!dir.run("./makemask.exe", &["demo.n64"]).status.success());
    assert_eq!(fs::read(&file).unwrap(), rom);
}

#[cfg(unix)]
#[test]
#[ignore = "requires the MIPS cross-tools on PATH"]
fn mild_uses_the_first_wave_name_when_e_is_omitted() {
    let dir = Fixture::new();
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_n64rom"), dir.0.join("mild")).unwrap();
    dir.write("fixture.ipl3", [0; 4032]);
    dir.write("boot.s", ".text\n.globl boot\nboot:\n nop\n");
    stdout(dir.run(
        "mips64-elf-as",
        &["-EB", "-march=vr4300", "-mabi=32", "-o", "boot.o", "boot.s"],
    ));
    dir.write("rom.out", "unrelated file");
    let spec = r#"
beginseg name boot flags BOOT OBJECT entry boot stack 0x80020000 include "boot.o" endseg
beginwave name APP include boot endwave
"#;
    dir.write("spec", spec);
    let args = ["-DAPP=simple", "-r", "game.n64", "spec"];
    stdout(dir.run("./mild", &args));
    let elf = fs::read(dir.0.join("simple.out")).unwrap();
    assert!(elf.starts_with(b"\x7fELF"));
    assert_eq!(fs::read(dir.0.join("rom.out")).unwrap(), b"unrelated file");

    dir.write(
        "spec",
        format!("{spec}beginwave name second include boot endwave\n"),
    );
    stdout(dir.run("./mild", &args));
    assert_eq!(
        fs::read(dir.0.join("simple.out")).unwrap(),
        fs::read(dir.0.join("simple")).unwrap()
    );

    dir.write("spec", spec);
    stdout(dir.run("./mild", &["-DAPP=demo.out", "spec"]));
    assert!(dir.0.join("demo.out.out").is_file());
    dir.write("simple.out", "keep me");
    assert!(!dir.run("./mild", &args).status.success());
    assert!(
        !dir.run("./mild", &["-DAPP=../escape", "spec"])
            .status
            .success()
    );
    stdout(dir.run("./mild", &["-DAPP=simple", "-e", "chosen.elf", "spec"]));
    assert!(dir.0.join("chosen.elf").is_file());
    assert_eq!(fs::read(dir.0.join("simple.out")).unwrap(), b"keep me");
}

#[test]
fn rejects_directory_only_output_paths_without_replacing_files() {
    let dir = Fixture::new();
    dir.write("ordinary", b"existing ROM path");
    dir.write("ordinaryelf", b"existing ELF path");
    for (rom, elf, invalid_path) in [
        ("ordinary/", "new.elf", "ordinary/"),
        ("new.n64", "ordinaryelf/.", "ordinaryelf/."),
    ] {
        let result = dir.run(
            env!("CARGO_BIN_EXE_n64rom"),
            &["build", "-r", rom, "-e", elf, "spec"],
        );
        assert!(!result.status.success());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(
            error.contains(&format!("invalid output path: {invalid_path}")),
            "{error}"
        );
        assert_eq!(
            fs::read(dir.0.join("ordinary")).unwrap(),
            b"existing ROM path"
        );
        assert_eq!(
            fs::read(dir.0.join("ordinaryelf")).unwrap(),
            b"existing ELF path"
        );
        assert!(!dir.0.join("new.elf").exists());
        assert!(!dir.0.join("new.n64").exists());
    }
}

#[test]
fn build_rejects_empty_specs_and_bad_wave_references_without_writing_outputs() {
    let dir = Fixture::new();
    let tool = env!("CARGO_BIN_EXE_n64rom");
    let boot = r#"beginseg name "boot" flags BOOT OBJECT entry boot stack 0x80020000 include "boot.o" endseg"#;
    let bad_wave = format!(
        "{boot}\nbeginwave name \"demo\"\ninclude \"boot\"\ninclude \"missing\"\nendwave\n"
    );

    // A successful preprocessor can still emit nothing. Removing a bad wave
    // must not make an otherwise incomplete spec produce a ROM either.
    for (source, cpp, diagnostic) in [
        (SPEC, "true", "spec: spec has no segments or waves"),
        (boot, "cpp", "spec: ROM build needs at least one wave"),
        (
            &bad_wave,
            "cpp",
            r#"spec:4: wave "demo": include refers to unknown segment "missing""#,
        ),
    ] {
        dir.write("spec", source);
        let output = Command::new(tool)
            .current_dir(&dir.0)
            .env("N64ROM_CPP", cpp)
            .args(["build", "-r", "demo.n64", "-e", "demo.elf", "spec"])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        assert_eq!(
            String::from_utf8_lossy(&output.stderr).trim(),
            format!("n64rom: {diagnostic}")
        );
        assert!(!dir.0.join("demo.n64").exists());
        assert!(!dir.0.join("demo.elf").exists());
    }
}

#[test]
fn layout_errors_point_to_the_directive_in_the_included_header() {
    let dir = Fixture::new();
    dir.write(
        "spec",
        r#"
beginseg name code include boot.o
#include "options.h"
endseg
beginwave name game include code endwave
"#,
    );
    for (line, invalid, reason) in [
        (1, "flags BOOT UNKNOWN", "unsupported flags"),
        (
            2,
            "entry bad-symbol",
            "entry: unsupported linker identifier",
        ),
        (3, "stack top - 8", "stack: unsupported linker identifier"),
        (4, "align 3", "align must be a power of two"),
        (4, "lba 50", "64DD disk images are not supported"),
    ] {
        let mut header = [
            "flags BOOT OBJECT",
            "entry boot",
            "stack 0x80020000",
            "align 16",
        ];
        header[line - 1] = invalid;
        dir.write("options.h", header.join("\n"));
        let output = Command::new(env!("CARGO_BIN_EXE_n64rom"))
            .current_dir(&dir.0)
            .env("N64ROM_CPP", "cpp")
            .args(["emit-linker-script", "spec"])
            .output()
            .unwrap();
        assert!(!output.status.success());
        let error = String::from_utf8_lossy(&output.stderr);
        let expected = format!("n64rom: options.h:{line}: segment \"code\": {reason}");
        assert!(error.starts_with(&expected), "{invalid}: {error}");
    }
}

#[test]
fn build_options_require_a_value_before_the_next_flag() {
    let dir = Fixture::new();
    let tool = env!("CARGO_BIN_EXE_n64rom");
    for flag in ["-r", "-e", "-s", "-I", "-D", "-U"] {
        let result = dir.run(tool, &["build", flag, "-m", "spec"]);
        assert!(!result.status.success());
        assert!(
            String::from_utf8_lossy(&result.stderr).contains(&format!("{flag:?} needs a value"))
        );
    }
    assert!(fs::read_dir(&dir.0).unwrap().next().is_none());
}

#[test]
fn build_does_not_replace_its_inputs() {
    let dir = Fixture::new();
    let tool = env!("CARGO_BIN_EXE_n64rom");
    let source = b"#include \"layout.h\"\n";
    dir.write("spec", source);
    dir.write("layout.h", SPEC);
    dir.write("boot.o", b"object input");
    dir.write("shared data.bin", b"raw input");
    dir.write("fixture.ipl3", [0; 4032]);

    for input in [
        "./spec",
        "layout.h",
        "boot.o",
        "shared data.bin",
        "fixture.ipl3",
    ] {
        let original = fs::read(dir.0.join(input)).unwrap();
        let result = Command::new(tool)
            .current_dir(&dir.0)
            .env("N64ROM_CPP", "cpp")
            .env("N64ROM_IPL3", dir.0.join("fixture.ipl3"))
            .args(["build", "-r", input, "-e", "new.elf", "spec"])
            .output()
            .unwrap();
        assert!(!result.status.success(), "{input}");
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(
            stderr.contains("output would overwrite input"),
            "{input}: {stderr}"
        );
        assert_eq!(fs::read(dir.0.join(input)).unwrap(), original);
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("spec", dir.0.join("alias.spec")).unwrap();
        let result = dir.run(
            tool,
            &["build", "-r", "new.n64", "-e", "spec", "alias.spec"],
        );
        assert!(!result.status.success());
        assert!(String::from_utf8_lossy(&result.stderr).contains("output would overwrite input"));
        assert_eq!(fs::read(dir.0.join("spec")).unwrap(), source);
    }
    // A wave's automatic ELF name can collide with a RAW asset that is itself a linked ELF.
    let mut linked_elf = [0; 20];
    linked_elf[..7].copy_from_slice(b"\x7fELF\x01\x02\x01");
    linked_elf[16..20].copy_from_slice(&[0, 2, 0, 8]);
    dir.write("asset.elf", linked_elf);
    dir.write(
        "spec",
        SPEC.replace("shared data.bin", "asset.elf")
            + "beginwave name \"asset.elf\" include \"boot\" endwave\n",
    );
    let result = Command::new(tool)
        .current_dir(&dir.0)
        .env("N64ROM_CPP", "cpp")
        .args(["build", "-r", "new.n64", "-e", "new.elf", "spec"])
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("output would overwrite input asset.elf")
    );
    assert_eq!(fs::read(dir.0.join("asset.elf")).unwrap(), linked_elf);
    assert!(!dir.0.join("new.elf").exists());
    assert!(!dir.0.join("new.n64").exists());
}

#[test]
fn build_does_not_replace_headers_in_unusual_paths() {
    let dir = Fixture::new();
    dir.write("spec", b"#include \"layout.h\"\n");
    for name in [
        "<assets>",
        "with\"quote",
        r"with\literal\n",
        "with\nnewline",
    ] {
        let folder = dir.0.join(name);
        fs::create_dir(&folder).unwrap();
        let header = folder.join("layout.h");
        fs::write(&header, SPEC).unwrap();
        let result = Command::new(env!("CARGO_BIN_EXE_n64rom"))
            .current_dir(&dir.0)
            .env("N64ROM_CPP", "cpp")
            .args(["build", "-I"])
            .arg(name)
            .arg("-r")
            .arg(&header)
            .args(["-e", "new.elf", "spec"])
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(!result.status.success(), "{name:?}");
        assert!(
            stderr.contains("output would overwrite input"),
            "{name:?}: {stderr}"
        );
        assert_eq!(fs::read(header).unwrap(), SPEC.as_bytes());
        assert!(!dir.0.join("new.elf").exists());
    }
}

#[test]
#[ignore = "requires the MIPS cross-tools on PATH"]
fn validates_the_resolved_boot_stack_address() {
    let dir = Fixture::new();
    let tool = env!("CARGO_BIN_EXE_n64rom");
    dir.write(
        "boot.s",
        ".text\n.globl boot, stack_top\nboot:\n nop\nstack_top = 0x807ffff8\n",
    );
    dir.write("fixture.ipl3", [0; 4032]);
    stdout(dir.run(
        "mips64-elf-as",
        &["-EB", "-march=vr4300", "-mabi=32", "-o", "boot.o", "boot.s"],
    ));
    for stack in ["0", "0x80000000", "0x80800008", "0xa0800008", "0x80020004"] {
        dir.write(
            "spec",
            format!("beginseg name boot flags BOOT OBJECT entry boot stack {stack} include \"boot.o\" endseg\nbeginwave name demo include boot endwave"),
        );
        let result = dir.run(tool, &["build", "-r", "demo.n64", "-e", "demo.elf", "spec"]);
        assert!(!result.status.success(), "{stack}");
        assert!(String::from_utf8_lossy(&result.stderr).contains("BOOT stack must"));
        assert!(!dir.0.join("demo.n64").exists());
        assert!(!dir.0.join("demo.elf").exists());
    }
    for stack in ["stack_top + 8", "0xa0800000"] {
        dir.write(
            "spec",
            format!("beginseg name boot flags BOOT OBJECT entry boot stack {stack} include \"boot.o\" endseg\nbeginwave name demo include boot endwave"),
        );
        stdout(dir.run(tool, &["build", "-r", "demo.n64", "-e", "demo.elf", "spec"]));
    }
}

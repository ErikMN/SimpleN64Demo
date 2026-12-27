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
fn overlays_share_ram_but_keep_distinct_rom_bytes() {
    let dir = Fixture::new();
    dir.write("fixture.ipl3", [0; 4032]);
    dir.write(
        "spec",
        r#"
beginseg name "boot" flags BOOT OBJECT entry boot stack 0x80020000 include "boot.o" endseg
beginseg name "first" flags OBJECT after "boot" align 32 include "first.o" endseg
beginseg name "second" flags OBJECT after "boot" align 32 include "second.o" endseg
beginwave name "demo" include "boot" include "first" include "second" endwave
"#,
    );
    for (name, source) in [
        ("boot", ".text\n.globl boot\nboot:\n nop\n"),
        ("first", ".data\n.word 0x11223344\n"),
        ("second", ".data\n.word 0x55667788\n"),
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
    assert_eq!(symbol("_firstSegmentStart"), symbol("_secondSegmentStart"));
    let first = symbol("_firstSegmentRomStart");
    let second = symbol("_secondSegmentRomStart");
    assert!(second >= symbol("_firstSegmentRomEnd"));
    assert_eq!(&rom[first..first + 4], &[0x11, 0x22, 0x33, 0x44]);
    assert_eq!(&rom[second..second + 4], &[0x55, 0x66, 0x77, 0x88]);

    for (command, prefix) in [
        (tool, &["build", "-o"][..]),
        (mild.to_str().unwrap(), &["-o"][..]),
    ] {
        let result = dir.run(command, &[prefix, &build].concat());
        assert!(!String::from_utf8_lossy(&result.stderr).contains("memory overlap"));
        stdout(result);
        assert_eq!(fs::read(dir.0.join("demo.n64")).unwrap(), rom);
    }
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
            ".text\n.globl boot\nboot:\n nop\n .word _firstSegmentRomStart, _secondSegmentRomStart, draw\n",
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

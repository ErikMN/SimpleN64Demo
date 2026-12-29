"""Check how the SDK build runner reports results.

Most tests use small Makefiles and a stand-in ROM tool. The inspection test
uses the real n64rom with the host preprocessor. Neither needs the SDK.
"""

from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from build_demos import (
    build_demo, cargo_build, checksum_6102, default_elf, patch_sdk, strip_dos_eof, tools_for_build,
)


FAKE_TOOL = """#!/bin/sh
case "$1" in
    inspect-spec) echo 'wave sample'; exit 0 ;;
    --help) exit 0 ;;
    -*) ;;
    *.n64) test -f "$1"; exit $? ;;
    fail) echo 'n64rom: unsupported test spec' >&2; exit 1 ;;
esac
if [ "$1" = -r ]; then
    output=$2
else
    output=${1#-r}
fi
cp "$N64ROM_TEST_FIXTURE" "$output.tmp" && mv "$output.tmp" "$output"
if [ -z "$N64ROM_TEST_SKIP_ELF" ]; then
    cp "$N64ROM_TEST_ELF" sample.out.tmp && mv sample.out.tmp sample.out
fi
"""


@unittest.skipUnless(shutil.which("cargo") and shutil.which("cpp"), "Cargo and cpp are needed")
class InspectSpecTest(unittest.TestCase):
    def test_default_elf_uses_the_first_expanded_wave_name(self):
        tool = cargo_build("cargo")
        with tempfile.TemporaryDirectory() as temp:
            spec = Path(temp) / "spec"
            spec.write_text(
                "beginseg name code flags BOOT include main.o endseg\n"
                "beginwave name NAME include code endwave\n"
                "beginwave name second include code endwave\n")
            with patch.dict("os.environ", N64ROM_TEST_BIN=str(tool.parent), N64ROM_CPP="cpp"):
                self.assertEqual(default_elf(spec, ["-DNAME=first"]), "first.out")


@unittest.skipUnless(shutil.which("make"), "GNU Make is needed")
class DemoReportTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        work = Path(temp.name)
        tool = work / "tool"
        tool.write_text(FAKE_TOOL)
        tool.chmod(0o755)
        self.directory = work / "demo"
        self.directory.mkdir()
        (self.directory / "spec").touch()
        self.log = work / "build.log"
        fixture = work / "fixture.n64"
        data = bytearray(0x101000)
        data[:4] = bytes.fromhex("80371240")
        data[8:12] = bytes.fromhex("80000400")
        boot = work / "boot.6102"
        boot_data = bytes([0x55]) * 4032
        boot.write_bytes(boot_data)
        data[0x40:0x1000] = boot_data
        data[0x10:0x18] = bytes.fromhex("f8ca4ddc303a4ddc")
        fixture.write_bytes(data)
        _, self.env = tools_for_build(work, tool, work)
        elf = work / "fixture.elf"
        elf.write_bytes(bytes.fromhex("7f454c46010201") + bytes(11) + bytes.fromhex("0008")
                        + bytes(4) + data[8:12])
        self.env.update(N64ROM_TEST_FIXTURE=str(fixture), N64ROM_IPL3=str(boot),
                        N64ROM_TEST_ELF=str(elf))

    def build(self, makefile):
        (self.directory / "Makefile").write_text(makefile)
        return build_demo(self.directory, ["spec"], ["make"], self.env, self.log, 5)

    def test_exe_aliases_work_and_record_the_rom(self):
        self.assertEqual(
            self.build(
                "all:\n\tmild.exe -rdemo.n64 spec\n\tmakemask.exe demo.n64\n"),
            ("PASS", "demo.n64"),
        )

    def test_requires_a_fresh_elf_for_each_rom(self):
        recipe = "all:\n\tN64ROM_TEST_SKIP_ELF=1 mild -r demo.n64 spec\n"
        self.assertEqual(
            self.build(recipe),
            ("ROM FAIL", "demo.n64: ROM build did not produce an ELF"),
        )
        stale = bytes.fromhex("7f454c46010201") + \
            bytes(11) + bytes.fromhex("0008") + bytes(4)
        (self.directory / "sample.out").write_bytes(stale + bytes.fromhex("80002000"))
        self.assertEqual(
            self.build(recipe),
            ("ROM FAIL", "demo.n64: ROM build left the pre-existing ELF unchanged"),
        )

    def test_records_the_rom_in_a_subdirectory(self):
        self.assertEqual(
            self.build("all:\n\tmkdir -p out\n\tmild -r out/demo.n64 spec\n"),
            ("PASS", "out/demo.n64"),
        )

    def test_records_the_rom_from_recursive_make(self):
        nested = self.directory / "nested"
        nested.mkdir()
        (nested / "Makefile").write_text("all:\n\tmild -r demo.n64 spec\n")
        self.assertEqual(
            self.build("all:\n\t$(MAKE) -C nested\n"),
            ("PASS", "nested/demo.n64"),
        )

    def test_does_not_count_a_rom_removed_by_make(self):
        self.assertEqual(
            self.build("all:\n\tmild -r demo.n64 spec\n\trm demo.n64\n"),
            ("SKIP", "no generated ROM remains after make"),
        )

    def test_checks_requested_size_for_attached_options(self):
        self.assertEqual(
            self.build("all:\n\tmild -rdemo.n64 -s9 spec\n"),
            ("ROM FAIL", "demo.n64: invalid ROM size"),
        )

    def test_reports_a_rom_corrupted_after_build(self):
        for offset, reason in (
            (0, "missing big-endian N64 ROM header or boot data"),
            (8, "invalid ROM startup address"),
            (10, "ROM startup address does not match the linked ELF"),
            (16, "incorrect ROM checksum"),
            (64, "ROM boot data does not match the installed boot.6102"),
        ):
            with self.subTest(offset=offset):
                self.assertEqual(
                    self.build(
                        "all:\n\tmild -r demo.n64 spec\n"
                        f"\tprintf x | dd of=demo.n64 bs=1 seek={offset} conv=notrunc\n"),
                    ("ROM FAIL", f"demo.n64: {reason}"),
                )

    def test_roms_keep_their_own_elf_entries_when_names_are_reused(self):
        fixture = Path(self.env["N64ROM_TEST_FIXTURE"])
        elf = Path(self.env["N64ROM_TEST_ELF"])
        other_rom = fixture.with_name("second.n64")
        other_elf = elf.with_name("second.elf")
        rom_data = bytearray(fixture.read_bytes())
        elf_data = bytearray(elf.read_bytes())
        rom_data[8:12] = elf_data[24:28] = bytes.fromhex("80002000")
        other_rom.write_bytes(rom_data)
        other_elf.write_bytes(elf_data)
        self.assertEqual(
            self.build(
                "all:\n\tmild -r first.n64 spec\n"
                f"\tN64ROM_TEST_FIXTURE={other_rom} N64ROM_TEST_ELF={other_elf}"
                " mild -r second.n64 spec\n"),
            ("PASS", "first.n64, second.n64"),
        )

    def test_reports_a_surviving_elf_changed_in_place(self):
        self.assertEqual(
            self.build(
                "all:\n\tmild -r demo.n64 spec\n"
                "\tprintf x | dd of=sample.out bs=1 seek=26 conv=notrunc\n"),
            ("ROM FAIL", "demo.n64: linked ELF startup address changed after build"),
        )

    def test_does_not_count_an_unrelated_rom(self):
        (self.directory / "source.bin").write_bytes(bytes.fromhex("80371240"))
        status, _ = self.build(
            "all:\n\tmild --help\n\tcp source.bin copied.n64\n")
        self.assertEqual(status, "SKIP")

    def test_attributes_a_redirected_error_to_the_rom_tool(self):
        self.assertEqual(
            self.build("all:\n\tmild fail 2> makerom.log\n"),
            ("ROM FAIL", "n64rom: unsupported test spec"),
        )
        self.assertIn("unsupported test spec", self.log.read_text())

    def test_rebuilds_an_existing_rom_without_a_spec_prerequisite(self):
        (self.directory / "input.o").touch()
        (self.directory / "old.n64").write_bytes(bytes.fromhex("80371240"))
        self.assertEqual(
            self.build(
                "all: old.n64\nold.n64: input.o\n\tmild -r old.n64 spec\n"),
            ("PASS", "old.n64"),
        )


@unittest.skipUnless(shutil.which("git"), "Git is needed")
class SdkPatchTest(unittest.TestCase):
    def test_patch_does_not_use_the_parent_checkout(self):
        with tempfile.TemporaryDirectory() as temp:
            checkout = Path(temp)
            subprocess.run(["git", "init", "--quiet",
                           str(checkout)], check=True)
            sdk_copy = checkout / "scratch" / "SDK"
            sdk_copy.mkdir(parents=True)
            (checkout / "Makefile").write_text("outside the SDK\n")
            makefile = sdk_copy / "Makefile"
            makefile.write_text("before\n")
            patch = checkout / "test.patch"
            patch.write_text(
                "--- a/Makefile\n+++ b/Makefile\n@@ -1 +1 @@\n-before\n+after\n")

            patch_sdk(sdk_copy, patch)

            self.assertEqual(makefile.read_text(), "after\n")
            self.assertEqual(
                (checkout / "Makefile").read_text(), "outside the SDK\n")


class DosEofTest(unittest.TestCase):
    def test_removes_only_trailing_markers_from_build_text(self):
        with tempfile.TemporaryDirectory() as temp:
            sdk = Path(temp)
            cases = {
                "header.H": (
                    b"prefix\x1a suffix\r\n\x1a\r\n\x1a\r\n",
                    b"prefix\x1a suffix\r\n\r\n\r\n",
                ),
                "Makefile": (b"all:\n\x1a", b"all:\n"),
                "boot.s": (b"nop\n\x1a \t", b"nop\n \t"),
                "clean.c": (b"int value;\n", b"int value;\n"),
                "spec": (b"endseg\n\x1a", b"endseg\n\x1a"),
                "asset.bin": (b"data\x1a", b"data\x1a"),
            }
            for name, (original, _) in cases.items():
                (sdk / name).write_bytes(original)

            self.assertEqual(strip_dos_eof(sdk), 3)
            for name, (_, expected) in cases.items():
                with self.subTest(name=name):
                    self.assertEqual((sdk / name).read_bytes(), expected)
            self.assertEqual(strip_dos_eof(sdk), 0)


class ChecksumTest(unittest.TestCase):
    def test_checksum_matches_ipl3_when_the_first_word_equals_the_seed(self):
        data = bytearray(1024 * 1024)
        data[:4] = bytes.fromhex("f8ca4ddc")
        self.assertEqual(checksum_6102(data), (0x095ed665, 0xd4e40130))


if __name__ == "__main__":
    unittest.main()

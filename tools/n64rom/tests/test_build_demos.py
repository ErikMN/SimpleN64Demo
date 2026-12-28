"""Check how the SDK build runner reports results.

Use small Makefiles and a stand-in ROM tool so these tests need neither the SDK nor the MIPS tools.
"""

from pathlib import Path
import shutil
import tempfile
import unittest

from build_demos import build_demo, tools_for_build


FAKE_TOOL = """#!/bin/sh
case "$1" in
    --help) exit 0 ;;
    fail) echo 'n64rom: unsupported test spec' >&2; exit 1 ;;
esac
test "$1" = -r || exit 1
printf '\\200\\067\\022\\100' > "$2.tmp"
mv "$2.tmp" "$2"
"""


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
        _, self.env = tools_for_build(work, tool, work)

    def build(self, makefile):
        (self.directory / "Makefile").write_text(makefile)
        return build_demo(self.directory, ["spec"], ["make"], self.env, self.log, 5)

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

    def test_does_not_count_a_rom_removed_or_invalidated_by_make(self):
        for command in ("rm demo.n64", "printf junk > demo.n64"):
            with self.subTest(command=command):
                self.assertEqual(
                    self.build(
                        f"all:\n\tmild -r demo.n64 spec\n\t{command}\n"),
                    ("SKIP", "no generated ROM remains after make"),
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


if __name__ == "__main__":
    unittest.main()

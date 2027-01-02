#!/usr/bin/env python3
"""Build SDK demos in temporary copies and report which ones produced a ROM.

Keep compiler or Make failures separate from n64rom errors so the report shows where a build stopped.
"""

import argparse
from collections import Counter, defaultdict
import json
import os
from pathlib import Path
import re
import shlex
import shutil
import signal
from struct import iter_unpack, unpack_from
import subprocess
import sys
import tempfile
from time import monotonic

REPO = Path(__file__).resolve().parents[3]
MAKEFILES = ("GNUmakefile", "makefile", "Makefile")
DEMO_NAMES = ("SimpleN64Demo", "SimpleN64DemoNusys")
ROM_MAGIC = bytes.fromhex("80371240")
BOOT_OFFSET = 0x1000
BOOT_SIZE = 1024 * 1024
MAX_ROM_SIZE = 64 * 1024 * 1024

STATUS_COLORS = {
    "PASS": "1;32",
    "ROM FAIL": "1;31",
    "LINK FAIL": "1;33",
    "BUILD FAIL": "1;33",
    "SKIP": "1;36",
    "TIMEOUT": "1;35",
}


def color(text, style):
    if sys.stdout.isatty() and not os.getenv("NO_COLOR") and os.getenv("TERM") != "dumb":
        return f"\x1b[{style}m{text}\x1b[0m"
    return text


WRAPPER = """#!/bin/sh
exec "$N64ROM_TEST_PYTHON" "$N64ROM_TEST_RUNNER" --run-tool "${0##*/}" "$@"
"""


def sdk_demos(sdk):
    demos = defaultdict(list)
    for spec in sorted(sdk.rglob("*")):
        name = spec.name.lower()
        if (name.startswith("spec") or name.endswith(".spec")) and spec.is_file():
            if re.search(rb"^\s*beginseg\b", spec.read_bytes(), re.MULTILINE):
                demos[spec.parent].append(spec.name)
    return demos


def patch_sdk(sdk_copy, patch):
    """Apply a patch to the disposable SDK copy without using any Git index."""
    # If TMPDIR is inside a Git checkout, plain git apply can silently skip
    # every path. Disable repository discovery and use only the SDK copy.
    result = subprocess.run(
        ["git", f"--git-dir={os.devnull}", "--work-tree=.", "apply",
         "--no-index", "--whitespace=nowarn", str(patch.resolve())],
        cwd=sdk_copy, capture_output=True, text=True)
    if result.returncode:
        raise RuntimeError(
            f"SDK does not match the Linux demo patch:\n{result.stderr.strip()}")


def strip_dos_eof(sdk_copy):
    """Remove trailing DOS EOF markers from source and Makefiles in the SDK copy."""
    makefile_names = {name.lower() for name in MAKEFILES}
    changed = 0
    for path in sdk_copy.rglob("*"):
        if (path.suffix.lower() not in {".c", ".h", ".s"}
                and path.name.lower() not in makefile_names):
            continue
        if not path.is_file() or path.is_symlink():
            continue

        # Strip Ctrl-Z only from the tail, keeping whitespace and line endings.
        original = path.read_bytes()
        end = len(original.rstrip(b" \t\r\n\x1a"))
        tail = original[end:]
        if b"\x1a" in tail:
            path.write_bytes(original[:end] + tail.replace(b"\x1a", b""))
            changed += 1
    return changed


def tools_for_build(work, tool, toolchain):
    bin_dir = work / "bin"
    entry_points = work / "n64rom"
    bin_dir.mkdir()
    entry_points.mkdir()
    for name in ("n64rom", "mild", "mild.exe", "makemask", "makemask.exe", "makerom", "spicy"):
        wrapper = bin_dir / name
        wrapper.write_text(WRAPPER)
        wrapper.chmod(0o755)
        if name not in ("makerom", "spicy"):
            (entry_points / name).symlink_to(tool)
    env = os.environ.copy()
    # Do not let an inherited make jobserver, a dry run, or a compiler override skew the test.
    for name in ("MAKEFLAGS", "MAKEOVERRIDES", "MFLAGS", "N64ROM_CPP", "MAKEFILES"):
        env.pop(name, None)
    env.update(
        PATH=f'{bin_dir}:{toolchain / "tools/bin"}:{env["PATH"]}',
        N64_ROOT=str(toolchain),
        N64_TOOLCHAIN=str(toolchain),
        N64ROM_TEST_BIN=str(entry_points),
        N64ROM_TEST_PYTHON=sys.executable,
        N64ROM_TEST_RUNNER=str(Path(__file__).resolve()),
        N64ROM_IPL3=str(toolchain / "tools/bin/boot.6102"),
        LD_LIBRARY_PATH=str(
            toolchain / "tools/x86_64-pc-linux-gnu/mips64-elf/lib"),
        LC_ALL="C",
    )
    return bin_dir, env


def sdk_libgcc(bin_dir, env):
    """Find the O32 libgcc archive without relying on SDK Makefile settings."""
    result = subprocess.run(
        [str(bin_dir / "mips64-elf-gcc"), "-mabi=32",
         "-march=vr4300", "-print-libgcc-file-name"],
        env=env, capture_output=True, text=True)
    archive = Path(result.stdout.strip())
    # Older exports print only "libgcc.a" because the archive was not installed.
    if result.returncode == 0 and archive.is_absolute() and archive.is_file():
        return archive
    return None


def default_elf(spec, cpp_options):
    # A macro can supply the wave name. Inspect the spec with the same definitions as the build.
    tool = Path(os.environ["N64ROM_TEST_BIN"]) / "n64rom"
    result = subprocess.run(
        [tool, "inspect-spec", spec, *cpp_options], capture_output=True, encoding="utf-8")
    if result.returncode == 0:
        for line in result.stdout.splitlines():
            if line.startswith("wave "):
                return line.removeprefix("wave ") + ".out"
    return None


def rom_output(name, args):
    if name == "n64rom":
        if not args or args[0] != "build":
            return None, None, 0
        args = args[1:]
    elif name != "mild":
        return None, None, 0

    path = "rom" if name == "mild" else None
    elf = None
    spec = None
    cpp_options = []
    size = None
    options = iter(args)
    for option in options:
        if option in ("-r", "-e", "-s", "-I", "-D", "-U"):
            value = next(options, None)
            if option == "-r":
                path = value
            elif option == "-e":
                elf = value
            elif option == "-s":
                size = value
            elif value is not None:
                cpp_options.extend([option, value])
        elif option.startswith(("-I", "-D", "-U")):
            cpp_options.append(option)
        elif name == "mild" and option.startswith("-r"):
            path = option[2:]
        elif name == "mild" and option.startswith("-e"):
            elf = option[2:]
        elif name == "mild" and option.startswith("-s"):
            size = option[2:]
        elif not option.startswith("-"):
            spec = option
    if name == "mild" and elf is None and spec:
        elf = default_elf(spec, cpp_options)
    try:
        minimum = int(size or 0) * (128 * 1024)
    except ValueError:
        minimum = 0  # The ROM tool reports invalid -s values.
    return (
        Path(path).absolute() if path else None,
        Path(elf).absolute() if elf else None,
        minimum,
    )


def file_stamp(path):
    if path and path.is_file():
        stat = path.stat()
        return stat.st_dev, stat.st_ino, stat.st_mtime_ns, stat.st_size
    return None


def checksum_6102(data):
    # Check independently of the executable under test, including the equality case.
    mask = 0xffffffff
    total = carry = xor = rotations = mix = combined = 0xf8ca4ddc
    for (word,) in iter_unpack(">I", data):
        total += word
        if total > mask:
            carry = (carry + 1) & mask
            total &= mask
        shift = word & 31
        rotated = ((word << shift) | (word >> (32 - shift))) & mask
        xor ^= word
        rotations = (rotations + rotated) & mask
        mix ^= rotated if mix >= word else total ^ word
        combined = (combined + (word ^ rotations)) & mask
    return total ^ carry ^ xor, rotations ^ mix ^ combined


def rom_problem(path, minimum, boot, expected_entry):
    """Check the final big-endian ROM without claiming it will boot."""
    try:
        size = path.stat().st_size
        if not max(BOOT_OFFSET + BOOT_SIZE, minimum) <= size <= MAX_ROM_SIZE:
            return "invalid ROM size"
        with path.open("rb") as rom:
            prefix = rom.read(BOOT_OFFSET + BOOT_SIZE)
    except OSError as error:
        return f"cannot read ROM: {error.strerror}"
    if len(prefix) != BOOT_OFFSET + BOOT_SIZE or not prefix.startswith(ROM_MAGIC):
        return "missing big-endian N64 ROM header or boot data"
    if prefix[0x40:BOOT_OFFSET] != boot:
        return "ROM boot data does not match the installed boot.6102"
    entry, first, second = unpack_from(">I4xII", prefix, 8)
    physical = entry & 0x1fffffff
    # This limit assumes an Expansion Pak. The checks do not prove the ROM boots.
    if entry >> 29 not in (4, 5) or entry % 4 or not 0x3c0 <= physical <= 7 * BOOT_SIZE:
        return "invalid ROM startup address"
    if checksum_6102(prefix[BOOT_OFFSET:]) != (first, second):
        return "incorrect ROM checksum"
    if entry != expected_entry:
        return "ROM startup address does not match the linked ELF"
    return None


def elf_entry(path):
    with path.open("rb") as elf:
        header = elf.read(28)
    if (len(header) != 28 or not header.startswith(bytes.fromhex("7f454c46010201"))
            or unpack_from(">H", header, 18)[0] != 8):
        raise ValueError("invalid MIPS ELF header")
    return unpack_from(">I", header, 24)[0]


def run_tool(name, args):
    if name in ("spicy", "makerom"):
        name = "mild"
    # Track .exe outputs the same way, but invoke that name to test CLI dispatch.
    path, elf_path, minimum = rom_output(name.removesuffix(".exe"), args)
    before = file_stamp(path)
    elf_before = file_stamp(elf_path)
    command = [Path(os.environ["N64ROM_TEST_BIN"]) / name, *args]
    result = subprocess.run(command, stderr=subprocess.PIPE)
    sys.stderr.buffer.write(result.stderr)

    # Save the result separately from make's output, which a Makefile can redirect.
    event = {"status": result.returncode}
    if result.returncode:
        event["error"] = diagnostic(result.stderr.decode(errors="replace"))
    elif path and path.is_file() and file_stamp(path) != before:
        # Recursive Make can run this wrapper from another directory.
        event["rom"] = str(path)
        event["minimum"] = minimum
        elf_after = file_stamp(elf_path)
        if not elf_after:
            event["elf_error"] = "ROM build did not produce an ELF"
        elif elf_after == elf_before:
            event["elf_error"] = "ROM build left the pre-existing ELF unchanged"
        else:
            # A later invocation can reuse the same ELF name. Save the entry
            # while the ELF still belongs to the ROM we just built.
            try:
                event["entry"] = elf_entry(elf_path)
                event["elf"] = str(elf_path)
                event["elf_id"] = list(elf_after[:2])
            except (OSError, ValueError) as error:
                event["elf_error"] = str(error)
    with Path(os.environ["N64ROM_TEST_TRACE"]).open("a") as trace:
        print(json.dumps(event), file=trace)
    return result.returncode


def cargo_build(cargo):
    command = [*shlex.split(cargo), "build", "--bin",
               "n64rom", "--message-format=json-render-diagnostics"]
    result = subprocess.run(
        command, cwd=REPO / "tools/n64rom", stdout=subprocess.PIPE, text=True)
    artifact = None
    for line in result.stdout.splitlines():
        message = json.loads(line)
        if message["reason"] == "compiler-message":
            print(message["message"].get("rendered")
                  or message["message"]["message"], file=sys.stderr)
        if (message["reason"] == "compiler-artifact" and message.get("executable")
                and message["target"]["name"] == "n64rom"):
            artifact = Path(message["executable"]).resolve()
    if result.returncode or artifact is None:
        raise RuntimeError("Cargo did not build n64rom")
    return artifact


def diagnostic(output):
    lines = output.splitlines()
    patterns = (
        r"^n64rom: (?!mips64-elf-.* failed)",
        r"undefined reference|fatal error:|error:",
        r"^mips64-elf-(?:ld|as|objcopy):",
        r"\*\*\*",
    )
    for pattern in patterns:
        for line in lines:
            if re.search(pattern, line):
                return line.strip()
    return "make failed without a recognized diagnostic"


def run_make(directory, cmd, env, log, deadline):
    with log.open("a") as stream:
        print(shlex.join(cmd), file=stream, flush=True)
        with subprocess.Popen(cmd, cwd=directory, env=env, stdout=stream, stderr=subprocess.STDOUT,
                              start_new_session=True) as process:
            try:
                return process.wait(timeout=max(0, deadline - monotonic()))
            except (subprocess.TimeoutExpired, KeyboardInterrupt) as error:
                if process.poll() is None:
                    os.killpg(process.pid, signal.SIGKILL)
                process.wait()
                if isinstance(error, KeyboardInterrupt):
                    raise
                return None


def build_demo(directory, specs, cmd, env, log, timeout):
    if not any((directory / name).is_file() for name in MAKEFILES):
        log.write_text("No Makefile found.\n")
        return "SKIP", "no default Makefile"

    trace = log.with_suffix(".jsonl")
    trace.write_text("")
    env = {**env, "N64ROM_TEST_TRACE": str(trace)}
    # Some NuSystem Makefiles omit the spec prerequisite. If no ROM command ran,
    # retry with -B so an existing ROM cannot hide the build we meant to test.
    spec_flags = [arg for spec in specs for arg in ("-W", spec)]
    deadline = monotonic() + timeout
    status = run_make(
        directory, [cmd[0], *spec_flags, *cmd[1:]], env, log, deadline)
    if status == 0 and not trace.stat().st_size:
        status = run_make(
            directory, [cmd[0], "-B", *cmd[1:]], env, log, deadline)
    if status is None:
        return "TIMEOUT", f"exceeded {timeout}s"

    events = [json.loads(line) for line in trace.read_text().splitlines()]
    failures = [event["error"] for event in events if event["status"]]
    if failures:
        reason = failures[0]
        if reason not in log.read_text(errors="replace"):
            with log.open("a") as stream:
                print(f"ROM error: {reason}", file=stream)
        return ("LINK FAIL" if "undefined reference" in reason else "ROM FAIL"), reason
    if status:
        return "BUILD FAIL", diagnostic(log.read_text(errors="replace"))
    outputs = {event["rom"]: event for event in events if "rom" in event}
    if not outputs:
        return "SKIP", "no new ROM from n64rom"
    try:
        boot = Path(env["N64ROM_IPL3"]).read_bytes()
    except OSError as error:
        return "ROM FAIL", f"cannot read installed boot.6102: {error.strerror}"
    if len(boot) != BOOT_OFFSET - 0x40:
        return "ROM FAIL", "installed boot.6102 is not 4032 bytes"
    # Later recipe steps may delete or overwrite a ROM after the tool succeeds.
    remaining = []
    for path, event in outputs.items():
        path = Path(path)
        if not path.exists():
            continue
        name = os.path.relpath(path, directory)
        if problem := event.get("elf_error"):
            return "ROM FAIL", f"{name}: {problem}"
        entry = event["entry"]
        if problem := rom_problem(path, event["minimum"], boot, entry):
            return "ROM FAIL", f"{name}: {problem}"
        if "elf" in event:
            elf_path = Path(event["elf"])
            stamp = file_stamp(elf_path)
            if stamp and list(stamp[:2]) == event["elf_id"]:
                # If this is still the ELF from that invocation, check it too.
                try:
                    if elf_entry(elf_path) != entry:
                        return "ROM FAIL", f"{name}: linked ELF startup address changed after build"
                except (OSError, ValueError) as error:
                    return "ROM FAIL", f"{name}: {error}"
        remaining.append(name)
    if remaining:
        return "PASS", ", ".join(remaining)
    return "SKIP", "no generated ROM remains after make"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--tool", type=Path, help="use this executable instead of building with Cargo")
    parser.add_argument("--cargo", default="cargo",
                        help="Cargo command (default: cargo)")
    parser.add_argument("--toolchain", type=Path, default=REPO / "n64chain")
    parser.add_argument("--match", default="",
                        help="only try demo paths containing this text")
    parser.add_argument("--linux-sdk", action="store_true",
                        help="apply the Linux build patch to the temporary SDK copy")
    parser.add_argument("--timeout", type=int, default=60,
                        help="maximum seconds per demo (default: 60)")
    args = parser.parse_args()
    toolchain = args.toolchain.resolve()
    sdk = toolchain / "N64_SDK"
    if args.timeout < 1:
        parser.error("--timeout must be positive")
    bin_dir = toolchain / "tools/bin"
    for path in (bin_dir / "mips64-elf-gcc", bin_dir / "boot.6102", sdk / "ultra"):
        if not path.exists():
            parser.error(
                f"missing {path}. Build n64rom and run make export-toolchain first.")

    sources = [(p, specs, f"SDK/{p.relative_to(sdk)}")
               for p, specs in sdk_demos(sdk).items()]
    sources += [(REPO / name, ["spec"], name) for name in DEMO_NAMES]
    cases = [(p, specs, label)
             for p, specs, label in sources if args.match.lower() in label.lower()]
    if not cases:
        parser.error("no demo matched --match")
    try:
        tool = args.tool.resolve() if args.tool else cargo_build(args.cargo)
    except (OSError, RuntimeError) as error:
        parser.error(str(error))
    if not tool.is_file() or not os.access(tool, os.X_OK):
        parser.error(f"not an executable: {tool}")

    report_dir = Path(tempfile.mkdtemp(prefix="n64rom-report-"))
    totals = Counter()
    total = len(cases)
    width = len(str(total))
    print(color("N64 demo build report", "1;36"))
    print(f"{total} demo directories  |  {args.timeout}s timeout per demo")
    print("PASS checks the ROM file, not whether it boots.", flush=True)

    with tempfile.TemporaryDirectory(prefix="n64rom-demos-") as temp, (report_dir / "report.txt").open("w") as report:
        work = Path(temp)
        print(
            f"Tool: {tool}\nSDK: {sdk}\nTimeout per demo: {args.timeout}s\n", file=report)
        sdk_copy = work / "SDK"
        # Copy the whole SDK once so relative includes such as ../Texture still resolve.
        if any(source.is_relative_to(sdk) for source, _, _ in cases):
            shutil.copytree(sdk, sdk_copy)
            if args.linux_sdk:
                try:
                    patch_sdk(sdk_copy, Path(
                        __file__).with_name("sdk-linux.patch"))
                    changed = strip_dos_eof(sdk_copy)
                except (OSError, RuntimeError) as error:
                    parser.error(str(error))
                print("Applied the Linux build patch to the temporary SDK.", flush=True)
                print(
                    f"Removed trailing DOS EOF markers from {changed} files.", flush=True)
                print(
                    f"SDK mode: Linux build patch (DOS EOF cleanup: {changed} files)", file=report)
        else:
            sdk_copy = sdk
        root = sdk_copy / "ultra"
        bin_dir, env = tools_for_build(work, tool, toolchain)
        cmd = [
            shutil.which(
                "make") or "make", "FINAL=YES", "CC=mips64-elf-gcc", "LD=mips64-elf-ld",
            "MAKEROM=mild", f"N64ROM={bin_dir / 'n64rom'}", f"ROOT={root}",
            f"GCCDIR={root / 'GCC'}", f"N64KITDIR={sdk_copy / 'nintendo/n64kit'}",
        ]
        # A fresh SDK ships PC compiler defaults. Use the same ABI as the Linux toolchain.
        sdk_flags = (
            f"GCCFLAG=-c -I{root / 'usr/include'} -D_MIPS_SZLONG=32 -D_MIPS_SZINT=32 "
            "-D_LANGUAGE_C -D_ULTRA64 -D__EXTENSIONS__ -mabi=32 -march=vr4300 -mtune=vr4300"
        )
        sdk_build_cmd = [*cmd, sdk_flags]
        if args.linux_sdk and any(source.is_relative_to(sdk) for source, _, _ in cases):
            if archive := sdk_libgcc(toolchain / "tools/bin", env):
                # The patched Make recipes expand N64_LIBGCC directly on the linker command line.
                sdk_build_cmd.append(f"N64_LIBGCC={shlex.quote(str(archive))}")
        for index, (source, specs, label) in enumerate(cases, 1):
            if source.is_relative_to(sdk):
                directory = sdk_copy / source.relative_to(sdk)
            else:
                directory = shutil.copytree(source, work / source.name)
            log = report_dir / f"{index:03d}-{source.name}.log"
            build_cmd = sdk_build_cmd if source.is_relative_to(sdk) else cmd
            status, details = build_demo(
                directory, specs, build_cmd, env, log, args.timeout)
            totals[status] += 1
            progress = f"[{index:>{width}}/{total}]"
            badge = color(f"{status:10}", STATUS_COLORS[status])
            if status == "PASS":
                print(f"{progress}  {badge}  {label}  ->  {details}", flush=True)
            else:
                print(f"{progress}  {badge}  {label}")
                print(
                    f"{' ' * (len(progress) + 2)}{details}  [{log.name}]", flush=True)
            print(
                f"{status:10} {label}: {details} [{log.name}]", file=report, flush=True)

        print(f"\n{color('Summary', '1;36')}  ({total} checked)")
        print(f"\nSummary  ({total} checked)", file=report)
        for status, style in STATUS_COLORS.items():
            if totals[status]:
                row = f"  {totals[status]:>{width}}  {status}"
                print(color(row, style))
                print(row, file=report)
        print(f"\nReport: {report_dir / 'report.txt'}")

    return int(totals["PASS"] != len(cases))


if __name__ == "__main__":
    if sys.argv[1:2] == ["--run-tool"]:
        raise SystemExit(run_tool(sys.argv[2], sys.argv[3:]))
    raise SystemExit(main())

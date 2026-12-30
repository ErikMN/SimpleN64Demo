#!/usr/bin/env bash
# Exercise setup and cleanup without downloading the SDK or running containers.
set -eu

repo="$(dirname "$(dirname "$(readlink -f "$0")")")"
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"

mkdir tools n64chain SimpleN64Demo SimpleN64DemoNusys
cp "$repo/Makefile" .
cp "$repo/tools/export-toolchain.sh" "$repo/tools/check-toolchain.sh" tools/

# Record whether Make would start a container and which options it passed.
export CONTAINER_RUNTIME="$work/runtime"
cat > "$CONTAINER_RUNTIME" <<'EOF'
#!/usr/bin/env bash
printf '%s\n' "$@" > runtime-args
EOF
chmod +x "$CONTAINER_RUNTIME"

expect_incomplete_toolchain() {
  if make export-toolchain > export.log 2>&1; then
    echo "Export accepted an incomplete toolchain." >&2
    exit 1
  fi
  test ! -e runtime-args
  test -s n64chain/n64sdk.7z
  test -f n64chain/.cross_compiler_built
}

# Keep a partial native build, even if a stale marker claims it is complete.
touch n64chain/.cross_compiler_built
echo "cached archive" > n64chain/n64sdk.7z
expect_incomplete_toolchain
touch n64chain/.toolchain_built
expect_incomplete_toolchain
grep -q 'mips64-elf-gcc' export.log

make docker-build-nusys-demo FINAL=YES DEBUG_SYMBOLS=NO
grep -qx FINAL runtime-args
grep -qx DEBUG_SYMBOLS runtime-args

export N64KITDIR="$work/kit"
mkdir -p "$N64KITDIR/nusys/lib"
touch "$N64KITDIR/nusys/lib/nusys.o"
for demo in SimpleN64Demo SimpleN64DemoNusys; do
  cp "$repo/$demo/Makefile" "$demo/"
  touch "$demo/main.o" "$demo/$demo.out" "$demo/external.o" "$demo/dev.out"
  make -C "$demo" clean
  test ! -e "$demo/main.o"
  test ! -e "$demo/$demo.out"
  test -f "$demo/external.o"
  test -f "$demo/dev.out"
done
test -f "$N64KITDIR/nusys/lib/nusys.o"

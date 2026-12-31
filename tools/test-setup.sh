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
cat >"$CONTAINER_RUNTIME" <<'EOF'
#!/usr/bin/env bash
printf '%s\n' "$@" > runtime-args
EOF
chmod +x "$CONTAINER_RUNTIME"

expect_incomplete_toolchain() {
  if make export-toolchain >export.log 2>&1; then
    echo "Export accepted an incomplete toolchain." >&2
    exit 1
  fi
  test ! -e runtime-args
  test -s n64chain/n64sdk.7z
  test -f n64chain/.cross_compiler_built
}

# Keep a partial native build, even if a stale marker claims it is complete.
touch n64chain/.cross_compiler_built
echo "cached archive" >n64chain/n64sdk.7z
expect_incomplete_toolchain
touch n64chain/.toolchain_built
expect_incomplete_toolchain
grep -q 'mips64-elf-gcc' export.log

make docker-build-nusys-demo FINAL=YES DEBUG_SYMBOLS=NO
grep -qx FINAL runtime-args
grep -qx DEBUG_SYMBOLS runtime-args

# Record the compiler arguments in main.o so we can check when Make rebuilds it.
cat >record-cc <<'EOF'
#!/usr/bin/env bash
printf '%s\n' "$@" > main.o
EOF
chmod +x record-cc

unset FINAL DEBUG_SYMBOLS
export N64KITDIR="$work/kit"
mkdir -p "$N64KITDIR/nusys/lib" "$N64KITDIR/nusys/include"
touch "$N64KITDIR/nusys/lib/nusys.o" "$N64KITDIR/nusys/include/nusys.h"
for demo in SimpleN64Demo SimpleN64DemoNusys; do
  cp "$repo/$demo/Makefile" "$demo/"
  touch "$demo/main.c" "$demo/$demo.out" "$demo/external.o" "$demo/dev.out"

  make -C "$demo" main.o CC=../record-cc CPPFLAGS=-DTEST_BUILD
  grep -qx -- -DTEST_BUILD "$demo/main.o"
  grep -qx -- -D_ULTRA64 "$demo/main.o"
  grep -qx -- -DDEBUG "$demo/main.o"
  grep -qx -- -g3 "$demo/main.o"
  make -q -C "$demo" main.o CC=../record-cc CPPFLAGS=-DTEST_BUILD

  make -C "$demo" main.o CC=../record-cc CPPFLAGS=-DTEST_BUILD FINAL=YES
  grep -qx -- -O2 "$demo/main.o"
  if grep -qx -- -g3 "$demo/main.o"; then
    echo "$demo kept debug symbols in the default release build." >&2
    exit 1
  fi

  make -C "$demo" main.o CC=../record-cc CPPFLAGS=-DTEST_BUILD FINAL=YES DEBUG_SYMBOLS=YES
  grep -qx -- -g3 "$demo/main.o"

  make -n -C "$demo" indent APP=custom >indent.log
  grep -Fq "$demo/main.c" indent.log

  # A split name or a wildcard could make clean remove unrelated files.
  touch "$demo/My" "$demo/Game.n64"
  for app in 'My Game' '*' '' '-game' '../game' "game's"; do
    if make -C "$demo" clean APP="$app" >clean.log 2>&1; then
      echo "$demo accepted an unsafe APP name '$app'." >&2
      exit 1
    fi
    grep -q 'APP' clean.log
  done
  test -f "$demo/My"
  test -f "$demo/Game.n64"
  test -f "$demo/main.o"

  make -C "$demo" clean
  test ! -e "$demo/.build-flags"
  test ! -e "$demo/main.o"
  test ! -e "$demo/$demo.out"
  test -f "$demo/external.o"
  test -f "$demo/dev.out"
done
test -f "$N64KITDIR/nusys/lib/nusys.o"

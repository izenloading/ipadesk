#!/bin/bash
# Builds the four command line tools IPA Desk carries, from pinned sources:
#   vendor/bin/{ipatool,idevice_id,ideviceinfo,ideviceinstaller}
# Each is universal: Apple silicon and Intel in one file.
# Nothing is taken from Homebrew's libraries, so the result runs on macOS 14+.
# Needs: Xcode command line tools, Go, CMake and pkg-config (build machine only).
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)
VENDOR=$ROOT/vendor
CACHE=$VENDOR/cache
OUT=$VENDOR/bin
LICENSES=$VENDOR/licenses
IPATOOL_VERSION=2.8.3
ARCHS="arm64 x86_64"
export MACOSX_DEPLOYMENT_TARGET=14.0

GH=https://github.com/libimobiledevice
# name | url | sha256
SOURCES="
libplist|$GH/libplist/releases/download/2.9.1/libplist-2.9.1.tar.bz2|6ce6f44bcf2127399c3613ecdb79691f3ec71692ce8e8938f1bee9420b8bd355
libimobiledevice-glue|$GH/libimobiledevice-glue/releases/download/1.4.0/libimobiledevice-glue-1.4.0.tar.bz2|45904c8efa24e94f2dec1a13bb157daf894c76719d791b9ec12767eb1487a23b
libusbmuxd|$GH/libusbmuxd/releases/download/2.1.1/libusbmuxd-2.1.1.tar.bz2|5546f1aba1c3d1812c2b47d976312d00547d1044b84b6a461323c621f396efce
libtatsu|$GH/libtatsu/releases/download/1.2.0/libtatsu-1.2.0.tar.bz2|db7aa8129d942ab176391eb8e175f7bf514fedf738adf7a757e85025bbf28796
libimobiledevice|$GH/libimobiledevice/releases/download/1.4.0/libimobiledevice-1.4.0.tar.bz2|23cc0077e221c7d991bd0eb02150a0d49199bcca1ddf059edccee9ffd914939d
ideviceinstaller|$GH/ideviceinstaller/releases/download/1.2.0/ideviceinstaller-1.2.0.tar.bz2|26115288e50d003bbb7d23c05441c54ea69b255974303bfd44fef6943e042f94
libzip|https://libzip.org/download/libzip-1.12.1.tar.xz|c40062022a1963c80573d48f6070792297cecd7c6bffe3aefcac0d8b9bee8913
openssl|https://github.com/openssl/openssl/releases/download/openssl-3.5.10/openssl-3.5.10.tar.gz|809c73022dfbda5dc7c6c6908cb838d59cbbace61c02f4e6b5cbf0b3c456ca03
"

for tool in go cmake make clang pkg-config; do
  command -v "$tool" >/dev/null || { echo "缺少构建工具 / missing build tool: $tool" >&2; exit 1; }
done

# What the current vendor/bin was built from; unchanged inputs are not rebuilt.
STAMP=$(shasum -a 256 "$0" | cut -d' ' -f1)
if [ "${1:-}" != --force ] && [ "$(cat "$VENDOR/stamp" 2>/dev/null)" = "$STAMP" ]; then
  echo "vendor/bin 已是最新 / up to date"
  exit 0
fi

WORK=$(mktemp -d "${TMPDIR:-/tmp}/ipadesk-tools.XXXXXX")
LOG=$WORK/log
trap 'status=$?; if [ $status -eq 0 ]; then rm -rf "$WORK"; else echo "构建日志 / logs: $LOG" >&2; fi' EXIT
mkdir -p "$CACHE" "$OUT" "$LICENSES" "$LOG"

wait_all() { local pid bad=0; for pid in "$@"; do wait "$pid" || bad=1; done; return $bad; }

fetch() { # name url sha256
  local ext=${2##*.} file
  file=$CACHE/$1.tar.$ext
  if ! echo "$3  $file" | shasum -a 256 -c - >/dev/null 2>&1; then
    curl -fsSL --retry 3 -m 300 "$2" -o "$file.part"
    echo "$3  $file.part" | shasum -a 256 -c - >/dev/null || { echo "校验失败 / bad checksum: $1" >&2; return 1; }
    mv "$file.part" "$file"
  fi
  local arch
  for arch in $ARCHS; do
    mkdir -p "$WORK/$arch/$1"
    tar xf "$file" -C "$WORK/$arch/$1" --strip-components 1
  done
}

echo "下载源码 / fetching sources"
pids=()
while IFS='|' read -r name url sum; do
  [ -n "$name" ] || continue
  fetch "$name" "$url" "$sum" & pids+=($!)
done <<<"$SOURCES"
wait_all "${pids[@]}"

step() { # name command...
  local name=$1; shift
  if "$@" >"$LOG/$ARCH-$name.log" 2>&1; then echo "  ok $ARCH $name"; else
    echo "  失败 / failed: $ARCH $name" >&2; tail -25 "$LOG/$ARCH-$name.log" >&2; return 1
  fi
}
autotools() { # name flags...
  local name=$1; shift
  cd "$SRC/$name"
  # Naming the host keeps configure from running what it builds for the other processor.
  ./configure --host="$HOST" --prefix="$PREFIX" --disable-shared --enable-static --disable-dependency-tracking "$@"
  make -j4
  make install
}
openssl() {
  cd "$SRC/openssl"
  ./Configure "darwin64-$ARCH-cc" no-shared no-tests no-apps no-docs no-module --prefix="$PREFIX" --libdir=lib
  make -j8 build_libs
  make install_dev
}
libzip() {
  cmake -S "$SRC/libzip" -B "$SRC/libzip/out" -DCMAKE_INSTALL_PREFIX="$PREFIX" \
    -DCMAKE_OSX_ARCHITECTURES="$ARCH" -DBUILD_SHARED_LIBS=OFF -DENABLE_BZIP2=OFF -DENABLE_LZMA=OFF \
    -DENABLE_ZSTD=OFF -DENABLE_OPENSSL=OFF -DENABLE_GNUTLS=OFF -DENABLE_MBEDTLS=OFF \
    -DBUILD_TOOLS=OFF -DBUILD_REGRESS=OFF -DBUILD_EXAMPLES=OFF -DBUILD_DOC=OFF
  cmake --build "$SRC/libzip/out" -j4
  cmake --install "$SRC/libzip/out"
}
ipatool() { # go checks the module against Go's checksum database
  # A folder of its own for the result; the shared module cache stays in use.
  GOMODCACHE=$(go env GOMODCACHE)
  export GOMODCACHE GOPATH="$SRC/go" GOBIN= GOOS=darwin GOARCH="$GO_ARCH" CGO_ENABLED=1 GOFLAGS=-mod=mod
  export CGO_CFLAGS="-O2 -arch $ARCH -mmacosx-version-min=$MACOSX_DEPLOYMENT_TARGET"
  export CGO_LDFLAGS="-arch $ARCH -mmacosx-version-min=$MACOSX_DEPLOYMENT_TARGET"
  go install -trimpath -ldflags="-s -w -X github.com/majd/ipatool/v2/cmd.version=$IPATOOL_VERSION" \
    "github.com/majd/ipatool/v2@v$IPATOOL_VERSION"
  # Go puts a build for another processor in a folder named after it.
  mkdir -p "$PREFIX/bin"
  find "$GOPATH/bin" -type f -name ipatool -exec cp {} "$PREFIX/bin/ipatool" \;
  cp "$GOMODCACHE/github.com/majd/ipatool/v2@v$IPATOOL_VERSION/LICENSE" "$SRC/ipatool-LICENSE"
}

# A step runs in a shell of its own (set -e does not reach into `if`).
run() { local name=$1; shift; step "$name" bash -euo pipefail -c "$(declare -f autotools openssl libzip ipatool); \"\$@\"" _ "$@"; }

build() { # arch
  export ARCH=$1 SRC=$WORK/$1 PREFIX=$WORK/$1/prefix IPATOOL_VERSION
  case $ARCH in
    arm64) export HOST=aarch64-apple-darwin GO_ARCH=arm64 ;;
    x86_64) export HOST=x86_64-apple-darwin GO_ARCH=amd64 ;;
  esac
  export PKG_CONFIG_LIBDIR=$PREFIX/lib/pkgconfig PKG_CONFIG_PATH=
  # What configure cannot find out without running a program for that processor.
  export ac_cv_func_malloc_0_nonnull=yes ac_cv_func_realloc_0_nonnull=yes
  export CC=clang CXX=clang++ CFLAGS="-O2 -arch $ARCH" CXXFLAGS="-O2 -arch $ARCH"
  local go_pid ssl_pid zip_pid mux_pid tss_pid
  run ipatool ipatool & go_pid=$!
  run openssl openssl & ssl_pid=$!
  run libzip libzip & zip_pid=$!
  run libplist autotools libplist --without-cython
  run libimobiledevice-glue autotools libimobiledevice-glue
  export libcurl_CFLAGS=" " libcurl_LIBS="-lcurl"
  run libusbmuxd autotools libusbmuxd & mux_pid=$!
  run libtatsu autotools libtatsu & tss_pid=$!
  wait_all $mux_pid $tss_pid $ssl_pid $zip_pid
  run libimobiledevice autotools libimobiledevice --without-cython
  LIBS=-lz run ideviceinstaller autotools ideviceinstaller
  wait_all $go_pid
}

echo "编译 / building: $ARCHS"
pids=()
for arch in $ARCHS; do (set -e; build "$arch") & pids+=($!); done
wait_all "${pids[@]}"

for tool in ipatool idevice_id ideviceinfo ideviceinstaller; do
  parts=()
  for arch in $ARCHS; do
    part=$WORK/$arch/prefix/bin/$tool
    [ "$tool" = ipatool ] || strip "$part"
    if otool -L "$part" | tail -n +2 | grep -vE '^\s+(/usr/lib/|/System/Library/)'; then
      echo "$tool 依赖了系统以外的库 / links a non-system library" >&2; exit 1
    fi
    [ "$(lipo -archs "$part")" = "$arch" ] || { echo "$tool: not built for $arch" >&2; exit 1; }
    vtool -show-build "$part" | grep -qE "(minos|version) $MACOSX_DEPLOYMENT_TARGET\$" ||
      { echo "$tool $arch: wrong minimum macOS" >&2; exit 1; }
    parts+=("$part")
  done
  lipo -create "${parts[@]}" -output "$WORK/$tool"
  codesign --force --sign - "$WORK/$tool" 2>/dev/null
  # Runs the half for this Mac's processor.
  "$WORK/$tool" --version >/dev/null
  install -m 755 "$WORK/$tool" "$OUT/$tool"
done

SRC=$WORK/${ARCHS%% *}
rm -f "$LICENSES"/*
cp "$SRC/ipatool-LICENSE" "$LICENSES/ipatool.txt"
for name in libplist libimobiledevice-glue libusbmuxd libtatsu libimobiledevice ideviceinstaller libzip openssl; do
  for file in COPYING COPYING.LESSER LICENSE LICENSE.txt; do
    if [ -f "$SRC/$name/$file" ]; then cp "$SRC/$name/$file" "$LICENSES/$name-${file%.txt}.txt"; fi
  done
done
echo "$STAMP" >"$VENDOR/stamp"
echo "完成 / done: $OUT ($ARCHS)"

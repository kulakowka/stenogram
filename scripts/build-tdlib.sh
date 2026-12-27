#!/usr/bin/env bash
# Builds static TDLib and OpenSSL at the commits pinned in tdlib.lock.
#
#   scripts/build-tdlib.sh [PREFIX]     default PREFIX: vendor/tdlib
#
# Needs: git, cmake, gperf, perl, a C++17 compiler. On macOS the Xcode command
# line tools bring everything except cmake (`brew install cmake`).
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
# shellcheck source=../tdlib.lock
source "$root/tdlib.lock"
export MACOSX_DEPLOYMENT_TARGET

prefix="${1:-$root/vendor/tdlib}"
mkdir -p "$prefix/lib"
prefix="$(cd "$prefix" && pwd)"
work="${STENOGRAM_BUILD_DIR:-$root/target/native}"
mkdir -p "$work"
jobs="${JOBS:-$(getconf _NPROCESSORS_ONLN)}"
stamp="$prefix/built-from"
want="tdlib=$TDLIB_COMMIT openssl=$OPENSSL_COMMIT macos=$MACOSX_DEPLOYMENT_TARGET"

if [ -f "$stamp" ] && [ "$(cat "$stamp")" = "$want" ]; then
  echo "TDLib $TDLIB_VERSION is already built in $prefix"
  exit 0
fi

fetch() { # url commit dir
  if [ ! -d "$3/.git" ]; then
    git init -q "$3"
    git -C "$3" remote add origin "$1"
  fi
  git -C "$3" fetch -q --depth 1 origin "$2"
  git -C "$3" checkout -q --detach "$2"
}

echo "==> OpenSSL $OPENSSL_VERSION"
fetch https://github.com/openssl/openssl "$OPENSSL_COMMIT" "$work/openssl"
(
  cd "$work/openssl"
  ./Configure no-shared no-apps no-docs no-tests no-legacy no-engine no-dso \
    --prefix="$work/openssl-out" --openssldir=/etc/ssl --libdir=lib
  make -j"$jobs" build_libs
  make install_dev
) > "$work/openssl.log" 2>&1 || { tail -50 "$work/openssl.log"; exit 1; }

echo "==> TDLib $TDLIB_VERSION (this takes a while)"
fetch https://github.com/tdlib/td "$TDLIB_COMMIT" "$work/td"
cmake -S "$work/td" -B "$work/td-build" \
  -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_OSX_DEPLOYMENT_TARGET="$MACOSX_DEPLOYMENT_TARGET" \
  -DOPENSSL_ROOT_DIR="$work/openssl-out" \
  -DOPENSSL_USE_STATIC_LIBS=TRUE \
  -DBUILD_TESTING=OFF > "$work/td-configure.log" 2>&1 \
  || { tail -50 "$work/td-configure.log"; exit 1; }
cmake --build "$work/td-build" --target tdjson_static --parallel "$jobs"

find "$work/td-build" -name 'libtd*.a' -exec cp {} "$prefix/lib/" \;
cp "$work/openssl-out/lib/libssl.a" "$work/openssl-out/lib/libcrypto.a" "$prefix/lib/"
mkdir -p "$prefix/licenses"
cp "$work/td/LICENSE_1_0.txt" "$prefix/licenses/TDLib-LICENSE_1_0.txt"
cp "$work/openssl/LICENSE.txt" "$prefix/licenses/OpenSSL-LICENSE.txt"
echo "$want" > "$stamp"
echo "==> done: $prefix"

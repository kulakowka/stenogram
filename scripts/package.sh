#!/usr/bin/env bash
# Builds the release archive for this Mac's architecture: dist/stenogram-macos-<arch>.tar.gz
# Needs scripts/build-tdlib.sh to have run, and jq.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
# shellcheck source=tdlib.lock
source tdlib.lock
export MACOSX_DEPLOYMENT_TARGET
tdlib="${TDLIB_DIR:-$root/vendor/tdlib}"
name="stenogram-macos-$(uname -m)"
stage="$root/dist/$name"

cargo build --release --locked
mkdir -p "$stage/licenses" "$stage/skills"
install -m 755 target/release/stenogram "$stage/stenogram"

# An ad-hoc signature, because there is no Apple Developer certificate yet. The
# hardened runtime stops other programs from loading code into this one.
codesign --force --sign - --options runtime --identifier stenogram "$stage/stenogram"
codesign --verify --strict "$stage/stenogram"

# The binary must run on a Mac without Homebrew.
libraries="$(otool -L "$stage/stenogram" | tail -n +2 | awk '{print $1}')"
if grep -vE '^(/usr/lib/|/System/Library/)' <<< "$libraries"; then
  echo "error: the binary depends on the libraries above, which other Macs do not have" >&2
  exit 1
fi
"$stage/stenogram" --version

cp LICENSE README.md README.ru.md "$stage/"
cp -R skills/stenogram "$stage/skills/"
cp "$tdlib"/licenses/* licenses/* "$stage/licenses/"
cargo metadata --format-version 1 --locked --filter-platform "$(rustc --print host-tuple)" \
  | jq -r '.packages[] | select(.source != null) | [.name, .manifest_path] | @tsv' \
  > dist/crates.tsv
while IFS=$'\t' read -r crate manifest; do
  for file in "$(dirname "$manifest")"/LICENSE*; do
    if [ -f "$file" ]; then cp "$file" "$stage/licenses/$crate-$(basename "$file")"; fi
  done
  if ! ls "$stage/licenses/$crate-"* > /dev/null 2>&1; then
    echo "error: no license text for $crate; add one to licenses/" >&2
    exit 1
  fi
done < dist/crates.tsv
rm dist/crates.tsv

cd dist
tar -czf "$name.tar.gz" "$name"
shasum -a 256 "$name.tar.gz" | tee "$name.tar.gz.sha256"

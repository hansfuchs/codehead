#!/bin/sh
# Package TARGET's release build as .tar.gz + .sha256: scripts/package.sh <version> <target>
set -eu
version=$1
target=$2
bin="target/$target/release/codehead"
[ -f "$bin" ] || { echo "package: $bin missing" >&2; exit 1; }
# a cross-compiled binary cannot run here: lipo + the version string check it, else a run of it
case "$target" in
  aarch64-apple-darwin) lipo -archs "$bin" | grep -qx arm64 && grep -aqF "$version" "$bin" || exit 1 ;;
  x86_64-apple-darwin) lipo -archs "$bin" | grep -qx x86_64 && grep -aqF "$version" "$bin" || exit 1 ;;
  *) "$bin" --version | grep -q "$version" ;;
esac
out="codehead-$version-$target.tar.gz"
tar -czf "$out" -C "$(dirname "$bin")" codehead
if command -v sha256sum >/dev/null 2>&1; then sha256sum "$out"; else shasum -a 256 "$out"; fi > "$out.sha256"
echo "$out"

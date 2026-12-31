#!/bin/bash
# Builds the Mac and Windows downloads into target/release-files/.
#
#   scripts/release.sh 1.0.0
#
# Needs what scripts/build-windows-on-mac.sh lists. The Mac package uses the
# mpv, ffmpeg, yt-dlp and deno that are installed with Homebrew.
set -e
version=${1:?usage: release.sh VERSION}
root=$(cd "$(dirname "$0")/.." && pwd)
out="$root/target/release-files"
config="{\"version\":\"$version\"}"

# Keep this computer's folder names out of what others download, and switch off
# updating from source, which only works where the source is.
export MOVIEBOX_SOURCE_DIR=/nonexistent
export CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS="--remap-path-prefix=$HOME=/build"
export CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS="--remap-path-prefix=$HOME=/build"

mkdir -p "$out"
(cd "$root/app" && CI=true APPLE_SIGNING_IDENTITY=- \
  npm run tauri build -- --bundles app,dmg --config "$config")
cp "$root/target/release/bundle/dmg/AniStream_${version}_aarch64.dmg" "$out/"

"$root/scripts/build-windows-on-mac.sh" --config "$config"
cp "$root/target/x86_64-pc-windows-msvc/release/bundle/nsis/AniStream_${version}_x64-setup.exe" "$out/"
ls -l "$out"

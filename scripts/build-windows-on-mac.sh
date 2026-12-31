#!/bin/bash
# Builds the Windows installer on a Mac.
#
# Needs: brew install rustup llvm makensis
#        rustup toolchain install stable -c llvm-tools -t x86_64-pc-windows-msvc
#        cargo install --locked cargo-xwin
# and libmpv-2.dll, yt-dlp.exe, deno.exe and ffprobe.exe in app/src-tauri/lib/.
#
# cargo-xwin downloads Microsoft's C runtime and Windows SDK, which are under
# Microsoft's license: https://go.microsoft.com/fwlink/?LinkId=2086102
set -e
cd "$(dirname "$0")/../app"
export PATH="/opt/homebrew/opt/rustup/bin:/opt/homebrew/opt/llvm/bin:$HOME/.cargo/bin:$PATH"
export RUSTUP_TOOLCHAIN=stable
# makensis crashes with std::bad_alloc when the locale is not set.
export LC_ALL=en_US.UTF-8
# The project links the C runtime statically already (.cargo/config.toml);
# Tauri's own setting for it clashes with that when cross-compiling.
npm run tauri build -- --runner cargo-xwin --target x86_64-pc-windows-msvc \
  --config '{"build":{"windows":{"staticVCRuntime":false}}}' "$@"

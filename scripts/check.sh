#!/usr/bin/env bash
# 本地门禁：与 .github/workflows/rust_ci.yml 的三条命令保持一致。
# 用法（仓库根目录）：bash scripts/check.sh
set -euo pipefail

export PATH="/c/Users/qingzhixing/.rustup/toolchains/esp/xtensa-esp-elf/bin:/c/Users/qingzhixing/.rustup/toolchains/esp/xtensa-esp32-elf-clang/esp-clang/bin:$PATH"
export LIBCLANG_PATH="C:/Users/qingzhixing/.rustup/toolchains/esp/xtensa-esp32-elf-clang/esp-clang/bin"

echo "== toolchain"
rustc --version
cargo clippy --version

echo "== cargo fmt --all -- --check"
cargo fmt --all -- --check

echo "== cargo clippy --all-features --workspace -- -D warnings"
cargo clippy --all-features --workspace -- -D warnings

echo "== cargo build"
cargo build

echo "== all gates passed"

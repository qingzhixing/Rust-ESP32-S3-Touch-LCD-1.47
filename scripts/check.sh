#!/usr/bin/env bash
# 本地门禁：fmt → clippy -D warnings → build（仓库唯一门禁，2026-12-10 起不再有云端 CI）。
# 用法（仓库根目录）：bash scripts/check.sh
set -euo pipefail

export PATH="/c/Users/qingzhixing/.rustup/toolchains/esp/xtensa-esp-elf/bin:/c/Users/qingzhixing/.rustup/toolchains/esp/xtensa-esp32-elf-clang/esp-clang/bin:$PATH"
# 不要在这里设置 LIBCLANG_PATH：Windows 用户变量已指向 esp-clang 的 libclang.dll，
# 覆盖它与编辑器里的 cargo 不一致，会改变构建脚本指纹 → LVGL 全量重编（PROJECT-NOTES §6 第 14 条）。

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

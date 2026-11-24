#!/usr/bin/env bash
# 重新生成 flutter_rust_bridge 绑定（rust/src/api/**  ->  lib/src/rust/**）
#
# 为什么要在别的目录跑：
#   frb 的代码生成依赖 `cargo expand`，它在 UNC 路径（本仓库所在的 Z:\ 是 SMB 共享）
#   上会拿到 \\?\UNC\... 前缀直接失败。所以这里把源码同步到本地盘的工作副本、
#   生成后只把产物拷回，源码始终以仓库为准（不双向同步，避免本地副本被误改）。
#
# 用法： bash tooling/gen-bindings.sh
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WORK="${FRB_WORK_DIR:-C:/dev/frbwork}"
WORK_POSIX="/c/dev/frbwork"

# 工具链按项目约定集中在 tools 下，需要注入 PATH 才能找到 frb / cargo
if ! command -v flutter_rust_bridge_codegen >/dev/null 2>&1; then
  for candidate in \
    "$REPO_ROOT/../../.workbuddy/skills/local-toolchain/scripts/toolchain-env.sh" \
    "/z/software/conding/project/.workbuddy/skills/local-toolchain/scripts/toolchain-env.sh"; do
    if [ -f "$candidate" ]; then
      # 环境脚本会读 $1（判断 --check），在 set -u 下会因未定义变量退出，这里临时放宽
      set +u
      # shellcheck disable=SC1090
      source "$candidate" >/dev/null 2>&1
      set -u
      break
    fi
  done
fi
command -v flutter_rust_bridge_codegen >/dev/null 2>&1 || {
  echo "找不到 flutter_rust_bridge_codegen，请先注入工具链环境" >&2
  exit 1
}

echo "==> 同步 Rust 源码到本地工作副本 $WORK"
mkdir -p "$WORK_POSIX/rust" "$WORK_POSIX/lib"
rm -rf "$WORK_POSIX/rust/src" "$WORK_POSIX/rust/core-note" "$WORK_POSIX/rust/note-cli"
cp -r "$REPO_ROOT/rust/src" "$REPO_ROOT/rust/core-note" "$REPO_ROOT/rust/note-cli" "$WORK_POSIX/rust/"
cp "$REPO_ROOT/rust/Cargo.toml" "$WORK_POSIX/rust/Cargo.toml"

# codegen 需要一个可识别的 dart package，否则报 "Fail to detect dart package"
cat > "$WORK_POSIX/pubspec.yaml" <<'YAML'
name: landc_note
environment:
  sdk: ">=3.3.0 <4.0.0"
dependencies:
  flutter:
    sdk: flutter
  flutter_rust_bridge: 2.13.0
  ffi: ^2.1.0
YAML

cat > "$WORK_POSIX/flutter_rust_bridge.yaml" <<'YAML'
rust_input: crate::api
rust_root: rust/
dart_output: lib/src/rust
YAML

echo "==> 生成绑定"
cd "$WORK_POSIX"
# cargo expand 在 windows-gnu 下需要完整 mingw 的 dlltool/ld
export PATH="/z/software/conding/tools/sdk/mingw64/bin:$PATH"
flutter_rust_bridge_codegen generate

echo "==> 拷回产物"
mkdir -p "$REPO_ROOT/lib/src/rust"
cp -r "$WORK_POSIX/lib/src/rust/." "$REPO_ROOT/lib/src/rust/"
cp "$WORK_POSIX/rust/src/frb_generated.rs" "$REPO_ROOT/rust/src/frb_generated.rs"

echo "==> 完成"
echo "    rust/src/frb_generated.rs"
echo "    lib/src/rust/**"

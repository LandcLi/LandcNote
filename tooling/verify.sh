#!/usr/bin/env bash
# 一条命令验证「一份 core、三端一致」有没有被改坏。
#
# 用法：
#   bash tooling/verify.sh           # 全量：Rust 测试 + Flutter 静态检查 + APK ABI 校验
#   bash tooling/verify.sh --fast    # 跳过 flutter analyze（SMB 网络盘上它要跑几分钟）
#
# 与 CI（.github/workflows/ci.yml）的关系：
#   CI 跑第 1、2 项（Linux 上很快）；第 3 项只能在本机跑，因为要有一个真出过的包。
#
# 为什么需要它：核心约束是「领域规则只有一份实现，三端共用」。这条约束很容易被
# 一次「顺手在 Dart 里写个本地过滤」悄悄破坏，而单测、静态检查都发现不了 ——
# 所以把三类证据固定成一条命令，别靠记性。
set -uo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
FAST=0
for arg in "$@"; do
  case "$arg" in
    --fast) FAST=1 ;;
    -h | --help)
      awk 'NR>1 && /^set -uo/ {exit} NR>1 {sub(/^# ?/, ""); print}' "${BASH_SOURCE[0]}"
      exit 0
      ;;
    *)
      echo "未知参数：$arg（可用：--fast）" >&2
      exit 2
      ;;
  esac
done

# 工具链（flutter / cargo 都在项目外的统一落位里）
if [ -f "/z/software/conding/project/.workbuddy/skills/local-toolchain/scripts/toolchain-env.sh" ]; then
  set +u
  # shellcheck disable=SC1091
  source "/z/software/conding/project/.workbuddy/skills/local-toolchain/scripts/toolchain-env.sh" >/dev/null 2>&1
  set -u
fi

PASS=()
FAIL=()
SKIP=()

heading() {
  printf '\n\033[1m==> %s\033[0m\n' "$1"
}

# ---------- 1. Rust core 测试 ----------
heading "Rust 测试（core-note / FFI / CLI）"
OUT="$(cd "$REPO_ROOT/rust" && cargo test --workspace --locked 2>&1)"
RC=$?
printf '%s\n' "$OUT" | tail -25
if [ "$RC" -eq 0 ]; then
  PASS+=("Rust 测试")
else
  FAIL+=("Rust 测试")
fi

# ---------- 2. Flutter 静态检查 ----------
if [ "$FAST" -eq 1 ]; then
  heading "Flutter 静态检查（--fast 跳过）"
  SKIP+=("Flutter analyze")
else
  heading "Flutter 静态检查（SMB 上偏慢，急用时加 --fast 跳过）"
  # info 级的既有提示不算失败，warning / error 才算
  OUT="$(cd "$REPO_ROOT" && flutter analyze --no-fatal-infos 2>&1)"
  RC=$?
  printf '%s\n' "$OUT" | tail -15
  if [ "$RC" -eq 0 ]; then
    PASS+=("Flutter analyze")
  else
    FAIL+=("Flutter analyze")
  fi
fi

# ---------- 3. 出包 ABI 校验 ----------
# 目的：arm64 与 x86_64 各自都必须带 Rust 库；armeabi-v7a 必须不出现
# （cargokit 把 libnote_ffi.so 直接写进 jniLibs，flutter 的 --target-platform 管不到它）。
heading "APK ABI 校验"
LATEST_APK="$(ls -1t "$REPO_ROOT"/dist/*.apk 2>/dev/null | head -1)"
if [ -z "$LATEST_APK" ]; then
  echo "    dist/ 下没有 APK，跳过（先跑 bash tooling/build-android.sh）"
  SKIP+=("APK ABI 校验")
else
  echo "    检查：${LATEST_APK#"$REPO_ROOT/"}"
  LIBS="$(unzip -l "$LATEST_APK" 2>/dev/null | awk '/lib\/.*\.so$/ {print $4}')"
  BAD=""
  case "$LIBS" in
    *armeabi-v7a*) BAD="出现了 armeabi-v7a（该 ABI 没有 Rust 库，装上会崩）" ;;
  esac
  for abi in arm64-v8a x86_64; do
    case "$LIBS" in
      *"lib/$abi/libnote_ffi.so"*) ;;
      *) BAD="${BAD:+$BAD；}缺少 lib/$abi/libnote_ffi.so" ;;
    esac
  done
  if [ -z "$BAD" ]; then
    echo "    arm64-v8a / x86_64 均带 libnote_ffi.so，无 armeabi-v7a ✓"
    PASS+=("APK ABI 校验")
  else
    echo "    ✗ $BAD"
    FAIL+=("APK ABI 校验")
  fi
fi

# ---------- 汇总 ----------
printf '\n\033[1m---- 汇总 ----\033[0m\n'
printf '  通过 %d 项：%s\n' "${#PASS[@]}" "${PASS[*]:-—}"
if [ "${#SKIP[@]}" -gt 0 ]; then
  printf '  跳过 %d 项：%s\n' "${#SKIP[@]}" "${SKIP[*]}"
fi
if [ "${#FAIL[@]}" -gt 0 ]; then
  printf '  \033[31m失败 %d 项：%s\033[0m\n' "${#FAIL[@]}" "${FAIL[*]}"
  printf '\n注意：本脚本不覆盖真机行为（G1），也不覆盖桌面端 UI。\n'
  exit 1
fi
printf '  \033[32m全部通过\033[0m（真机行为仍不在覆盖范围内，见 HANDOVER.md G1）\n'

#!/usr/bin/env bash
# 一条命令验证「一份 core、三端一致」有没有被改坏。
#
# 用法：
#   bash tooling/verify.sh                  # 全量
#   bash tooling/verify.sh --fast           # 跳过 flutter analyze（SMB 网络盘上它会卡死）
#   bash tooling/verify.sh --allow-partial  # 有未覆盖项时也返回 0（给脚本/CI 之外的自动化用）
#
# 退出码（三态，不要只看「有没有报错」）：
#   0  全部通过，且没有未覆盖项 —— 本机结论完整
#   1  有失败项
#   2  没有失败，但有未覆盖项 —— 本机结论不完整，需 CI 补
#
# 为什么是三态：这个项目最贵的错误是把「写了」当成「验了」。脚本如果只有
# 成功/失败两态，那么「本机跑不了的检查」就会被悄悄算成通过。2 就是那个
# 「我没验，别说我验了」的出口。
#
# 与 CI（.github/workflows/ci.yml）的关系：
#   CI 跑第 1、2 项（Linux 上很快）；第 3 项只能在本机跑，因为要有一个真出过的包。
#
# 本机限制（2026-11-28 实测，有证据）：`flutter analyze` 会打印
# "Analyzing LandcNote..." 与 analysis server 的 LSP 握手结果之后再无输出，
# 7 分钟时被 SIGTERM（143）杀掉 —— 不是慢，是卡死（Z: 是网络盘）。
# 所以第 2 步带超时，超时后用 `dart analyze` 代跑，并**明确标注为代跑**，
# 绝不当成 `flutter analyze` 通过。
set -uo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
FAST=0
ALLOW_PARTIAL=0
for arg in "$@"; do
  case "$arg" in
    --fast) FAST=1 ;;
    --allow-partial) ALLOW_PARTIAL=1 ;;
    -h | --help)
      awk 'NR>1 && /^set -uo/ {exit} NR>1 {sub(/^# ?/, ""); print}' "${BASH_SOURCE[0]}"
      exit 0
      ;;
    *)
      echo "未知参数：$arg（可用：--fast / --allow-partial）" >&2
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
UNCOVERED=()
NOTES=()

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
ANALYZE_TIMEOUT="${VERIFY_ANALYZE_TIMEOUT:-300}"
if [ "$FAST" -eq 1 ]; then
  heading "Flutter 静态检查（--fast 跳过）"
  UNCOVERED+=("Flutter analyze（--fast 跳过）")
else
  heading "Flutter 静态检查（超时 ${ANALYZE_TIMEOUT}s；超时即视为本机不可用）"
  OUT="$(cd "$REPO_ROOT" && timeout "$ANALYZE_TIMEOUT" flutter analyze --no-pub --no-fatal-infos 2>&1)"
  RC=$?
  printf '%s\n' "$OUT" | tail -8
  if [ "$RC" -eq 0 ]; then
    PASS+=("Flutter analyze")
  elif [ "$RC" -eq 124 ]; then
    # 卡死：用 dart analyze 代跑，但结论必须标成「代跑」。
    # 注意上面若有 "Unable to determine engine version" / "Unable to find git in
    # your PATH"，那是启动阶段被 SIGTERM 打断的假象 —— 换 6s 超时就什么都不打，
    # 不是环境缺 git、也不是缺 engine。别顺着这两句去查环境。
    echo "    flutter analyze 在 ${ANALYZE_TIMEOUT}s 内无结果（卡死），改用 dart analyze 代跑…"
    SUB="$(cd "$REPO_ROOT" && dart analyze 2>&1)"
    SRC=$?
    printf '%s\n' "$SUB" | tail -8
    if [ "$SRC" -eq 0 ]; then
      UNCOVERED+=("Flutter analyze（本机卡死，dart analyze 代跑通过）")
      NOTES+=("analyze 口径：本机结论来自 dart analyze，CI 用的是 flutter analyze，两者不完全等价")
    else
      FAIL+=("Flutter analyze（dart analyze 代跑报错）")
    fi
  else
    FAIL+=("Flutter analyze")
  fi
fi

# ---------- 3. 出包 ABI 校验 ----------
# 目的：arm64 与 x86_64 各自都必须带 Rust 库；armeabi-v7a 必须不出现
# （cargokit 把 libnote_ffi.so 直接写进 jniLibs，flutter 的 --target-platform 管不到它）。
#
# 只认 tooling/build-apk.sh 的产物，**不回退到 dist/ 里的历史归档包**：
# 那些包是旧构建流程留下的，不含后续修复，拿它校验会得出「ABI 全对」的假绿，
# 而实际被测的代码早就换了（2026-11-28 的真实教训：dist/ 里躺着一个 11-25 的包）。
heading "APK ABI 校验（只认 build 输出）"
APK="$REPO_ROOT/build/app/outputs/flutter-apk/app-debug.apk"
if [ ! -f "$APK" ]; then
  echo "    build/app/outputs/flutter-apk/app-debug.apk 不存在"
  echo "    先跑：bash tooling/build-apk.sh（本机 dl.google.com 不通时只能换机器出包）"
  UNCOVERED+=("APK ABI 校验（没有 build 产物）")
else
  REL="${APK#"$REPO_ROOT"/}"
  SIZE="$(stat -c %s "$APK" 2>/dev/null || echo '?')"
  MTIME="$(stat -c %y "$APK" 2>/dev/null | cut -d'.' -f1)"
  SHA="$(sha256sum "$APK" | cut -d' ' -f1)"
  echo "    文件：$REL"
  echo "    大小：$SIZE bytes"
  echo "    构建：$MTIME"
  echo "    sha256：$SHA"

  # 产物是否早于源码：只提示，不判失败（改注释也会命中，判失败会误伤）。
  NEWER="$(find "$REPO_ROOT/lib" "$REPO_ROOT/rust" -newer "$APK" \
    \( -name '*.dart' -o -name '*.rs' \) 2>/dev/null | head -5)"
  if [ -n "$NEWER" ]; then
    echo "    注意：以下源码比这个包新，包可能不代表当前代码 ——"
    printf '%s\n' "$NEWER" | sed 's/^/      /'
    NOTES+=("APK 早于部分源码，若要用它下结论请先确认是否需重出包")
  fi

  LIBS="$(unzip -l "$APK" 2>/dev/null | awk '/lib\/.*\.so$/ {print $4}')"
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
if [ "${#UNCOVERED[@]}" -gt 0 ]; then
  printf '  \033[33m未覆盖 %d 项：%s\033[0m\n' "${#UNCOVERED[@]}" "${UNCOVERED[*]}"
fi
if [ "${#NOTES[@]}" -gt 0 ]; then
  printf '  口径说明：\n'
  for n in "${NOTES[@]}"; do printf '    - %s\n' "$n"; done
fi
printf '  （真机行为不在本脚本覆盖范围内，见 G1 的 V01–V17）\n'

if [ "${#FAIL[@]}" -gt 0 ]; then
  printf '  \033[31m失败 %d 项：%s\033[0m\n' "${#FAIL[@]}" "${FAIL[*]}"
  exit 1
fi
if [ "${#UNCOVERED[@]}" -gt 0 ]; then
  printf '  \033[33m没有失败，但结论不完整 —— 上面 %d 项本机没验到\033[0m\n' "${#UNCOVERED[@]}"
  if [ "$ALLOW_PARTIAL" -eq 1 ]; then
    exit 0
  fi
  exit 2
fi
printf '  \033[32m全部通过\033[0m（本机可验的项已全部覆盖）\n'

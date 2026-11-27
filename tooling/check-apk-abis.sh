#!/usr/bin/env bash
# 校验 APK 的 ABI 完整性。
#
# 为什么需要它：Flutter 的 `--target-platform` 只决定「引擎包（libflutter.so）」，
# 而 Rust 的 libnote_ffi.so 由 cargokit 按 landcnoteAbis 编，两者不同步就会出现
# 「某个 ABI 目录里只有一半 .so」的半残包 —— 装上去启动即崩，而且从文件名看不出来。
#
# 用法：
#   bash tooling/check-apk-abis.sh build/app/outputs/flutter-apk/app-debug.apk
#   bash tooling/check-apk-abis.sh --expect arm64-v8a app.apk     # 只要一个 ABI 时
#
# 退出码 0 表示通过，1 表示不通过。
set -uo pipefail

EXPECT="arm64-v8a x86_64"
APK=""

while [ $# -gt 0 ]; do
  case "$1" in
    --expect)
      shift
      EXPECT="$1"
      ;;
    -h | --help)
      awk 'NR>1 && /^set -uo/ {exit} NR>1 {sub(/^# ?/, ""); print}' "${BASH_SOURCE[0]}"
      exit 0
      ;;
    *) APK="$1" ;;
  esac
  shift
done

[ -n "$APK" ] && [ -f "$APK" ] || {
  echo "用法：bash tooling/check-apk-abis.sh [--expect \"abi1 abi2\"] <apk>" >&2
  exit 2
}

command -v unzip >/dev/null 2>&1 || {
  echo "需要 unzip" >&2
  exit 2
}

LIST="$(unzip -l "$APK" 2>/dev/null | awk '{print $4}' | grep -E '^lib/[^/]+/lib[^/]+\.so$' || true)"

echo "== $APK"
printf '%s\n' "$LIST" | sed '/^$/d' | sed 's/^/   /'

FAIL=0

for abi in $EXPECT; do
  for so in libflutter.so libnote_ffi.so; do
    if printf '%s\n' "$LIST" | grep -qx "lib/$abi/$so"; then
      echo "  [ok]   lib/$abi/$so"
    else
      echo "  [缺失] lib/$abi/$so   ← 这个 ABI 装上去会启动即崩"
      FAIL=1
    fi
  done
done

# armeabi-v7a 刻意不支持：没有编 Rust 库
if printf '%s\n' "$LIST" | grep -q '^lib/armeabi-v7a/'; then
  echo "  [多余] lib/armeabi-v7a/ 存在 —— 该 ABI 没有 libnote_ffi.so，纯属体积，且违反文档 5.4"
  FAIL=1
fi

if [ "$FAIL" -eq 0 ]; then
  echo "== 通过：$EXPECT 两套 .so 齐全，无 armeabi-v7a"
else
  echo "== 不通过：按上面的缺失项重修构建参数（--target-platform 与 landcnoteAbis 必须一致）"
fi
exit "$FAIL"

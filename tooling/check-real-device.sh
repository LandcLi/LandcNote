#!/usr/bin/env bash
# 判定接入的 Android 设备够不够格跑 G1 的 Q1。
#
# 为什么需要它：R01 和 R02 都是在 x86_64 模拟器上跑完的，只靠人工去看
# `ro.kernel.qemu` 才发现 —— 这个数字混在一堆 getprop 里很容易漏。
# 而且「真机但 ABI 是 arm64 以外」也会让 Q1 的结论失效，同样需要拦。
#
# 判据（三个来源任一命中即判为模拟器，因为 OEM 会改其中某几个）：
#   ro.kernel.qemu=1 / ro.build.characteristics 含 emulator / ro.hardware 是 ranchu|goldfish
#
# 用法：
#   bash tooling/check-real-device.sh                # 检查所有在线设备
#   bash tooling/check-real-device.sh <serial>       # 只检查指定设备
#
# 退出码：0 = 至少有一台合格的 arm64 物理设备；1 = 没有；2 = 环境问题（adb 缺失等）。
set -uo pipefail

ADB="${ADB:-adb}"
command -v "$ADB" >/dev/null 2>&1 || {
  echo "找不到 adb（可用 ADB=/path/to/adb 指定）" >&2
  exit 2
}

WANT="${1:-}"

mapfile -t DEVICES < <("$ADB" devices | awk 'NR>1 && $2=="device"{print $1}')
if [ "${#DEVICES[@]}" -eq 0 ]; then
  echo "没有在线设备：adb devices 为空。" >&2
  echo "提示：真机需要开 USB 调试并授权本机；授权弹窗没点过的话这里就是空的。" >&2
  exit 1
fi

PASS=0

for serial in "${DEVICES[@]}"; do
  if [ -n "$WANT" ] && [ "$serial" != "$WANT" ]; then
    continue
  fi

  get() { "$ADB" -s "$serial" shell getprop "$1" 2>/dev/null | tr -d '\r\n'; }

  qemu="$(get ro.kernel.qemu)"
  abi="$(get ro.product.cpu.abi)"
  chars="$(get ro.build.characteristics)"
  hw="$(get ro.hardware)"
  model="$(get ro.product.model)"

  echo "== $serial  ($model)"
  echo "   ro.kernel.qemu           = ${qemu:-<空>}"
  echo "   ro.product.cpu.abi       = ${abi:-<空>}"
  echo "   ro.build.characteristics = ${chars:-<空>}"
  echo "   ro.hardware              = ${hw:-<空>}"

  is_emu=0
  [ "$qemu" = "1" ] && is_emu=1
  case "$chars" in *emulator*) is_emu=1 ;; esac
  case "$hw" in *ranchu* | *goldfish*) is_emu=1 ;; esac

  if [ "$is_emu" -eq 1 ]; then
    echo "   => 模拟器。不能用于 Q1 —— 请如实记 NOT_RUN，不要用它冒充真机。"
    continue
  fi

  if [ "$abi" != "arm64-v8a" ]; then
    echo "   => 物理设备，但 ABI 是「${abi}」而非 arm64-v8a。"
    echo "      Q1 验的是 arm64 的 .so 能否加载，换 ABI 就没意义了。"
    continue
  fi

  echo "   => 合格：arm64 物理设备，可用于 Q1。"
  PASS=1
done

echo
if [ "$PASS" -eq 1 ]; then
  echo "== 有可用的 arm64 真机。下一步：bash tooling/build-apk.sh，然后跑 V01-V17。"
  exit 0
fi

echo "== 没有可用的 arm64 真机。" >&2
echo "Q1 记为 NOT_RUN 并说明原因；Q2/Q3 不受影响，照常进行。" >&2
exit 1

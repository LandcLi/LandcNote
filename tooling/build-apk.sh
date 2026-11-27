#!/usr/bin/env bash
# 一条命令出「能装真机」的 debug APK，并在出包后立刻校验 ABI。
#
# 为什么需要它：出包本身只有一条命令，但 R02 踩过一个很隐蔽的坑 ——
# `build/` 里若残留上一轮全 ABI 构建的 `armeabi-v7a/libnote_ffi.so`，
# 增量构建会把它合并进新包，check-apk-abis.sh 直接判定不通过。
# 这个错误看起来像「ABI 参数又给错了」，实际只是旧产物没清，很容易白查半天。
#
# 用法：
#   bash tooling/build-apk.sh
#
# 依赖：pub 缓存已就绪（`flutter pub get` 过）、Gradle 依赖已落盘。
set -euo pipefail

cd "$(dirname "$0")/.."

APK=build/app/outputs/flutter-apk/app-debug.apk

echo "==> 1/3 清理 build/ 下残留的 armeabi-v7a"
# -prune 阻止 find 进入已删目录；build/ 不存在时也不算失败。
find build -type d -name armeabi-v7a -prune -print -exec rm -rf {} + 2>/dev/null || true

echo "==> 2/3 flutter build apk（--target-platform 与 landcnoteAbis 必须成对）"
# 只给 --target-platform 而不带 x64/arm64 的对应关系，会出「某 ABI 目录只有一半 .so」
# 的半残包，装上即崩且从文件名看不出来。
flutter build apk --debug --target-platform android-arm64,android-x64

echo "==> 3/3 校验 ABI"
bash tooling/check-apk-abis.sh "$APK"

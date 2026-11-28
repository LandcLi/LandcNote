#!/usr/bin/env bash
# 一条命令出「能装真机」的 debug APK，并在出包后立刻校验 ABI。
#
# 为什么需要它：出包本身只有一条命令，但 R02 踩过一个很隐蔽的坑 ——
# `build/` 里若残留上一轮全 ABI 构建的 `armeabi-v7a/libnote_ffi.so`，
# 增量构建会把它合并进新包，check-apk-abis.sh 直接判定不通过。
# 这个错误看起来像「ABI 参数又给错了」，实际只是旧产物没清，很容易白查半天。
#
# 用法：
#   bash tooling/build-apk.sh                    # 常规
#   bash tooling/build-apk.sh --allow-network-drive   # 明知在网络盘上仍要试
#
# 依赖：pub 缓存已就绪（`flutter pub get` 过）、Gradle 依赖已落盘。
#
# 2026-11-28 新增一条硬约束：**本项目不能在映射网络盘上做零构建。**
# Z: 是 \\TRUENAS\landc0 的映射盘，Flutter 对网络盘文件返回 \\?\UNC\... 形式的
# 规范路径；这种路径写进 depfile（flutter_build.d）后会被 Makefile 的转义规则
# 吃掉一层反斜杠，塌成盘根 \。于是 Gradle 认为 compileFlutterBuildDebug 的输出
# 是整个 Z:\，任何读 Z 盘文件的任务都变成「用了别人产物却没声明依赖」，而
# Gradle 9 对这条是硬失败 —— 一次零构建报 6 个 task 失败，报错位置横跨
# SDK 的 android.jar、pub 缓存里的插件源码和本地中间产物，看着像 ABI/版本问题。
# 增量构建不触发（task UP-TO-DATE 不做校验），所以这个坑平时藏着，清一次
# build/ 就爆。实测在本地盘构建 8m25s 通过，项目配置一行未改。
set -euo pipefail

cd "$(dirname "$0")/.."

ALLOW_NETWORK=0
for arg in "$@"; do
  case "$arg" in
    --allow-network-drive) ALLOW_NETWORK=1 ;;
    *)
      echo "未知参数：$arg（可用：--allow-network-drive）" >&2
      exit 2
      ;;
  esac
done

# ---------- 0/4 工具链 ----------
# 不注入的话 Cargokit 会报 "rustup not found in PATH"，并连带产生 5 个误导性的
# Gradle 校验错误 —— 那些是次生现象，不是根因（R05 实测）。
if [ -f "/z/software/conding/project/.workbuddy/skills/local-toolchain/scripts/toolchain-env.sh" ]; then
  set +u
  # shellcheck disable=SC1091
  source "/z/software/conding/project/.workbuddy/skills/local-toolchain/scripts/toolchain-env.sh" >/dev/null 2>&1
  set -u
fi

# ---------- 网络盘闸门 ----------
WIN_PWD="$(pwd -W 2>/dev/null || pwd)"
DRIVE="$(printf '%s' "$WIN_PWD" | cut -c1-3)"   # 形如 "Z:/"
if [ "$ALLOW_NETWORK" -eq 0 ] && net use 2>/dev/null | awk -v d="$(printf '%s' "$DRIVE" | tr -d '/')" \
    '{for (i=1;i<=NF;i++) if ($i==d && substr($(i+1),1,2)=="\\\\") f=1} END{exit(f?0:1)}'; then
  cat >&2 <<'EOF'
[拒绝] 当前目录在映射网络盘上，零构建必然失败（Gradle 9 硬校验，非环境抽风）。

  成因：Flutter 对网络盘文件返回 \\?\UNC\... 规范路径，写进 depfile 后被
        Makefile 转义规则吃掉一层反斜杠，塌成盘根，于是 Gradle 认为
        compileFlutterBuildDebug 的输出是整个盘符，所有读该盘的任务都
        变成「未声明依赖」。

  解法（代码一行不改，只是换个盘构建）：
    robocopy <仓库> C:\note-build /E /XD build .git .dart_tool
    cd C:/note-build && flutter pub get --offline
    flutter build apk --debug --target-platform android-arm64,android-x64
    cp C:/note-build/build/app/outputs/flutter-apk/app-debug.apk <仓库>/build/app/outputs/flutter-apk/

  确实要在这里试：bash tooling/build-apk.sh --allow-network-drive
EOF
  exit 3
fi

APK=build/app/outputs/flutter-apk/app-debug.apk

echo "==> 1/4 清理 build/ 下残留的 armeabi-v7a"
# -prune 阻止 find 进入已删目录；build/ 不存在时也不算失败。
find build -type d -name armeabi-v7a -prune -print -exec rm -rf {} + 2>/dev/null || true

echo "==> 2/4 flutter build apk（--target-platform 与 landcnoteAbis 必须成对）"
# 只给 --target-platform 而不带 x64/arm64 的对应关系，会出「某 ABI 目录只有一半 .so」
# 的半残包，装上即崩且从文件名看不出来。
flutter build apk --debug --target-platform android-arm64,android-x64

echo "==> 3/4 校验 ABI"
bash tooling/check-apk-abis.sh "$APK"

echo "==> 4/4 指纹（派工单里要写的三样）"
echo "    大小：$(stat -c %s "$APK") bytes"
echo "    sha256：$(sha256sum "$APK" | cut -d' ' -f1)"
echo "    构建：$(stat -c %y "$APK" | cut -d'.' -f1)"

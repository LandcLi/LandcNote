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
#   bash tooling/build-apk.sh --local-disk       # 在网络盘上：自动复制到本地盘构建，出包后删掉副本
#   bash tooling/build-apk.sh --local-disk --dry-run   # 只看它会做什么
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
LOCAL_DISK=0
DRY_RUN=0
LOCAL_DISK_DIR="C:\\note-build"
for arg in "$@"; do
  case "$arg" in
    --allow-network-drive) ALLOW_NETWORK=1 ;;
    --local-disk) LOCAL_DISK=1 ;;
    --dry-run) DRY_RUN=1 ;;
    --local-disk-dir=*) LOCAL_DISK_DIR="${arg#*=}" ;;
    *)
      echo "未知参数：$arg（可用：--local-disk / --local-disk-dir=<路径> / --dry-run / --allow-network-drive）" >&2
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

# ---------- pub 源覆盖 ----------
# toolchain-env.sh 把 PUB_HOSTED_URL 钉在 pub.flutter-io.cn。该镜像不可达时，
# Cargokit 对 build_tool 调的是 `dart pub get`（**不带** --offline），会以
# "Proxy failed to establish tunnel (502)" 失败，然后：
#   Error: Couldn't resolve the package 'build_tool'
#   Bad state: Generating kernel failed!
# 后果很隐蔽 —— rust 库根本没编译，Gradle 却照常打印 "Built app-debug.apk"，
# 直到出包后的 ABI 校验才暴露 libnote_ffi.so 缺失（2026-12-04 实测）。
# 这里不写死备选源，只允许外部显式指定，免得在正常环境里悄悄换了源。
if [ -n "${PUB_HOSTED_URL_OVERRIDE:-}" ]; then
  export PUB_HOSTED_URL="$PUB_HOSTED_URL_OVERRIDE"
  echo "==> pub 源覆盖为 $PUB_HOSTED_URL（PUB_HOSTED_URL_OVERRIDE）"
fi

# ---------- 网络盘闸门 ----------
WIN_PWD="$(pwd -W 2>/dev/null || pwd)"
DRIVE="$(printf '%s' "$WIN_PWD" | cut -c1-3)"   # 形如 "Z:/"
ON_NETWORK=0
if net use 2>/dev/null | awk -v d="$(printf '%s' "$DRIVE" | tr -d '/')" \
    '{for (i=1;i<=NF;i++) if ($i==d && substr($(i+1),1,2)=="\\\\") f=1} END{exit(f?0:1)}'; then
  ON_NETWORK=1
fi

APK=build/app/outputs/flutter-apk/app-debug.apk

# ---------- 本地盘构建（出包后必删副本）----------
# 这段原来只是印在报错里的一段操作说明。2026-11-29 发现照着手打会留下 5.4 GB
# 副本（构建产物 + .dart_tool + pub 缓存符号链接），而没人会记得回来删 ——
# C 盘因此从 40 GB 掉到 5 GB。**写在报错里的操作步骤没人清理，所以做成一条命令。**
if [ "$ON_NETWORK" -eq 1 ] && [ "$LOCAL_DISK" -eq 1 ]; then
  WORK="$LOCAL_DISK_DIR"
  # sed 要把 C:\note-build 转成 /c/note-build：正则里匹配「一个反斜杠」得写 \\
  WORK_U="$(printf '%s' "$WORK" | sed 's|\\|/|g; s|^\([A-Za-z]\):|/\L\1|')"
  # robocopy 不认正斜杠路径，源目录转成 Windows 形式
  SRC_W="$(cygpath -w "$WIN_PWD" 2>/dev/null || printf '%s' "$WIN_PWD" | sed 's|/|\\|g')"

  cleanup() {
    # 无论构建成功、失败还是被 Ctrl-C 打断，副本都要走。这是这段存在的唯一理由。
    [ -d "$WORK_U" ] || return 0
    # **先离开这个目录**：脚本后面会 cd 进副本构建，而 Windows 不允许删除当前工作
    # 目录 —— 于是 rm -rf 把里面清空、顶层目录却留下来，日志只报一句「删不净」。
    # 2026-11-29 实测三次都是这么失败的，前两次我以为是杀软占用。
    cd "$WIN_PWD" 2>/dev/null || cd / 2>/dev/null || true
    # 不做 chmod -R：十万个文件遍历一遍要几分钟，而对删除几乎没帮助
    # （Gradle 的产物不是只读的）。真遇到只读文件，rm 会报错并在下面被看见。
    for _ in 1 2 3; do
      [ -d "$WORK_U" ] || break
      rm -rf "$WORK_U" 2>/dev/null || true
      [ -d "$WORK_U" ] && sleep 2
    done
    # rm 删不掉时退到 Windows 自己的删除器。2026-12-05 实跑：三次 rm -rf 之后目录
    # 仍完整存在（19718 个文件、6.2 GB），而**同一时刻没有任何 java/dart/gradle 进程**
    # 在跑，紧接着用 PowerShell `Remove-Item -Recurse -Force` 一次就删干净了 ——
    # 所以不是「被占用」，是 MSYS 的 rm 在长路径/属性上原地失败（它只回一句 exit≠0，
    # 被 2>/dev/null 吞掉了）。两条腿走路，谁成就记谁。
    if [ -d "$WORK_U" ]; then
      echo "[提示] rm -rf 没删掉，改用 Windows 删除器重试：$WORK" >&2
      powershell -NoProfile -Command \
        "Remove-Item -LiteralPath '$(printf '%s' "$WORK" | sed "s/'/''/g")' -Recurse -Force -ErrorAction SilentlyContinue" \
        >/dev/null 2>&1 || true
      [ -d "$WORK_U" ] && sleep 1
    fi
    if [ -d "$WORK_U" ]; then
      echo "[警告] 临时构建目录没删干净（有文件被占用？）：$WORK" >&2
      echo "        请手动删除，它占的是本地盘空间。" >&2
    else
      echo "==> 已清理本地盘副本：$WORK"
    fi
  }

  # 开发者模式没开 = 没有符号链接权限 = 带插件的 flutter 构建必然停在
  # "requires symlink support"（2026-11-29 实测）。
  # 本来想在这里提前查注册表，但 `reg.exe` 在某些受限环境里被安全策略禁用，
  # 脚本一旦依赖它就会在那种环境里直接跑不起来 —— 那比晚报错更坏。
  # 所以改成：照常构建，**失败后按输出特征给出准确指引**（见 3/5 段）。
  if [ "$DRY_RUN" -eq 1 ]; then
    echo "==> [dry-run] 会做这些："
    echo "    1. robocopy \"$SRC_W\" \"$WORK\" /E /XD build .git .dart_tool /XF .flutter-plugins*"
    echo "    2. cd \"$WORK_U\" && flutter pub get --offline"
    echo "    3. flutter build apk --debug --target-platform android-arm64,android-x64"
    echo "    4. 把 $APK 复制回 $WIN_PWD 并校验 ABI"
    echo "    5. 删掉 \"$WORK\"（trap 保证异常时也删；删不净会报警）"
    exit 0
  fi

  # trap 放在 dry-run 之后：试探性命令不该有副作用（否则 --dry-run 会删掉
  # 上一次失败留下的目录，那正是人想先看一眼的东西）。
  trap cleanup EXIT INT TERM

  echo "==> 1/5 复制到本地盘：$SRC_W -> $WORK"
  # 两处都不是随手写的：
  # 1. `MSYS2_ARG_CONV_EXCL='*'`：Git Bash 会把 `/E`、`/XD` 这类 robocopy 开关
  #    当成「从根开始的路径」做转换，robocopy 于是收到畸形参数、退出码 16
  #    （字面意思是「严重错误，未复制任何文件」，看起来像权限问题）。
  # 2. robocopy 的退出码 0-7 都算成功（1=有复制，2=有额外项…），>=8 才是真失败；
  #    set -e 下直接调用会因 1 而中断，所以显式收码。
  rc=0
  # /XF 两个生成物：它们是 `flutter pub get` 的产物，复制过来反而坏事 ——
  # 实测被复制的那份 flutter 写不进去（报 "cannot access the file"），
  # 让它在本地重新生成，比复制一份状态不明的旧文件更可靠。
  MSYS2_ARG_CONV_EXCL='*' robocopy "$SRC_W" "$WORK" /E \
    /XD build .git .dart_tool /XF .flutter-plugins .flutter-plugins-dependencies \
    /NFL /NDL /NJH /NP >/dev/null || rc=$?
  if [ "$rc" -ge 8 ]; then
    echo "robocopy 失败（退出码 $rc）" >&2
    exit 4
  fi

  cd "$WORK_U"

  # 符号链接权限不足是这台机器上最常见的失败，而 flutter 只丢一句
  # "requires symlink support"，前后不提「开发者模式」。—— 认这个特征并给准确指引。
  # pub get 与 build **都会**去建插件符号链接，所以两处都要认（2026-11-29 第一次
  # 修的时候只认了 build，结果失败在 pub get，指引没打出来）。
  diagnose_symlink() {
    grep -q "requires symlink support" "$1" 2>/dev/null || return 0
    cat >&2 <<'EOF'

[失败] Flutter 无法为插件创建符号链接 —— 需要开启「开发者模式」。

  开启方式：设置 > 系统 > 开发者选项 > 开发人员模式
            （或直接运行 start ms-settings:developers）
  开启后重跑本命令即可，代码与参数都不用改。

  为什么需要：Flutter 用符号链接把插件的 Android 工程挂进构建目录，
  而 Windows 默认只允许管理员或开发者模式创建符号链接。
EOF
    exit 5
  }

  echo "==> 2/5 flutter pub get --offline"
  # 日志放仓库侧、不放副本里：`tee` 的句柄会在构建结束的瞬间还占着文件，
  # 而副本紧接着就要删 —— 被占的文件会让 rm 报错（2026-11-29 实测）。
  PUB_LOG="$WIN_PWD/.apk-build-pub.log"
  pub_rc=0
  flutter pub get --offline 2>&1 | tee "$PUB_LOG" || true
  pub_rc=${PIPESTATUS[0]}
  if [ "$pub_rc" -ne 0 ]; then
    diagnose_symlink "$PUB_LOG"
    echo "flutter pub get 失败（退出码 $pub_rc）" >&2
    exit "$pub_rc"
  fi

  echo "==> 3/5 flutter build apk"
  # 收下输出是为了在失败时认特征，而不是为了好看：Flutter 把「缺符号链接权限」
  # 报成一句 "requires symlink support"，前后没有任何提示说要开开发者模式。
  BUILD_LOG="$WIN_PWD/.apk-build.log"
  build_rc=0
  flutter build apk --debug --target-platform android-arm64,android-x64 2>&1 | tee "$BUILD_LOG" || true
  build_rc=${PIPESTATUS[0]}
  if [ "$build_rc" -ne 0 ]; then
    diagnose_symlink "$BUILD_LOG"
    echo "flutter build apk 失败（退出码 $build_rc）" >&2
    exit "$build_rc"
  fi

  echo "==> 4/5 回传 APK 并校验 ABI"
  # 必须写绝对回仓库的路径：这里的工作目录还在副本里，相对路径 $APK 指的就是
  # 副本自己，cp 会报「同一个文件」（2026-11-29 实测，白等了一轮 12 分钟的构建）。
  DEST="$WIN_PWD/$APK"
  mkdir -p "$(dirname "$DEST")"
  if [ "$(cd "$(dirname "$WORK_U/$APK")" && pwd -W)/$(basename "$APK")" = "$(cd "$(dirname "$DEST")" && pwd -W)/$(basename "$APK")" ]; then
    echo "回传路径与副本是同一个文件，拒绝执行：$DEST" >&2
    exit 6
  fi
  cp "$WORK_U/$APK" "$DEST"
  # 在仓库侧用同一份校验脚本复核：ABI 是「装到真机上会不会崩」的唯一判据。
  bash "$WIN_PWD/tooling/check-apk-abis.sh" "$DEST"

  echo "==> 5/5 指纹"
  echo "    大小：$(stat -c %s "$DEST") bytes"
  echo "    sha256：$(sha256sum "$DEST" | cut -d' ' -f1)"

  # 正常路径上也显式删一次并**按结果决定退出码**：
  # 只靠 trap 的话，删失败时脚本仍以 0 退出 —— 「成功」和「留下 5.8 GB」同时成立，
  # 那是最坏的组合（2026-11-29 实测过一次）。删不掉就得红。
  cleanup
  trap - EXIT INT TERM
  if [ -d "$WORK_U" ]; then
    echo "[错误] 副本没删掉，本地盘被占着：$WORK" >&2
    exit 7
  fi
  exit 0
fi

if [ "$ON_NETWORK" -eq 1 ] && [ "$ALLOW_NETWORK" -eq 0 ]; then
  cat >&2 <<'EOF'
[拒绝] 当前目录在映射网络盘上，零构建必然失败（Gradle 9 硬校验，非环境抽风）。

  成因：Flutter 对网络盘文件返回 \\?\UNC\... 规范路径，写进 depfile 后被
        Makefile 转义规则吃掉一层反斜杠，塌成盘根，于是 Gradle 认为
        compileFlutterBuildDebug 的输出是整个盘符，所有读该盘的任务都
        变成「未声明依赖」。

  解法（代码一行不改，只是换个盘构建）：
    bash tooling/build-apk.sh --local-disk

  它会复制到 C:\note-build 构建、出包后把 APK 回传并**删掉副本**。
  换盘构建本身会临时占用 5～6 GB 本地盘 —— 2026-11-29 就是因为这步没人清理，
  C 盘被吃掉 5.4 GB，所以清理写进了 trap，异常退出也会删。

  确实要在这里试：bash tooling/build-apk.sh --allow-network-drive
EOF
  exit 3
fi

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

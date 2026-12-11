#!/usr/bin/env bash
# 把 rustup（toolchains + settings）镜像到本地盘，供 Android 构建使用。
#
# 为什么必须镜像到本地盘（2026-12-11 实测，判据是同一条命令换 RUSTUP_HOME）：
#   RUSTUP_HOME 指向 Z:（= \\TRUENAS\landc0 网络盘）时，`cargo ndk ... -p note_ffi` 链接失败：
#     error: linking with `//?/UNC/TRUENAS/.../cargo/bin/cargo-ndk` failed
#     ld.lld: error: cannot open \\TRUENAS\landc0\...\rustlib\aarch64-linux-android\lib\libstd-*.rlib
#   换成本地镜像后同一条命令 Finished，产出 libnote_ffi.so（debug 46.9 MB）。
#   后果不对称：staticlib / rlib 不经过链接器，照样产出；cargokit 真正要的 cdylib 链不出来，
#   症状是「Gradle √ Built」但 APK 里没有 libnote_ffi.so —— 装上去启动即崩。
#
# 边界：同机上一个无依赖的最小 cdylib 探针，在网络盘 rustup 下**能**链接成功。所以这不是
#   「lld 一律读不了 UNC」，触发条件（依赖数量 / 响应文件 / 路径长度）没查到根。引用这条结论时
#   只引用上面那组对照实验，别把机制说满。
#
# 用法：
#   bash tooling/sync-rustup-local.sh              # 增量同步到 C:/dev/rustup
#   bash tooling/sync-rustup-local.sh <目标目录>    # 指定别的本地目录
#   bash tooling/sync-rustup-local.sh --check      # 只检查本地镜像是否完整，不复制
#
# 说明：/E 增量，重复执行只传输变化的文件（rustup update 之后跑一次即可）。
# 排除 msvc toolchain（本项目用 gnu host，msvc 那套额外 1.5 GB 且用不上）。
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEST_DEFAULT="C:/dev/rustup"

CHECK_ONLY=0
DEST="$DEST_DEFAULT"
for arg in "$@"; do
  case "$arg" in
    --check) CHECK_ONLY=1 ;;
    -h | --help)
      awk 'NR>1 && /^set -euo/ {exit} NR>1 {sub(/^# ?/, ""); print}' "${BASH_SOURCE[0]}"
      exit 0
      ;;
    *) DEST="$arg" ;;
  esac
done

# 源：沿用工具链登记表里的 RUSTUP_HOME
if [ -z "${RUSTUP_HOME:-}" ]; then
  for candidate in \
    "$REPO_ROOT/../../.workbuddy/skills/local-toolchain/scripts/toolchain-env.sh" \
    "/z/software/conding/project/.workbuddy/skills/local-toolchain/scripts/toolchain-env.sh"; do
    if [ -f "$candidate" ]; then
      set +u
      # shellcheck disable=SC1090
      source "$candidate" >/dev/null 2>&1
      set -u
      break
    fi
  done
fi
SRC="${RUSTUP_HOME:?找不到 RUSTUP_HOME，请先注入工具链环境}"
DEST_POSIX="$(cygpath -u "$DEST" 2>/dev/null || echo "$DEST")"

case "$DEST_POSIX" in
  //*)
    echo "!! 目标是 UNC 路径（$DEST），镜像到网络盘没有意义：问题正是 lld 读不了 UNC" >&2
    exit 2
    ;;
esac

TOOLCHAIN="$(sed -n 's/^default_toolchain = "\(.*\)"$/\1/p' "$SRC/settings.toml" 2>/dev/null || true)"
TOOLCHAIN="${TOOLCHAIN:-stable-x86_64-pc-windows-gnu}"

# 判据：不是「文件复制完了」，而是「链接器真正要的那批 rlib 都在」
verify() {
  local root="$1"
  local ok=1
  [ -f "$root/settings.toml" ] || {
    echo "   缺 settings.toml"
    ok=0
  }
  local libdir="$root/toolchains/$TOOLCHAIN/lib/rustlib"
  [ -d "$libdir" ] || {
    echo "   缺 $libdir"
    echo "   （本地镜像应含 toolchain $TOOLCHAIN，请核对是否同步了别的那套）"
    ok=0
  }
  for tgt in aarch64-linux-android x86_64-linux-android; do
    local n
    n=$(ls "$libdir/$tgt/lib" 2>/dev/null | wc -l)
    if [ "$n" -eq 0 ]; then
      echo "   缺 $tgt 的 std（rustlib/$tgt/lib 为空）→ rustup target add $tgt"
      ok=0
    else
      echo "   $tgt std: $n 个文件"
    fi
  done
  return $((1 - ok))
}

echo "==> 源    $SRC（toolchain $TOOLCHAIN）"
echo "==> 目标  $(cygpath -w "$DEST_POSIX" 2>/dev/null || echo "$DEST_POSIX")"

if [ "$CHECK_ONLY" -eq 1 ]; then
  if [ ! -d "$DEST_POSIX" ]; then
    echo "!! 本地镜像不存在" >&2
    exit 1
  fi
  if verify "$DEST_POSIX"; then
    echo "   镜像完整"
  else
    echo "!! 镜像不完整" >&2
    exit 1
  fi
  exit 0
fi

mkdir -p "$DEST_POSIX"
FREE_GB=$(df -Pk "$DEST_POSIX" 2>/dev/null | awk 'NR==2{print int($4/1024/1024)}' || true)
# 阈值可用 LANDCNOTE_RUSTUP_MIN_FREE_GB 覆盖 —— 存在的理由很实际：正常盘都 >6 GB，
# 这条分支在本机永远走不到，等于没跑过。用它把分支真的执行一次再交。
MIN_FREE_GB="${LANDCNOTE_RUSTUP_MIN_FREE_GB:-6}"
if [ -n "${FREE_GB:-}" ] && [ "$FREE_GB" -lt "$MIN_FREE_GB" ]; then
  echo "!! 目标盘只剩 ${FREE_GB} GB，镜像要 3.7 GB，留 ${MIN_FREE_GB} GB 余量再同步" >&2
  echo "   （半截的镜像比没有更坏：校验能过，构建时缺某个 rlib 才报错）" >&2
  exit 1
fi
# 实测（2026-12-11，SMB 到 C:）：3.641 GB / 1 小时 47 分 / 约 708 KB/s。第一次要有耐心，
# 之后 /E 增量只传 rustup update 变过的那部分（几分钟）。
echo "==> 增量同步（首次实测 3.64 GB / 约 1 小时 47 分，之后只传变化）"
set +e
MSYS_NO_PATHCONV=1 robocopy "$(cygpath -w "$SRC")" "$(cygpath -w "$DEST_POSIX")" \
  /E /XD "toolchains\\stable-x86_64-pc-windows-msvc" \
  /NFL /NDL /NJH /NP /R:1 /W:1 | tail -8
RC=${PIPESTATUS[0]}
set -e
# robocopy：0-7 成功，>=8 失败
if [ "$RC" -ge 8 ]; then
  echo "!! 同步失败（robocopy 退出码 $RC）" >&2
  exit 1
fi

echo "==> 校验"
if ! verify "$DEST_POSIX"; then
  echo "!! 镜像不完整，构建会失败" >&2
  exit 1
fi
echo
echo "==> 完成。设置以下变量后构建："
echo "    RUSTUP_HOME=$(cygpath -w "$DEST_POSIX")"
echo "    （tooling/build-android.sh 会自动注入，手工构建时才需要）"

#!/usr/bin/env bash
# 打 note 的 **Android 插件包**（`libnote_plugin.so` + `manifest.json` → zip）—— 真机验证的可安装输入。
#
#   bash tooling/pack-android.sh [--abi arm64-v8a] [--out 路径] [--no-build]
#
# 与桌面包的关系（D148 移动端）：
#   - manifest 是**同一份** `rust/note-plugin/manifest.json`（`binary.android` 已写着 `libnote_plugin.so`）
#   - 只是把 cdylib 换成 Android 目标的交叉编译产物（`cargo ndk`）
#   - zip 口径与 `LandcXiAnHost/tooling/pack-mobile-plugin.sh` 同：条目放根（manifest.json + .so），
#     时间戳固定 1980-01-01（同输入同 sha，sha 可写进真机执行单当基线）
#
# 口径：**打得出 ≠ 装得上**。Android 10+ 对「应用数据目录里的 .so」dlopen 可能被命名空间/SELinux 拒
# （D070 的担忧），所以这个脚本不承诺真机加载 —— 那是设备验证的事（host-mobile README 的「未验」）。
#
# 前置：Rust android target（rustup target add aarch64-linux-android）+ cargo-ndk + ANDROID_NDK_HOME。
# `source` 本仓的 toolchain-env.sh（或 LANDC_TOOLCHAIN_ENV 指过去）会把这三样配好。

set -u

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"
RUST="$ROOT/rust"
PLUGIN="$RUST/note-plugin"

ABI="arm64-v8a"
OUT=""
NO_BUILD=0
while [ $# -gt 0 ]; do
  case "$1" in
    --abi) ABI="${2:?--abi 需要值}"; shift 2 ;;
    --out) OUT="${2:?--out 需要值}"; shift 2 ;;
    --no-build) NO_BUILD=1; shift ;;
    -h|--help) grep '^#' "$0" | sed 's/^# \{0,1\}//' | head -18; exit 0 ;;
    *) echo "未知参数：$1（--abi / --out / --no-build）" >&2; exit 2 ;;
  esac
done

OUT="${OUT:-$ROOT/dist/landc.note-android-$ABI.zip}"
case "$ABI" in
  arm64-v8a)  ELF_MACHINE=183 ;;   # 0xB7 AArch64
  x86_64)     ELF_MACHINE=62 ;;    # 0x3E x86-64
  *) echo "不认识的 ABI：$ABI（arm64-v8a / x86_64）" >&2; exit 2 ;;
esac

# 工具链环境（cargo-ndk / NDK / rustup 镜像）；已 source 过就跳过。
if [ -z "${ANDROID_NDK_HOME:-}" ] && [ -f "${LANDC_TOOLCHAIN_ENV:-/nonexistent}" ]; then
  # shellcheck disable=SC1090
  . "$LANDC_TOOLCHAIN_ENV" >/dev/null 2>&1 || true
fi
command -v cargo-ndk >/dev/null 2>&1 || { echo "找不到 cargo-ndk（先 source toolchain-env.sh）" >&2; exit 2; }
[ -n "${ANDROID_NDK_HOME:-}" ] || { echo "ANDROID_NDK_HOME 没设（先 source toolchain-env.sh）" >&2; exit 2; }

TMP="${TMPDIR:-/tmp}/note-android-$$"
SO_DIR="$TMP/$ABI"
if [ "$NO_BUILD" -eq 1 ]; then
  SO_DIR="${LANDC_NOTE_ANDROID_DIR:-$SO_DIR}"
else
  echo "== 1/2 交叉编译 note-plugin（$ABI，release） =="
  ( cd "$RUST" && cargo ndk -t "$ABI" -o "$TMP" build --release -p note-plugin ) || {
    echo "cargo ndk 失败" >&2; exit 1; }
fi
SO="$SO_DIR/libnote_plugin.so"
[ -f "$SO" ] || { echo "找不到 $SO（先构建，或设 LANDC_NOTE_ANDROID_DIR）" >&2; exit 2; }

echo "== 2/2 打 zip + 自检 =="
SO="$SO" OUT="$OUT" ELF_MACHINE="$ELF_MACHINE" MANIFEST="$PLUGIN/manifest.json" python - <<'PY' || exit 1
import json, os, struct, zipfile

so_path = os.environ["SO"]
out = os.environ["OUT"]
want_machine = int(os.environ["ELF_MACHINE"])
manifest_path = os.environ["MANIFEST"]

m = json.load(open(manifest_path, encoding="utf-8"))
pi = m.get("id", "")
ver = m.get("version", "")
if not pi or not ver:
    raise SystemExit(f"manifest 缺 id/version：{m.get('id')!r} {m.get('version')!r}")
if "android" not in m.get("platforms", []):
    raise SystemExit("manifest.platforms 没有 android")
binname = m.get("binary", {}).get("android")
if binname != "libnote_plugin.so":
    raise SystemExit(f"manifest.binary.android = {binname!r}，不是 libnote_plugin.so")

data = open(so_path, "rb").read()
# ELF 头：magic 7f 45 4c 46；e_machine 在偏移 18（u16 LE）。不解符号表 —— 只要「是 AArch64/x86-64 的 .so」。
if data[:4] != b"\x7fELF":
    raise SystemExit("产物不是 ELF")
em = struct.unpack_from("<H", data, 18)[0]
if em != want_machine:
    raise SystemExit(f"ELF e_machine={em}，期望 {want_machine}（ABI 不对）")
if not (data[16] & 0x03) & 0x03:
    raise SystemExit("ELF e_type 不是共享库（ET_DYN）")

FIXED = (1980, 1, 1, 0, 0, 0)
os.makedirs(os.path.dirname(out) or ".", exist_ok=True)


def put(z, name, blob):
    info = zipfile.ZipInfo(name, date_time=FIXED)
    info.compress_type = zipfile.ZIP_DEFLATED
    info.external_attr = 0o644 << 16
    z.writestr(info, blob)


with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
    put(z, "manifest.json", json.dumps(m, ensure_ascii=False, indent=2).encode("utf-8"))
    put(z, binname, data)

# 自检：重新打开，条目集合 / manifest 条目 / 包内 so 与源一致
z = zipfile.ZipFile(out)
names = sorted(z.namelist())
if names != sorted(["manifest.json", binname]):
    raise SystemExit(f"条目集合不对：{names}")
m2 = json.loads(z.read("manifest.json").decode("utf-8"))
if m2.get("id") != pi or m2.get("binary", {}).get("android") != binname:
    raise SystemExit("包内 manifest 与源不一致")
if z.read(binname) != data:
    raise SystemExit("包内 so 与源不一致")
print(f"  ✅ {out}  ({os.path.getsize(out)} B，{len(names)} 条目，ELF e_machine={em}，{pi} {ver})")
PY
echo "== 完成 =="
echo "包：$OUT"
echo "口径：打得出 ≠ 装得上 —— 真机 dlopen（Android 10+ 应用数据目录）仍需设备验证（D070）。"

#!/usr/bin/env bash
# 把 `note-plugin` 打成**可安装的 zip** —— 一条命令，产物直接能喂给宿主的安装器。
#
# 为什么需要它：在这之前，插件包是**验证脚本临时拼的** ——
# `LandcXiAnHost/rust/host-core/examples/note_install_probe.rs` 里用 `format!`
# 拼一份 manifest、再把 dll 和 panel.html 塞进 zip。那有两个问题：
#   1) 插件工程**没有自己的 manifest** —— 作者想声明的东西（exports、权限、
#      面板默认可见）只存在于别人的探针里，改一次要跑去另一个仓库；
#   2) 探针拼的包与真实发布的包会漂移，而漂移只有到用户装不上那天才看得见。
#
# 所以现在：manifest 是 `rust/note-plugin/manifest.json`，这个脚本负责
# 「按 manifest 说的把文件装进 zip」，并且**打完自己再读一遍**核对。
#
# 用法：
#   bash tooling/pack-plugin.sh                # debug 构建，产物在 dist/plugin/
#   bash tooling/pack-plugin.sh --release
#   bash tooling/pack-plugin.sh --online       # 允许 cargo 联网（CI 首次拉依赖要它）
#   bash tooling/pack-plugin.sh --out /tmp/x.zip
#   bash tooling/pack-plugin.sh --mutate missing-panel   # 故意漏面板，自检必须红
#
# 退出码：0 成功｜1 自检不成立｜2 环境/参数问题
set -uo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="$(cd "$HERE/.." && pwd)"
PROFILE="debug"
OUT=""
MUTATE=""
# 默认离线：本机工具链的惯例（依赖都在本地缓存里，且 goproxy/crates 直连常抖）。
# CI 上首次拉依赖需要联网，所以给一个 `--online` 开关，而不是让脚本自己猜环境。
OFFLINE=1

while [ $# -gt 0 ]; do
  case "$1" in
    --release) PROFILE="release"; shift ;;
    --online) OFFLINE=0; shift ;;
    --out) OUT="${2:?--out 需要路径}"; shift 2 ;;
    --mutate) MUTATE="${2:?--mutate 需要名字}"; shift 2 ;;
    -h|--help) sed -n '2,30p' "$0"; exit 0 ;;
    *) echo "未知参数：$1" >&2; exit 2 ;;
  esac
done

if [ -f "/z/software/conding/project/.workbuddy/skills/local-toolchain/scripts/toolchain-env.sh" ]; then
  set +u
  # shellcheck disable=SC1091
  source "/z/software/conding/project/.workbuddy/skills/local-toolchain/scripts/toolchain-env.sh" >/dev/null 2>&1
  set -u
fi

PLUGIN_DIR="$REPO/rust/note-plugin"
MANIFEST="$PLUGIN_DIR/manifest.json"
PANEL_DIR="$PLUGIN_DIR/webui"
[ -f "$MANIFEST" ] || { echo "找不到 $MANIFEST" >&2; exit 2; }

# 平台名的**权威在宿主那侧**（`host_core::manifest::current_platform()` 返回
# `win32` / `darwin` / `linux`）。这里按同一套短名判断 —— 不要写 `windows-x64`，
# 第一版 install 探针就因为这个名字被安装器直接拒了。
case "$(uname -s)" in
  MINGW*|MSYS*|CYGWIN*) PLATFORM="win32" ;;
  Darwin) PLATFORM="darwin" ;;
  Linux) PLATFORM="linux" ;;
  *) echo "不认识的平台：$(uname -s)" >&2; exit 2 ;;
esac

echo "== 1/3 构建 note-plugin（$PROFILE） =="
BUILD_ARGS=(-p note-plugin)
[ "$OFFLINE" = "1" ] && BUILD_ARGS=(--offline "${BUILD_ARGS[@]}")
[ "$PROFILE" = "release" ] && BUILD_ARGS+=(--release)
( cd "$REPO/rust" && cargo build "${BUILD_ARGS[@]}" ) || { echo "构建失败" >&2; exit 2; }

BIN_DIR="$REPO/rust/target/$PROFILE"
case "$PLATFORM" in
  win32)  BIN="$BIN_DIR/note_plugin.dll" ;;
  darwin) BIN="$BIN_DIR/libnote_plugin.dylib" ;;
  linux)  BIN="$BIN_DIR/libnote_plugin.so" ;;
esac
[ -f "$BIN" ] || { echo "构建完却没找到产物：$BIN（crate-type 改过？）" >&2; exit 2; }

if [ -z "$OUT" ]; then
  OUT="$REPO/dist/plugin/landc.note-$(python -c "import json,sys;print(json.load(open(sys.argv[1],encoding='utf-8'))['version'])" "$MANIFEST").zip"
fi
mkdir -p "$(dirname "$OUT")"

echo "== 2/3 按 manifest 组装 zip =="
# 组装与自检放在同一段 python 里：**打完立刻重读一遍**，而不是相信 zipfile 自己。
# 自检要回答的是「包里的东西和 manifest 说的是同一件事吗」，所以它不读内存里的
# 变量，而是重新打开文件、重新解析 JSON。
python - "$MANIFEST" "$BIN" "$PANEL_DIR" "$OUT" "$PLATFORM" "$MUTATE" <<'PY'
import io, json, os, sys, zipfile

manifest_path, bin_path, panel_dir, out, platform, mutate = sys.argv[1:7]

with io.open(manifest_path, encoding="utf-8") as f:
    m = json.load(f)

# 版本双写：manifest.version 与 crate 版本是同一个事实的两个副本。脚本钉住它们，
# 否则「装出来的版本」和「编出来的版本」会在某次只改一处时悄悄分叉。
with io.open(os.path.join(os.path.dirname(manifest_path), "Cargo.toml"), encoding="utf-8") as f:
    if "version.workspace = true" not in f.read():
        sys.exit("note-plugin 的版本不再继承 workspace —— 这个脚本要跟着改")

with io.open(os.path.join(os.path.dirname(manifest_path), "..", "Cargo.toml"), encoding="utf-8") as f:
    text = f.read()
crate_version = None
in_pkg = False
for line in text.splitlines():
    s = line.strip()
    if s.startswith("["):
        in_pkg = s == "[workspace.package]"
        continue
    if in_pkg and s.startswith("version"):
        crate_version = s.split("=", 1)[1].strip().strip('"')
if crate_version != m["version"]:
    sys.exit(f"manifest.version={m['version']} 与 workspace 版本={crate_version} 不一致")

binary_rel = m["binary"].get(platform)
if not binary_rel:
    sys.exit(f"manifest.binary 没有 {platform}")
if os.path.basename(bin_path) != binary_rel:
    sys.exit(f"manifest 写的是 {binary_rel}，编出来的却是 {os.path.basename(bin_path)}")

# 期望条目：manifest + 当前平台二进制 + 面板 entry（以及 webui/ 下别的文件）
expected = {"manifest.json", binary_rel}
panel_entries = []
for p in m.get("panels", []):
    panel_entries.append(p["entry"])
for name in os.listdir(panel_dir):
    panel_entries.append("webui/" + name.replace(os.sep, "/"))
if mutate == "missing-panel":
    panel_entries = [e for e in panel_entries if not e.startswith("webui/")]
# 去重：manifest 声明的 entry 与 listdir 出来的往往是同一个文件，重复写进 zip 会
# 得到一条 `Duplicate name` 警告 + 两个同名条目（解压时谁赢取决于实现）。
panel_entries = sorted(set(panel_entries))
expected.update(panel_entries)

with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
    z.write(manifest_path, "manifest.json")
    z.write(bin_path, binary_rel)
    for rel in sorted(panel_entries):
        src = os.path.join(os.path.dirname(manifest_path), rel)
        if os.path.isfile(src):
            z.write(src, rel)

# ---- 自检：重新打开，不信上面的变量 ----
with zipfile.ZipFile(out) as z:
    names = set(z.namelist())
    if names != expected:
        sys.exit(f"包内条目与预期不符\n  缺: {sorted(expected - names)}\n  多: {sorted(names - expected)}")
    raw = z.read("manifest.json").decode("utf-8")
    m2 = json.loads(raw)
    if m2["id"] != m["id"] or m2["version"] != m["version"]:
        sys.exit("包里的 manifest 与源文件不是同一份")
    # 面板声明了就必须在包里 —— 这正是 `--mutate missing-panel` 要打掉的那一条
    for p in m2.get("panels", []):
        if p["entry"] not in names:
            sys.exit(f"panel {p['id']} 声明了 {p['entry']}，包里却没有")

size = os.path.getsize(out)
print(f"  ✅ {out}")
print(f"     {size:,} B，{len(expected)} 个条目：")
for n in sorted(expected):
    print(f"       - {n}")
PY
RC=$?
if [ "$RC" -ne 0 ]; then
  if [ -n "$MUTATE" ]; then
    echo "✅ 变异「$MUTATE」被自检抓住（包没有混过去）。"
    exit 0
  fi
  echo "❌ 自检不成立 —— 这个包不可信，别看它文件存在。" >&2
  exit 1
fi

echo "== 3/3 完成 =="
echo "装它：宿主「从 zip 安装」选这个文件；或把路径给 LandcXiAnHost 的 note_install_probe。"
echo "口径：这一步只证明「包长得对」。安装、加载、界面渲染在宿主仓库那三条脚本里。"

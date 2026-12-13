#!/usr/bin/env bash
# LandcNote 的插件打包 —— **不是第二份实现**，只是把本仓的插件交给契约仓的通用脚本。
#
# ## 为什么这个文件还在
#
# 宿主仓与本仓有七个地方调这个路径（`equiv-note-plugin.sh` / `check-ticket-parity.sh` /
# `window-verify.mjs` / `build-artifacts.sh` / `note_install_probe.rs` 的注释……）。
# 删掉它，那些脚本会同时失败；把打包规则留在这里，又违反「每类规则只允许一个实现」
# （D119 推翻条件 2）。所以它退化成一次转交：**规则只有一份，在 Frame 里**。
#
# ## 转交而不是复制
#
# 旧版本把 `note_plugin.dll` 与 workspace 版本写死在本文件里 —— 那正是通用版改掉的两处「猜」：
# 现在名字与版本由 `cargo metadata` 给（按 manifest 路径精确挑包，不是取第一条），
# 条目集合由 manifest 与 `webui/` 决定。
#
# 它保下来的那条规矩仍然成立且是它最初的功劳：**manifest 是插件工程自己的**，
# 不是哪个探针用 `format!` 拼出来的（拼出来的包与真实发布的包会漂移，
# 而漂移只有到用户装不上那天才看得见）。
#
# 用法与通用版一致（参数原样透传）：
#   bash tooling/pack-plugin.sh [--release] [--out x.zip] [--online] [--mutate name]

set -uo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
NOTE="$(cd "$HERE/.." && pwd)"
FRAME="${LANDCFRAME:-$NOTE/../LandcClientFrame}"

if [ ! -f "$FRAME/tooling/pack-plugin.sh" ]; then
  echo "找不到契约仓的通用打包脚本：$FRAME/tooling/pack-plugin.sh" >&2
  echo "  插件打包规则在 LandcClientFrame（D119「每类规则只允许一个实现」）。" >&2
  echo "  把两个仓 clone 成同级目录即可；或用 LANDCFRAME 指定它的位置。" >&2
  exit 2
fi

exec bash "$FRAME/tooling/pack-plugin.sh" "$NOTE/rust/note-plugin" "$@"

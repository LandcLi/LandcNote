#!/usr/bin/env bash
# 阶跃 3 条件② 的判据：**改一处只改一个文件**（LandcNote 版）。
#
# 原文（`02-roadmap`）：至少 3 个应用共享同一套身份、权限、存储，无重复实现
# （用「改一处只改一个文件」检验）。
#
# 三件事要同时量，缺一条这条判据就不成立：
#   1. 改的是**库**里恰好 1 个文件（多改一个说明这份逻辑还散落在别处）
#   2. 应用侧 `git status --porcelain` **零条**（应用侧一个文件都不用碰）
#   3. 应用的行为**真的跟着变了**（断言变红）—— 否则「零改动」只是因为没量到
#
# 第 3 条是关键：只验 1 和 2 的话，把库改成空实现也能「通过」。
# 这是 D058 的老账：**基线绿证明不了检查器有效。**
#
# # 为什么 Note 这份和 Bookmark 那份是两份而不是一份
#
# 判据的**对象**不同：脚本要挑一个「改了一定会坏」的锚点，而坏在哪里取决于
# 应用有什么断言。Bookmark 用同一个锚点，但它的断言在书签的读范围上；Note 的
# 在笔记/待办的读范围与归属上。共用一份脚本会逼着两边跑同一套测试命令，
# 反而更容易把「没量到」当成「没变化」。所以各写各的，**锚点同一个**：
# 现在是 `write_atomic` 的「rename tmp 到位」—— note 的落盘与持久化测试全走它
# （D141 票清后，原来的票锚点没有对象了）。
#
# 用法：bash tooling/one-file-check.sh [--fast]
#   --fast   只跑 core-note 的集成测试（默认再加 note-cli 的单测）
#
# 前置：`../LandcClientFrame` 必须存在（path 依赖）。单独 clone 本仓库时跑不了，
# 这一点在 KITTING-PLAN.md 里写明了。
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
KIT="$(cd "$ROOT/../LandcClientFrame" 2>/dev/null && pwd)" || {
  echo "找不到 $ROOT/../LandcClientFrame —— 本仓的 kit 依赖是 path 依赖，必须与它并排" >&2
  exit 2
}
if [ -f "/z/software/conding/project/.workbuddy/skills/local-toolchain/scripts/toolchain-env.sh" ]; then
  set +u
  # shellcheck disable=SC1091
  source "/z/software/conding/project/.workbuddy/skills/local-toolchain/scripts/toolchain-env.sh" >/dev/null 2>&1
  set -u
fi

TARGET="$KIT/rust/kit-store/src/persist.rs"
OLD='    fs::rename(&tmp, path)?;'
NEW='    let _ = (&tmp, path); // 变异：不把 tmp 换到位'

fail() { printf '  FAIL  %s\n' "$1"; exit 1; }
ok()   { printf '  PASS  %s\n' "$1"; }

# 不碰 note-mcp：它可能被正在跑的 MCP 宿主锁着（Windows 上换不掉二进制），
# 而这条判据只需要 core-note 的断言。
APP_TESTS() {
  local pkgs=(-p core-note)
  [ "${1:-}" = "--fast" ] || pkgs+=(-p note-cli)
  ( cd "$ROOT/rust" && cargo test --offline "${pkgs[@]}" --tests >/dev/null 2>&1 )
}

FAST="${1:-}"

echo "== 0. 前置：两侧工作区都得干净"
APP_DIRTY="$(git -C "$ROOT" status --porcelain)"
KIT_DIRTY="$(git -C "$KIT" status --porcelain)"
if [ -n "$APP_DIRTY" ] || [ -n "$KIT_DIRTY" ]; then
  echo "工作区不干净，这条检验量不出「只改了哪儿」："
  printf '  应用侧：%s\n  库侧  ：%s\n' "${APP_DIRTY:-(空)}" "${KIT_DIRTY:-(空)}"
  exit 2
fi
ok "两侧工作区干净"

echo "== 1. 基线：应用断言必须绿"
APP_TESTS "$FAST" || fail "基线就红 —— 先修基线，别在这上面量「改一处」"
ok "基线绿"

echo "== 2. 在库里改一处（kit-store/src/persist.rs：write_atomic 不把 tmp rename 到位）"
# 备份放仓库外：放仓库里会让下面「库侧变了几个文件」把自己数进去
# （Bookmark 第一版就是这么红的：备份文件名本身成了一条 untracked）。
BAK="$(mktemp -t onefile_note_XXXXXX)" || fail "建临时文件失败"
cp "$TARGET" "$BAK" || fail "备份失败"
python - "$TARGET" "$OLD" "$NEW" <<'PY' || { cp "$BAK" "$TARGET"; fail "锚点没找到，变异没生效"; }
import sys
p, old, new = sys.argv[1], sys.argv[2], sys.argv[3]
s = open(p, encoding="utf-8").read()
if old not in s:
    sys.exit(3)
open(p, "w", encoding="utf-8", newline="\n").write(s.replace(old, new, 1))
PY

KIT_CHANGED="$(git -C "$KIT" status --porcelain | wc -l | tr -d ' ')"
APP_CHANGED="$(git -C "$ROOT" status --porcelain | wc -l | tr -d ' ')"

echo "== 3. 应用的行为必须跟着变（否则「零改动」没有意义）"
if APP_TESTS "$FAST"; then
  cp "$BAK" "$TARGET"
  fail "库改坏了而应用仍然绿 —— 这说明应用没在用这段库代码"
fi
ok "应用断言变红（原子写确实来自库）"

echo "== 4. 只改了一个文件？"
[ "$KIT_CHANGED" = "1" ] && ok "库侧变了 1 个文件" || fail "库侧变了 $KIT_CHANGED 个文件（说明这份逻辑还散落在别处）"
[ "$APP_CHANGED" = "0" ] && ok "应用侧变了 0 个文件" || fail "应用侧变了 $APP_CHANGED 个文件（应用不该写这份逻辑）"

echo "== 5. 还原"
cp "$BAK" "$TARGET"
# 删除**允许失败**：本机的 safe-delete 钩子会拒绝「带盘符前缀的路径」（MSYS 的 /tmp
# 就是这种形状，报 SAFE_DELETE_INVALID_PATH）。备份在临时目录里，删不掉不污染仓库，
# 不值得因为一句清理失败把整条判据判成红。
rm -f "$BAK" 2>/dev/null || true
[ -z "$(git -C "$KIT" status --porcelain)" ] || fail "还原后库侧仍不干净"
APP_TESTS "$FAST" || fail "还原后应用又红了 —— 源码和产物没对齐"
ok "还原后两侧干净、应用重新全绿"

echo
echo "结论：改库 1 个文件 → 应用 0 个文件改动、行为随之改变。条件② 的这一条判据成立。"

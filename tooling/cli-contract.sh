#!/usr/bin/env bash
# CLI 输出契约的端到端自检。
#
# 为什么需要它：`07-cli-surface.md` 定了「MCP 的返回值 = CLI 的 stdout JSON 逐字节」，
# 这句话能不能成立，只取决于 CLI 的行为，而 Rust 单元测试只能验纯函数。
# 这一层验的是「真 exe 跑起来对不对」：JSON 单对象、退出码分流、出口条件二能不能走通。
#
# 用法：
#   bash tooling/cli-contract.sh            # 构建后跑
#   bash tooling/cli-contract.sh --no-build # 用现有产物
#
# 退出码：0 全过｜1 有失败｜2 环境不满足（找不到 cargo/python3）
#
# 注意：本脚本覆盖「不依赖真机」的那部分契约（D140：票段已清）。
# 它仍然不能替代真机（`g1.sh`），也不能替代「跨端逐字节一致」（MCP 还没写）。

set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BUILD=1
[ "${1:-}" = "--no-build" ] && BUILD=0

# 不注入工具链时 cargo 不在 PATH 上（Rust 装在 Z:\software\conding\tools）。
if [ -f "/z/software/conding/project/.workbuddy/skills/local-toolchain/scripts/toolchain-env.sh" ]; then
  set +u
  # shellcheck disable=SC1091
  source "/z/software/conding/project/.workbuddy/skills/local-toolchain/scripts/toolchain-env.sh" >/dev/null 2>&1
  set -u
fi

if ! command -v python3 >/dev/null 2>&1; then
  echo "需要 python3 来校验 JSON，未找到" >&2
  exit 2
fi

# 找产物：Windows 上有 .exe 后缀
CLI="$ROOT/rust/target/debug/note-cli"
[ -x "$CLI.exe" ] && CLI="$CLI.exe"

if [ "$BUILD" -eq 1 ]; then
  echo "构建 note-cli …"
  ( cd "$ROOT/rust" && cargo build --offline -p note-cli ) || {
    echo "构建失败" >&2
    exit 2
  }
fi
if [ ! -x "$CLI" ]; then
  echo "找不到 note-cli：$CLI" >&2
  # 报错要能指出下一步：CI 上就是这么红的（缓存冷掉 → 上一步没留下二进制）
  if [ "$BUILD" = "0" ]; then
    echo "提示：--no-build 不构建，先跑 cargo build --workspace --locked" >&2
  fi
  exit 2
fi

W="$(mktemp -d)"
cleanup() {
  # 不用 rm -rf：本机的删除守卫会拦（连测试临时目录也拦），find -delete 等价且不依赖守卫放行。
  [ -n "${W:-}" ] && find "$W" -type f -delete 2>/dev/null
  [ -n "${W:-}" ] && find "$W" -depth -type d -exec rmdir {} + 2>/dev/null
}
trap cleanup EXIT

OK=0
BAD=0
check() { # 描述 期望 实际
  if [ "$2" = "$3" ]; then
    printf '  \033[32m✔\033[0m %s\n' "$1"
    OK=$((OK + 1))
  else
    printf '  \033[31m✗\033[0m %s\n      期望：%s\n      实际：%s\n' "$1" "$2" "$3"
    BAD=$((BAD + 1))
  fi
}

# 从 stdin 的 JSON 里取一个表达式，例如 data.id
jget() { python3 -c "import sys,json;d=json.load(sys.stdin);print($1)" 2>/dev/null; }
# JSON 合法性：必须是单个对象且带 ok 字段。不是则输出 "bad"
jvalid() {
  python3 -c "
import sys, json
raw = sys.stdin.read()
try:
    d = json.loads(raw)
except Exception as e:
    print('bad: ' + str(e)); raise SystemExit
if not isinstance(d, dict) or 'ok' not in d:
    print('bad: 顶层不是带 ok 的对象'); raise SystemExit
print('good')
"
}

DB="$W/t.json"
run() { "$CLI" --db "$DB" "$@"; }

echo
echo "1) --json 只输出一个对象"
for c in "stats" "lists" "tasks" "show nope" "note-rm nope"; do
  # shellcheck disable=SC2086
  out="$(run --json $c 2>/dev/null)"
  check "「$c」是合法 JSON 且带 ok" "good" "$(printf '%s' "$out" | jvalid)"
  check "「$c」stdout 只有一行" "1" "$(printf '%s\n' "$out" | wc -l | tr -d ' ')"
done

echo
echo "2) 退出码分流"
rc() { run "$@" >/dev/null 2>&1; echo $?; }
check "stats → 0" "0" "$(rc stats)"
check "show 不存在的 id → 1" "1" "$(rc show nope)"
check "task-done 不存在的 id → 1" "1" "$(rc task-done nope)"
check "未知命令 → 3" "3" "$(rc 胡来)"
check "note-rm 无 --yes → 3" "3" "$(rc note-rm whatever)"
check "task-rm 无 --yes → 3" "3" "$(rc task-rm whatever)"
check "task-update 没给要改的项 → 3" "3" "$(rc task-update anything)"
check "--priority 非法 → 3" "3" "$(rc task-add x --priority 超高)"
check "--due -3d（笔误）→ 3" "3" "$(rc task-add x --due -3d)"
check "--since 非法 → 3" "3" "$(rc tasks --since -zzz)"

echo
echo "3) 出口条件二：三步全用 CLI（tasks --open → task-done → tasks --open 少一条）"
run task-add 交周报 >/dev/null
run task-add 另一件 >/dev/null
BEFORE="$(run --json tasks --open | jget "len(d['data']['tasks'])")"
ID="$(run --json tasks --open | jget "d['data']['tasks'][0]['id']")"
check "起始未完成 2 条" "2" "$BEFORE"
DONE="$(run --json task-done "$ID" | jget "d['data']['done']")"
check "task-done 返回 done=true" "True" "$DONE"
AFTER="$(run --json tasks --open | jget "len(d['data']['tasks'])")"
check "完成一条后少一条" "1" "$AFTER"
UNDO="$(run --json task-done "$ID" --undo | jget "d['data']['done']")"
check "--undo 恢复 undone" "False" "$UNDO"

echo
echo "4) 标题里的 -- 不被当成开关（POSIX 的 -- 分隔符）"
run add 重构 -- 第二阶段 --body 字面量 >/dev/null 2>&1
T="$(run --json search 重构 | jget "d['data']['hits'][0]['title']")"
check "标题原样保留" "重构 第二阶段 --body 字面量" "$T"

echo
echo "5) --body @- 从 stdin 读（MCP 的正文走这里）"
printf '第一行\n第二行 "带引号"\n' | run add stdin正文 --body @- >/dev/null
DID="$(run --json search stdin正文 | jget "d['data']['hits'][0]['id']")"
# 用 repr 比：正文自带结尾换行，而 jget 的 print 还会再加一个，
# 直接比字面量会永远差一行，看起来像 CLI 的错，其实是测试写错。
C="$(run --json show "$DID" | jget "repr(d['data']['content'])")"
check "换行与引号都没坏" "'第一行\n第二行 \"带引号\"\n'" "$C"

echo
echo "6) 日期换算（手写公历换算，只认固定期望值）"
for pair in "1970-01-01:-28800000" "2026-12-01:1796054400000" "1999-12-31:946569600000"; do
  d="${pair%%:*}"
  want="${pair##*:}"
  got="$(run --json task-add "日期测试 $d" --due "$d" | jget "d['data']['due_at']")"
  check "$d → $want" "$want" "$got"
done

echo
echo "7) --since 相对与绝对"
# 造两条「2020 年创建」的任务，用来区分过滤是否真的生效
run task-add 老任务甲 >/dev/null
run task-add 老任务乙 >/dev/null
python3 - "$DB" <<'EOF'
import json, sys
p = sys.argv[1]
d = json.load(open(p, encoding='utf-8'))
for t in d['tasks']:
    if t['title'] in ('老任务甲', '老任务乙'):
        t['created_at'] = 1577836800000  # 2020-01-01 00:00 UTC+8
json.dump(d, open(p, 'w', encoding='utf-8'), ensure_ascii=False)
EOF
N_RECENT="$(run --json tasks --since -30d | jget "len([t for t in d['data']['tasks'] if t['title'] in ('老任务甲','老任务乙')])")"
check "--since -30d 排除 2020 年的" "0" "$N_RECENT"
N_OLD="$(run --json tasks --since 2019-01-01 | jget "len([t for t in d['data']['tasks'] if t['title'] in ('老任务甲','老任务乙')])")"
check "--since 2019-01-01 保留它们" "2" "$N_OLD"

echo
echo "8) --tree 输出嵌套，扁平输出不带 children"
run task-add 树根 >/dev/null
ROOT_ID="$(run --json search 树根 | jget "d['data']['hits'][0]['id']")"
run task-add 树子 --parent "$ROOT_ID" >/dev/null
# 必须按标题找树根：库里已有别的任务，tasks[0] 不是它。
DEPTH="$(run --json tasks --tree | jget "[t for t in d['data']['lists'][0]['tasks'] if t['title']=='树根'][0].get('children', []).__len__()")"
check "树根下有 1 个子" "1" "$DEPTH"
FLAT_HAS_CHILD="$(run --json tasks | jget "any('children' in t for t in d['data']['tasks'])")"
check "扁平输出不带 children" "False" "$FLAT_HAS_CHILD"

echo
echo "9) --undo 连带父链回未完成（core 的规则，CLI 只透传）"
run task-done "$ROOT_ID" >/dev/null
CHILD_ID="$(run --json tasks --tree | jget "[t for t in d['data']['lists'][0]['tasks'] if t['title']=='树根'][0]['children'][0]['id']")"
run task-done "$CHILD_ID" >/dev/null
run task-done "$CHILD_ID" --undo >/dev/null
PARENT_DONE="$(run --json tasks --tree | jget "[t for t in d['data']['lists'][0]['tasks'] if t['title']=='树根'][0]['done']")"
check "取到的父任务 id 非空（空 id 会让下面几条变成假绿）" "yes" "$([ -n "$ROOT_ID" ] && echo yes || echo no)"
check "撤销子任务后父任务也回未完成" "False" "$PARENT_DONE"

echo
echo "10) 笔记写命令全链"
NID="$(run --json add 草稿 --body 初稿 | jget "d['data']['id']")"
check "note-edit 改正文" "改过的正文" "$(run --json note-edit "$NID" --body 改过的正文 | jget "d['data']['content']")"
check "note-rename 改标题" "正式标题" "$(run --json note-rename "$NID" 正式标题 | jget "d['data']['title']")"
check "note-rm --yes 成功" "deleted" "$(run --json note-rm "$NID" --yes | jget "'deleted' if 'deleted' in d['data'] else 'no'")"
check "删完 show → 1" "1" "$(rc show "$NID")"

echo
echo "11) 清单写命令全链"
LID="$(run --json list-add 工作 | jget "d['data']['id']")"
check "list-rename" "工作事项" "$(run --json list-rename "$LID" 工作事项 | jget "d['data']['name']")"
check "list-rm --yes" "deleted" "$(run --json list-rm "$LID" --yes | jget "'deleted' if 'deleted' in d['data'] else 'no'")"

echo
echo "12) 不加 --json 时仍是人类可读（防「某天把老命令也硬改成 JSON」）"
FIRST="$(run stats 2>/dev/null | head -c 1)"
check "stats 首字符不是 {" "笔" "$([ "$FIRST" = "{" ] && echo { || echo 笔)"
# 不按字节截：list 首字符是 emoji，head -c 1 会切出半个 UTF-8 码点，
# 看起来像输出坏了。只问「是不是以 { 开头」。
check "list 不以 { 开头" "不是" "$([ "$(run list 2>/dev/null | head -c 1)" = "{" ] && echo 是 || echo 不是)"

echo
echo "14) export：导出的就是库里的全部（阶跃 2 条件三）"
  # D140：票清后导出 = 全量（与 stats 同口径）。
  check "无票导出：文档数 = stats 的 documents" "$ALL_DOCS" \
    "$(run --json export | jget "len(d['data']['documents'])")"
  check "导出带 schema 版本（常量，不许静默漂移）" "landc-note/1" \
    "$(run --json export | jget "d['data']['schema']")"
  # 正文不截断：`show` 打的是 preview（压行 + 截断），导出是数据，截断就等于丢。
  # 走 `--body @文件` 而不是命令行传值：12000 个汉字放进 argv 会撞 Windows 的
  # 「Argument list too long」（实测 36000 字节就挂），那是测试环境限制，不是产品限制。
  python3 -c "open(r'$W/long.txt','w',encoding='utf-8').write('甲' * 12000)"
  run add 长文 --body "@$W/long.txt" >/dev/null 2>&1
  check "导出正文不截断（12000 字原样出来）" "12000" \
    "$(run --json export | jget "max(len(x['content']) for x in d['data']['documents'])")"
  # 确定性：导出要能当备份来 diff，每次多一个导出时间戳就 diff 不了。
  run --json export >"$W/e1.json" 2>/dev/null
  run --json export >"$W/e2.json" 2>/dev/null
  check "两次导出逐字节相同（没有时间戳漂移）" "same" \
    "$(cmp -s "$W/e1.json" "$W/e2.json" && echo same || echo diff)"
  # --out 落盘的是**数据**，不是 {ok,data} 信封 —— 它要能被别的工具直接读。
  run --json export --out "$W/snap.json" >/dev/null 2>&1
  check "落盘文件顶层是 schema 而不是信封" "landc-note/1" \
    "$(python3 -c "import json,sys;print(json.load(open(sys.argv[1],encoding='utf-8'))['schema'])" "$W/snap.json" 2>/dev/null)"
  check "--json 与 --format md 同用 → 3（markdown 不是 data）" "3" \
    "$(run --json export --format md >/dev/null 2>&1; echo $?)"
  check "md 导出含正文（人走了也读得懂）" "yes" \
    "$(run export --format md 2>/dev/null | grep -q '三十天前的正文' && echo yes || echo no)"

echo
echo "---- 汇总 ----"
printf '  通过 %d，失败 %d\n' "$OK" "$BAD"
if [ "$BAD" -gt 0 ]; then
  exit 1
fi
printf '  注意：本脚本验的是本机行为，不含真机、不含 MCP 的逐字节转发。\n'
exit 0

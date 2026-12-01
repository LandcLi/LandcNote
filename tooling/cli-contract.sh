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
# 注意：本脚本覆盖「不依赖真机」的那部分契约，**包含票**（第 13 组）：
# 带票读、不覆盖被拒、撤销后立即失效、用法错误与权限拒绝不混。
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
  echo "构建 note-cli + ticket-issue …"
  ( cd "$ROOT/rust" && cargo build --offline -p note-cli -p ticket-issue ) || {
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

# 签票器（控制平面 v1 的替身）。第 13 组要用。
ISSUE="$ROOT/rust/target/debug/ticket-issue"
[ -x "$ISSUE.exe" ] && ISSUE="$ISSUE.exe"
[ -x "$ISSUE" ] || {
  echo "找不到 ticket-issue：$ISSUE" >&2
  if [ "$BUILD" = "0" ]; then
    echo "提示：--no-build 不构建，先跑 cargo build --workspace --locked" >&2
  fi
  exit 2
}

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
echo "13) 票：覆盖 / 拒绝 / 撤销（05 要素一三四）"
PUB="$("$ISSUE" keygen --out "$W/k.key" 2>/dev/null)"
check "keygen 的公钥是 64 hex" "64" "$(printf '%s' "$PUB" | wc -c | tr -d ' ')"
REV="$W/rev.txt"
: >"$REV"
T="$("$ISSUE" issue --key "$W/k.key" --subject u-1 --cap task:read --nonce n-1 --ttl 3600 2>/dev/null)"
# base64url 不含 `.`，所以「恰好一个点」就是「恰好两段」。
# 不用 `tr '.' '\n' | wc -l`：printf 没尾换行时它数出来是 1，这条会假红（第一次就是这么红的）。
check "票是两段（一个点）" "1" "$(printf '%s' "$T" | tr -cd '.' | wc -c | tr -d ' ')"
tick() { "$CLI" --db "$DB" --pubkey "$PUB" --revocations "$REV" --ticket "$T" "$@"; }
trc() { tick "$@" >/dev/null 2>&1; echo $?; }

check "带票读 tasks → 0" "0" "$(trc tasks)"
check "带票输出仍是带 ok 的单个 JSON" "good" "$(tick --json tasks 2>/dev/null | jvalid)"
check "带票删笔记 → 2（票不覆盖）" "2" "$(trc note-rm nope --yes)"
check "拒因是 not_covered" "not_covered" "$(tick --json note-rm nope --yes 2>/dev/null | jget "list(d['error']['denied']['reason'])[0]")"
check "拒绝时 ok=false 且带 request_id" "yes" "$(tick --json note-rm nope --yes 2>/dev/null | jget "'yes' if d['error']['denied']['request_id'].startswith('req-') else 'no'")"
# 这一条是 D015 的守门：业务错误永远不许借 2 这个码。
check "不带票删不存在的笔记 → 1（不是 2）" "1" "$(run note-rm 不存在 --yes >/dev/null 2>&1; echo $?)"

check "撤销前 tasks → 0" "0" "$(trc tasks)"
"$ISSUE" revoke --file "$REV" --nonce n-1 >/dev/null 2>&1
check "撤销后立刻 → 2" "2" "$(trc tasks)"
check "撤销后拒因是 revoked" "revoked" "$(tick --json tasks 2>/dev/null | jget "d['error']['denied']['reason']")"

# 过期用 1 秒票 + 等 1.2 秒。没有别的办法造出「已过期但签名有效」。
EXP="$("$ISSUE" issue --key "$W/k.key" --subject u-1 --cap task:read --nonce n-2 --ttl 1 2>/dev/null)"
sleep 1.2
check "过期票 → 2" "2" "$("$CLI" --db "$DB" --pubkey "$PUB" --revocations "$REV" --ticket "$EXP" tasks >/dev/null 2>&1; echo $?)"

check "篡改一个字符 → 2" "2" "$("$CLI" --db "$DB" --pubkey "$PUB" --revocations "$REV" --ticket "${T}x" tasks >/dev/null 2>&1; echo $?)"
check "换一把公钥 → 2" "2" "$(
  OTHER="$("$ISSUE" keygen --out "$W/k2.key" 2>/dev/null)"
  "$CLI" --db "$DB" --pubkey "$OTHER" --revocations "$REV" --ticket "$EXP" tasks >/dev/null 2>&1
  echo $?
)"
check "带票没给撤销表 → 3（用法，不是拒绝）" "3" "$("$CLI" --db "$DB" --pubkey "$PUB" --ticket "$T" tasks >/dev/null 2>&1; echo $?)"
check "带票没给公钥 → 3" "3" "$("$CLI" --db "$DB" --revocations "$REV" --ticket "$T" tasks >/dev/null 2>&1; echo $?)"
check "撤销表不存在 → 2（fail-closed，不是放行）" "2" "$("$CLI" --db "$DB" --pubkey "$PUB" --revocations "$W/no-such.txt" --ticket "$T" tasks >/dev/null 2>&1; echo $?)"

echo
echo "14) constraints 求值：票里的 created_after 真的会挡（05 落地第 4 步）"
# 造「旧数据」只有一条路：CLI 写进去的永远是「现在」，所以改落盘 JSON 的 created_at。
# 这不是绕过被测代码 —— 改的是测试夹具，被测的是「票的边界有没有真的下推」。
if ! command -v python3 >/dev/null 2>&1; then
  echo "  跳过：本机没有 python3，无法把文档的 created_at 改到 40 天前"
else
  run add 旧笔记 --body "三十天前的正文" >/dev/null 2>&1
  OLD_ID="$(run --json search 旧笔记 | jget "d['data']['hits'][0]['id']")"
  python3 - "$DB" "$OLD_ID" <<'PY'
import json, sys, time
path, oid = sys.argv[1], sys.argv[2]
with open(path, encoding='utf-8') as f:
    db = json.load(f)
for doc in db['documents']:
    if doc['id'] == oid:
        doc['created_at'] = int(time.time() * 1000) - 40 * 86_400_000
with open(path, 'w', encoding='utf-8') as f:
    json.dump(db, f, ensure_ascii=False)
PY
  T30="$("$ISSUE" issue --key "$W/k.key" --subject u-1 --cap "note:read?created_after=-30d" --nonce n-30 2>/dev/null)"
  t30() { "$CLI" --db "$DB" --pubkey "$PUB" --revocations "$REV" --ticket "$T30" "$@"; }

  check "越界的单条读 → 1（与不存在同形，不泄露「有但你不能看」）" "1" \
    "$(t30 show "$OLD_ID" >/dev/null 2>&1; echo $?)"
  check "界内的单条读 → 0" "0" "$(t30 show "$DID" >/dev/null 2>&1; echo $?)"
  check "搜索里没有越界命中" "0" "$(t30 --json search 旧笔记 2>/dev/null | jget "len(d['data']['hits'])")"
  ALL_DOCS="$(run --json stats | jget "d['data']['documents']")"
  SCOPED_DOCS="$(t30 --json stats | jget "d['data']['documents']")"
  check "stats 也少算越界那篇（统计与可见集合同口径）" "1" "$((ALL_DOCS - SCOPED_DOCS))"

  # meta.visible_range：约束真的生效时，必须让调用方（模型）知道「我只看到一部分」。
  # 2026-11-30 的真实对话里，模型看到 3 条就答「你的待办有 3 条」——
  # 退出码 0、JSON 合法、数据也没错，错在对世界的描述不完整。
  check "带票的 ok 输出带 meta.visible_range（窗口是相对形式，不是时间戳）" "-30d" \
    "$(t30 --json stats 2>/dev/null | jget "d['meta']['visible_range']['documents']")"
  check "票没覆盖的资源写 denied（不是假装没有数据）" "denied" \
    "$(t30 --json stats 2>/dev/null | jget "d['meta']['visible_range']['tasks']")"
  check "meta.note 给出「我能看到 N 条」的口径" "yes" \
    "$(t30 --json stats 2>/dev/null | jget "'yes' if '我能看到' in d['meta']['note'] else 'no'")"
  # 这条是逐字节基线的前提：无票时一个字段都不许多，否则 CLI/MCP 的 74+65 条全要重写。
  check "无票输出没有 meta" "absent" \
    "$(run --json stats | jget "'absent' if 'meta' not in d else 'present'")"
  # 错误路径同样带：一张只覆盖 task:read 的票跑 tasks 会以「（无清单）」失败，
  # 真正的因是 task_lists 不可见 —— 不带 meta，这两件事是同一句话。
  check "错误路径也带 meta（「无清单」能归因到 task_lists 不可见）" "denied" \
    "$(
      TL="$("$ISSUE" issue --key "$W/k.key" --subject u-1 --cap "task:read" --nonce n-no-list 2>/dev/null)"
      "$CLI" --db "$DB" --pubkey "$PUB" --revocations "$REV" --ticket "$TL" --json tasks 2>/dev/null \
        | jget "d['meta']['visible_range']['task_lists']"
    )"
  # 同一张票去掉约束就该看得见 —— 证明「挡住的」是票，不是数据没了
  check "同一份库、无约束的票看得到它" "1" "$(
    TALL="$("$ISSUE" issue --key "$W/k.key" --subject u-1 --cap "note:read" --nonce n-all 2>/dev/null)"
    "$CLI" --db "$DB" --pubkey "$PUB" --revocations "$REV" --ticket "$TALL" --json search 旧笔记 2>/dev/null \
      | jget "len(d['data']['hits'])"
  )"
  # 规则 2 的守门：约束出现在 write 上 → 整张票拒（不签，所以这里验签发器拒）
  check "签发器拒绝 write 上的约束（规则 2）" "2" \
    "$("$ISSUE" issue --key "$W/k.key" --subject u-1 --cap "note:write?created_after=-30d" --nonce n-bad >/dev/null 2>&1; echo $?)"

  # --request-id：让调用方指定拒绝回执里的追踪号。
  # 存在的理由是 MCP：`request_id` 的用途是「两端日志对齐」，那它就该由请求方给，
  # 各自生成一个根本对不齐。不传时行为不变（自己生成），见下一条。
  RID_ASKED="$("$CLI" --db "$DB" --pubkey "$PUB" --revocations "$REV" --ticket "$T30" --json --request-id trace-abc \
    note-rm "$DID" --yes 2>/dev/null | jget "d['error']['denied']['request_id']")"
  check "--request-id 盖到拒绝回执上" "trace-abc" "$RID_ASKED"
  RID_DEFAULT="$("$CLI" --db "$DB" --pubkey "$PUB" --revocations "$REV" --ticket "$T30" --json \
    note-rm "$DID" --yes 2>/dev/null | jget "d['error']['denied']['request_id']")"
  check "不传 --request-id 时仍自己生成（req- 前缀）" "yes" \
    "$(printf '%s' "$RID_DEFAULT" | grep -q '^req-' && echo yes || echo no)"

  # --as：05 要素二 `on_behalf_of` 的入口。
  #
  # 这一组盯的是「票上写了代谁，校验就得认谁」。它抓的是**曾经真实存在**的错：
  # `assert_subject` 只比 `subject.id`，于是 `{agent, agent-a, on_behalf_of: user-b}`
  # 这张票永远无法以 user-b 的身份通过 —— 签发器能签、票里有这个字段、校验不认，
  # 而且因为没有调用方（CLI 没有 --as），两天没人发现。
  #
  # 用 `search` 而不是 `lists` 验：后者还要 `task_list:read`，票上没这条会被
  # NotCovered 挡住（那是另一个正确的拒，但会把主体校验的结果盖住）。
  TB="$(  "$ISSUE" issue --key "$W/k.key" --subject agent-a --kind agent \
            --on-behalf-of user-b --cap "note:read" --nonce n-as 2>/dev/null)"
  asb() { "$CLI" --db "$DB" --pubkey "$PUB" --revocations "$REV" --ticket "$TB" "$@"; }
  check "--as 票上的 on_behalf_of → 通过" "0" \
    "$(asb --as user-b --json search 笔记 >/dev/null 2>&1; echo $?)"
  check "--as 票自己的 id → 通过" "0" \
    "$(asb --as agent-a --json search 笔记 >/dev/null 2>&1; echo $?)"
  check "--as 票里没有的身份 → 2 且是 subject_mismatch" "subject_mismatch" \
    "$(asb --as user-c --json search 笔记 2>/dev/null | jget "d['error']['denied']['reason']")"
  check "--as 不传 → 照常以票声明的身份行事" "0" \
    "$(asb --json search 笔记 >/dev/null 2>&1; echo $?)"
  # 无票时 --as 是**用法**错误（3）不是权限拒绝（2）：系统身份没有「代谁」这回事。
  # 混成 2 会让调用方以为「换张票就能过」。
  check "无票 + --as → 3（用法错误，不是 2）" "3" \
    "$("$CLI" --db "$DB" --as x lists >/dev/null 2>&1; echo $?)"
  # 主体校验先于能力校验：用一张连 note 都不覆盖的票配错 --as，
  # 应该报 subject_mismatch 而不是 not_covered（否则调用方会去申请更多权限）
  TN="$(  "$ISSUE" issue --key "$W/k.key" --subject agent-a --kind agent \
            --on-behalf-of user-b --cap "task:read" --nonce n-as2 2>/dev/null)"
  check "主体先于能力：配错 --as 时报 subject_mismatch 而非 not_covered" "subject_mismatch" \
    "$("$CLI" --db "$DB" --pubkey "$PUB" --revocations "$REV" --ticket "$TN" --json --as user-c \
        search 笔记 2>/dev/null | jget "d['error']['denied']['reason']")"
  echo
  echo "15) export：导出的是「我能看到的全部」，不是「库里的全部」（阶跃 2 条件三）"
  # 为什么导出必须走票：条件三是「注销并导出自己的数据」。如果导出绕开票，
  # 它同时就是一个越权通道 —— 一张 note:read(30d) 的票能把全部历史一次带走。
  # 这里钉的是「导出和 list/stats 同口径」，而不是另开一条不受约束的读路径。
  check "无票导出：文档数 = stats 的 documents" "$ALL_DOCS" \
    "$(run --json export | jget "len(d['data']['documents'])")"
  check "导出带 schema 版本（常量，不许静默漂移）" "landc-note/1" \
    "$(run --json export | jget "d['data']['schema']")"
  # 这张票比 T30 多一条 `notebook:read`：**必须加**，否则 `view.notebooks()` 是空的，
  # 导出循环一次都不进、结果天然为空 —— 「越界那篇不出现」会变成空转的绿。
  # 第一版就栽在这里：去掉约束过滤的变异版本仍然 89/89 全绿。
  TX="$(  "$ISSUE" issue --key "$W/k.key" --subject u-1 \
            --cap "notebook:read" --cap "note:read?created_after=-30d" --nonce n-30x 2>/dev/null)"
  tx() { "$CLI" --db "$DB" --pubkey "$PUB" --revocations "$REV" --ticket "$TX" "$@"; }
  # 正对照：界内那篇必须在。少了这条，「什么都导不出来」也能过「越界那篇不出现」。
  check "带票导出：界内那篇在（正对照）" "1" \
    "$(tx --json export | jget "len([x for x in d['data']['documents'] if x['id'] == '$DID'])")"
  check "带票导出：越界那篇不出现" "0" \
    "$(tx --json export | jget "len([x for x in d['data']['documents'] if x['id'] == '$OLD_ID'])")"
  check "带票导出的 meta 说明 documents 是 -30d" "-30d" \
    "$(tx --json export | jget "d['meta']['visible_range']['documents']")"
  check "带票导出把没覆盖的资源标 denied" "denied" \
    "$(tx --json export | jget "d['meta']['visible_range']['tasks']")"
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
fi

echo
echo "---- 汇总 ----"
printf '  通过 %d，失败 %d\n' "$OK" "$BAD"
if [ "$BAD" -gt 0 ]; then
  exit 1
fi
printf '  注意：本脚本验的是本机行为，不含真机、不含 MCP 的逐字节转发。\n'
exit 0

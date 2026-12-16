#!/usr/bin/env bash
# MCP 与 CLI 的「逐字节一致」契约自检。
#
# 为什么必须单独一份：05 落地表第 5/6 步的验收是「CLI 与 MCP 对同一请求返回
# 逐字节相同」。这条只在**真 exe 跑起来**时才有意义 —— Rust 单元测试能验
# 「参数 → argv」的映射对不对，验不了「MCP 有没有偷偷重新序列化」。
#
# 用法：
#   bash tooling/mcp-contract.sh            # 构建后跑
#   bash tooling/mcp-contract.sh --no-build # 用现有产物
#
# 退出码：0 全过｜1 有失败｜2 环境不满足
#
# # 两处刻意的做法
#
# 1. **读命令逐字节，写命令归一化后逐字节。** 写命令的返回里有 `updated_at` /
#    `completed_at`，那是执行时刻，两次进程调用必然不同 —— 这是物理事实，不是实现瑕疵。
#    `LANDCNOTE_FREEZE_NOW_MS` 帮不上忙：它是 `#[cfg(test)]` 的，只活在 `cargo test`
#    的构建里（有意如此：生产环境不该存在「时间静止」这种可能）。所以写命令统一
#    「把执行时刻与 id 换成占位符后比」，其余每个字节仍然必须相同。
#    （`note_create` 的 id 还含 pid，两个进程天然不同 —— 那是「跨实例 id 不撞车」的代价。）
# 2. **DB 路径走 `cygpath -m`**。Git Bash 的 `/tmp/...` 交给 Rust 会被解析成
#    `Z:\tmp\...`，脚本里的 cleanup 就删不到真实文件，临时库会留在盘上。
#
# # 一个踩过的坑（写在这里免得下次重踩）
#
# 正文里有换行时，**不要**用 `printf`/`$(...)` 把请求拼出来再喂 MCP：
# Windows 上 python 的 `print` 会把结尾的 `\n` 写成 `\r\n`，命令替换只吃掉 `\n`，
# `\r` 就混进 JSON 里，最终落库的正文多一个回车。凡是正文参与构造的地方，
# 一律「先写文件、python 从文件按二进制读、输出到文件」，再 `< file` 喂进去。
#
# 覆盖不到：MCP 客户端（WorkBuddy / Claude Desktop）里的真实握手与 tool 选择。
# 那些只能在宿主里点验，本脚本不假装验过。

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

CLI="$ROOT/rust/target/debug/note-cli"; [ -x "$CLI.exe" ] && CLI="$CLI.exe"
MCP="$ROOT/rust/target/debug/note-mcp"; [ -x "$MCP.exe" ] && MCP="$MCP.exe"
ISSUE="$ROOT/rust/target/debug/ticket-issue"; [ -x "$ISSUE.exe" ] && ISSUE="$ISSUE.exe"

if [ "$BUILD" -eq 1 ]; then
  echo "构建 note-cli + note-mcp + ticket-issue …"
  ( cd "$ROOT/rust" && cargo build --offline -p note-cli -p note-mcp -p ticket-issue ) || {
    echo "构建失败" >&2; exit 2
  }
fi
for f in "$CLI" "$MCP" "$ISSUE"; do
  [ -x "$f" ] || {
    echo "找不到可执行文件：$f" >&2
    if [ "$BUILD" = "0" ]; then
      echo "提示：--no-build 不构建，先跑 cargo build --workspace --locked" >&2
    fi
    exit 2
  }
done

W="$(mktemp -d)"
cleanup() {
  [ -n "${W:-}" ] && find "$W" -type f -delete 2>/dev/null
  [ -n "${W:-}" ] && find "$W" -depth -type d -exec rmdir {} + 2>/dev/null
}
trap cleanup EXIT

OK=0
BAD=0
check() { # 描述 期望 实际
  if [ "$2" = "$3" ]; then
    printf '  \033[32m✔\033[0m %s\n' "$1"; OK=$((OK + 1))
  else
    printf '  \033[31m✗\033[0m %s\n      期望：%s\n      实际：%s\n' "$1" "$2" "$3"; BAD=$((BAD + 1))
  fi
}
diffcheck() { # 描述 左文件 右文件
  if cmp -s "$2" "$3"; then
    printf '  \033[32m✔\033[0m %s\n' "$1"; OK=$((OK + 1))
  else
    printf '  \033[31m✗\033[0m %s\n' "$1"
    printf '      MCP: %s\n      CLI: %s\n' "$(head -c 400 "$2")" "$(head -c 400 "$3")"
    BAD=$((BAD + 1))
  fi
}

jget() { python3 -c "import sys,json;d=json.load(sys.stdin);print($1)" 2>/dev/null; }

# Git Bash 的 `/tmp/...` 交给 Rust 会被解析成 `Z:\tmp\...`（MSYS 只转换 argv，不转换
# 环境变量），脚本的 cleanup 就删不到真实文件。cygpath 换成 Windows 路径；
# Linux/CI 上没有 cygpath，原样用即可。
winpath() { if command -v cygpath >/dev/null 2>&1; then cygpath -m "$1"; else printf '%s' "$1"; fi; }

# 从一条 JSON-RPC 响应里取出 tool 的 text，**按字节**写到 stdout 并补一个换行。
# 不用 print：它会给结尾补 \r。这里要的是「与 CLI 的 stdout 完全相同」。
text_of() {
  python3 -c "
import sys, json
r = json.load(sys.stdin)
sys.stdout.buffer.write(r['result']['content'][0]['text'].encode('utf-8') + b'\n')
"
}

DB="$(winpath "$W")/note.json"
export LANDCNOTE_DB="$DB"
export LANDCNOTE_CLI="$CLI"
# 行为边界（D140）：本契约按全量 7 tool + 票链路测，显式开 full。
# 不设时默认是 write（6 个、不含 note_delete）—— 见 3b 的检查。
export LANDCNOTE_MODE=full

# 每跑一次 MCP，err 里会留一行 `[note-mcp] <tool> exit=N request_id=…`。
# 从那里把 request_id 抓回来，CLI 的对照跑用同一个 —— 这样连拒绝回执里的
# request_id 都能逐字节对上，不需要把任何字段做归一化。
rid_of() { sed -n 's/.*request_id=\([^ ]*\).*/\1/p' "$W/mcp.err" | tail -1; }

CLI_AUTH=()   # 对照跑时追加的票参数；默认空 = 本地全权身份

# 一次 MCP 调用 → 抽出 text；再用同一个 request_id 跑一次 CLI；比对。
cmp_tool() { # 描述 request_json -- CLI 参数…
  local desc="$1" req="$2"
  shift 3
  : > "$W/mcp.err"
  if ! printf '%s\n' "$req" | "$MCP" >"$W/resp.json" 2>>"$W/mcp.err"; then
    printf '  \033[31m✗\033[0m %s（MCP 进程退出非 0）\n' "$desc"; BAD=$((BAD + 1)); return
  fi
  text_of <"$W/resp.json" >"$W/a.txt" || {
    printf '  \033[31m✗\033[0m %s（响应里取不出 text：%s）\n' "$desc" "$(head -c 200 "$W/resp.json")"
    BAD=$((BAD + 1)); return
  }
  local rid; rid="$(rid_of)"
  "$CLI" --json --db "$DB" --request-id "$rid" ${CLI_AUTH[@]+"${CLI_AUTH[@]}"} "$@" >"$W/b.txt" 2>/dev/null
  diffcheck "$desc" "$W/a.txt" "$W/b.txt"
}

req() { # tool 名 arguments_json → 一整行 JSON-RPC 请求
  printf '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"%s","arguments":%s}}' "$1" "$2"
}

# 把「执行时刻」与 id 换成占位符。只用于**写命令**，理由见文件头。
# 字段少一个就会红 —— 这不是容错，是「差异只允许出现在这几处」的断言。
norm_exec() {
  sed -E 's/"(created_at|updated_at|completed_at)":[0-9]+/"\1":<t>/g; s/"id":"[^"]*"/"id":"<id>"/g' "$1"
}

# 与 cmp_tool 相同，只多一步归一化。
cmp_tool_norm() { # 描述 request_json -- CLI 参数…
  local desc="$1" req="$2"
  shift 3
  : > "$W/mcp.err"
  if ! printf '%s\n' "$req" | "$MCP" >"$W/resp.json" 2>>"$W/mcp.err"; then
    printf '  \033[31m✗\033[0m %s（MCP 进程退出非 0）\n' "$desc"; BAD=$((BAD + 1)); return
  fi
  text_of <"$W/resp.json" >"$W/a.txt" || {
    printf '  \033[31m✗\033[0m %s（响应里取不出 text）\n' "$desc"; BAD=$((BAD + 1)); return
  }
  local rid; rid="$(rid_of)"
  "$CLI" --json --db "$DB" --request-id "$rid" ${CLI_AUTH[@]+"${CLI_AUTH[@]}"} "$@" >"$W/b.txt" 2>/dev/null
  norm_exec "$W/a.txt" >"$W/a.norm"
  norm_exec "$W/b.txt" >"$W/b.norm"
  diffcheck "$desc" "$W/a.norm" "$W/b.norm"
}

echo
echo "1) 启动自检（fail-closed，不猜路径）"
out="$( (unset LANDCNOTE_DB; "$MCP" </dev/null) 2>&1 )"
check "不给 LANDCNOTE_DB → 启动失败" "1" \
  "$( (unset LANDCNOTE_DB; "$MCP" </dev/null >/dev/null 2>&1); echo $? )"
check "失败原因直接说 LANDCNOTE_DB" "yes" "$(printf '%s' "$out" | grep -q LANDCNOTE_DB && echo yes || echo no)"
check "只给票不给公钥 → 启动失败" "1" \
  "$( (LANDCNOTE_TICKET=x "$MCP" </dev/null >/dev/null 2>&1); echo $? )"

echo
echo "2) 握手"
RESP="$(printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}' | "$MCP" 2>/dev/null)"
# 只回自己实现的版本，**不回显**客户端要的。
# 回显看着"更兼容"，实际是声明了一个没实现的版本号：客户端照新版本语义发请求，
# 错了才发现，症状离根因很远。spec 的做法是「服务器回自己的，客户端自己决定要不要断」——
# 断开看得见，假装支持看不见。这条断言 2026-11-29 从"回显"改过来，
# 起因是官方 SDK 客户端一接上去就问「你到底是哪个版本」。
check "protocolVersion 回自己的（不回显客户端要的）" "2024-11-05" \
  "$(printf '%s' "$RESP" | jget "d['result']['protocolVersion']")"
RESP2="$(printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"1999-01-01"}}' | "$MCP" 2>/dev/null)"
check "要一个不存在的版本也回自己的（不装懂）" "2024-11-05" \
  "$(printf '%s' "$RESP2" | jget "d['result']['protocolVersion']")"
check "声明 tools 能力" "True" "$(printf '%s' "$RESP" | jget "'tools' in d['result']['capabilities']")"
check "serverInfo.name" "landc-note" "$(printf '%s' "$RESP" | jget "d['result']['serverInfo']['name']")"
check "initialize 里带 instructions（模型最容易把删除当整理）" "True" \
  "$(printf '%s' "$RESP" | jget "'instructions' in d['result']")"
OUT="$(printf '%s\n' '{"jsonrpc":"2.0","method":"notifications/initialized"}' | "$MCP" 2>/dev/null)"
check "通知不产生任何响应" "0" "$(printf '%s' "$OUT" | wc -c | tr -d ' ')"
check "ping 有 result" "True" \
  "$(printf '%s\n' '{"jsonrpc":"2.0","id":9,"method":"ping"}' | "$MCP" 2>/dev/null | jget "'result' in d")"

echo
echo "3) tools/list（数量与名字都是闭集）"
TOOLS="$(printf '%s\n' '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' | "$MCP" 2>/dev/null)"
check "恰好 7 个 tool" "7" "$(printf '%s' "$TOOLS" | jget "len(d['result']['tools'])")"
check "名字集合固定" "lists,note_create,note_delete,note_read,search,task_done,tasks" \
  "$(printf '%s' "$TOOLS" | jget "','.join(sorted(t['name'] for t in d['result']['tools']))")"
check "每个 tool 的 inputSchema 都是 object" "True" \
  "$(printf '%s' "$TOOLS" | jget "all(t['inputSchema']['type']=='object' for t in d['result']['tools'])")"
check "每个 tool 都有 description" "True" \
  "$(printf '%s' "$TOOLS" | jget "all(bool(t.get('description')) for t in d['result']['tools'])")"

echo
echo "3b) 行为边界（D140）：不设 LANDCNOTE_MODE = write（6 个，不含 note_delete）"
DEF_TOOLS="$(printf '%s\n' '{"jsonrpc":"2.0","id":3,"method":"tools/list"}' | (unset LANDCNOTE_MODE; "$MCP") 2>/dev/null)"
check "默认 6 个 tool" "6" "$(printf '%s' "$DEF_TOOLS" | jget "len(d['result']['tools'])")"
check "默认不含 note_delete" "False" \
  "$(printf '%s' "$DEF_TOOLS" | jget "'note_delete' in [t['name'] for t in d['result']['tools']]")"

echo
echo "4) 逐字节一致 · 成功路径（每个 tool 一次 cmp）"
"$CLI" --json --db "$DB" add 旧笔记 --body "上周的内容" >/dev/null
"$CLI" --json --db "$DB" add 周报 --body "这周做了三件事" >/dev/null
LID="$("$CLI" --json --db "$DB" lists | jget "d['data']['lists'][0]['id']")"
"$CLI" --json --db "$DB" task-add "写 MCP 契约" --list "$LID" >/dev/null
"$CLI" --json --db "$DB" task-add "看 CI" --list "$LID" >/dev/null
TID="$("$CLI" --json --db "$DB" tasks --open | jget "d['data']['tasks'][0]['id']")"
DID="$("$CLI" --json --db "$DB" search 周报 | jget "d['data']['hits'][0]['id']")"

cmp_tool "lists" "$(req lists '{}')" -- lists
cmp_tool "tasks" "$(req tasks '{}')" -- tasks
cmp_tool "tasks --open（出口条件一要的那一步）" "$(req tasks '{"open":true}')" -- tasks --open
cmp_tool "tasks --tree" "$(req tasks '{"tree":true}')" -- tasks --tree
cmp_tool "tasks --list+--open+--since" \
  "$(req tasks "{\"list\":\"$LID\",\"open\":true,\"since\":\"-30d\"}")" -- tasks --list "$LID" --open --since -30d
cmp_tool "search" "$(req search '{"query":"周报"}')" -- search 周报
cmp_tool "search --kind doc" "$(req search '{"query":"周报","kind":"doc"}')" -- search --kind doc 周报
cmp_tool "note_read" "$(req note_read "{\"id\":\"$DID\"}")" -- show "$DID"

# 正文走 stdin（`--body @-`）。请求从文件生成、正文从文件读，不走 shell 变量拼接
# —— 原因见文件头「一个踩过的坑」。
printf '%s' "$(printf '第一行\n第二行 "带引号" --body 不是开关')" >"$W/body.txt"
python3 - "$W/body.txt" >"$W/req.json" <<'PY'
import json, sys
body = open(sys.argv[1], "r", encoding="utf-8", newline="").read()
print(json.dumps({
    "jsonrpc": "2.0", "id": 1, "method": "tools/call",
    "params": {"name": "note_create",
               "arguments": {"title": '带引号 "标题" --body 陷阱', "body": body}},
}))
PY
: >"$W/mcp.err"
"$MCP" <"$W/req.json" >"$W/resp.json" 2>>"$W/mcp.err"
text_of <"$W/resp.json" >"$W/a.txt"
RID="$(rid_of)"
"$CLI" --json --db "$DB" --request-id "$RID" add --body @- -- '带引号 "标题" --body 陷阱' \
  <"$W/body.txt" >"$W/b.txt" 2>/dev/null
# id 形如 `<毫秒>_<pid>_<seq>`：两个进程的 pid 天然不同，所以 id 与执行时刻
# 都要归一化，其余（正文、标题、字段集合）比真的。
norm_exec "$W/a.txt" >"$W/a.norm"
norm_exec "$W/b.txt" >"$W/b.norm"
diffcheck "note_create（执行时刻归一化后逐字节相同）" "$W/a.norm" "$W/b.norm"
check "带引号与 --body 的标题没被当开关" "1" \
  "$(grep -c '标题' "$W/a.txt" | tr -d ' ')"
# 正文是否原样落库：直接读库文件，期望值从文件读（不经 argv）
check "正文的换行与引号原样落库" "yes" \
  "$(python3 - "$DB" "$W/body.txt" <<'PY'
import json, sys
db = json.load(open(sys.argv[1], encoding="utf-8"))
want = open(sys.argv[2], "r", encoding="utf-8", newline="").read()
print("yes" if any(d["content"] == want for d in db["documents"]) else "no")
PY
)"

cmp_tool_norm "task_done（出口条件二那条命令）" \
  "$(req task_done "{\"id\":\"$TID\"}")" -- task-done "$TID"
cmp_tool_norm "task_done --undo" "$(req task_done "{\"id\":\"$TID\",\"undo\":true}")" -- task-done "$TID" --undo

# `--yes` 必须真的传下去。注意**不能靠上面的拒绝对比来验**：权限检查（Gate）
# 在 `--yes` 检查之前，只读票下无论带不带 `--yes` 都返回同一份 denied —— 
# 这条差异被挡住，第一次写契约时就是这么漏的。所以这里在**无票**路径上验：
# 漏传 `--yes` → CLI 返回 3「确认请加 --yes」，笔记不会被删。
"$CLI" --json --db "$DB" add 待删的 --body "删掉我" >/dev/null
GID="$("$CLI" --json --db "$DB" search 待删的 | jget "d['data']['hits'][0]['id']")"
check "无票时 note_delete 真的删掉（--yes 由 MCP 补，漏传会是 3）" "False" \
  "$(printf '%s\n' "$(req note_delete "{\"id\":\"$GID\"}")" | "$MCP" 2>/dev/null | jget "d['result']['isError']")"
check "删完它真的没了" "1" "$("$CLI" --json --db "$DB" show "$GID" >/dev/null 2>&1; echo $?)"

echo
echo "5) 逐字节一致 · 拒绝路径（出口条件三的「删不掉」）"
PUB="$("$ISSUE" keygen --out "$W/k.key" 2>/dev/null)"
: >"$W/rev.txt"
TICKET="$("$ISSUE" issue --key "$W/k.key" --subject u-1 --cap "note:read" --nonce n-ro 2>/dev/null)"
export LANDCNOTE_TICKET="$TICKET"
export LANDCNOTE_PUBKEY="$PUB"
export LANDC_REVOCATIONS="$W/rev.txt"
CLI_AUTH=(--pubkey "$PUB" --revocations "$W/rev.txt" --ticket "$TICKET")

# 「删不掉」必须由票回答，不能由「MCP 没暴露删除」回答 —— 所以 note_delete 存在。
cmp_tool "note_delete 在只读票下被拒（与 CLI 逐字节相同）" \
  "$(req note_delete "{\"id\":\"$DID\"}")" -- note-rm "$DID" --yes
check "拒绝走 isError=true" "True" "$(jget "d['result']['isError']" <"$W/resp.json")"
check "拒因是 not_covered/note/delete" "note/delete" \
  "$(jget "d['result']['content'][0]['text']" <"$W/resp.json" \
    | jget "d['error']['denied']['reason']['not_covered']['resource'] + '/' + d['error']['denied']['reason']['not_covered']['action']")"
check "同一张票读得到（不是票废了）" "0" \
  "$("$CLI" --json --db "$DB" --pubkey "$PUB" --revocations "$W/rev.txt" --ticket "$TICKET" show "$DID" >/dev/null 2>&1; echo $?)"

# request_id 必须是「每次一个新的追踪号」。若两次相同，说明它被写死了，
# 「两端日志对齐」就成了假对齐。
next_rid() { : >"$W/mcp.err"; printf '%s\n' "$(req note_delete "{\"id\":\"$DID\"}")" | "$MCP" >/dev/null 2>>"$W/mcp.err"; rid_of; }
R1="$(next_rid)"; R2="$(next_rid)"
check "两次调用的 request_id 不同" "yes" "$([ -n "$R1" ] && [ "$R1" != "$R2" ] && echo yes || echo no)"
check "request_id 带 mcp 前缀（一眼看出是谁发的）" "yes" "$(case "$R1" in mcp-*) echo yes;; *) echo no;; esac)"
unset LANDCNOTE_TICKET LANDCNOTE_PUBKEY LANDC_REVOCATIONS

echo
echo "5a) 约束可见性：meta.visible_range 必须透到 MCP（模型看到的 = CLI 看到的）"
# 这一段的存在理由就是 2026-11-30 那次真实对话：票挡掉了 10 月的两条，模型看到 3 条
# 就答「你的待办有 3 条」。**模型没有第二个信息源** —— 它只拿到 tool 返回的那段文本。
# 所以「CLI 里有 meta」不够，必须证明它原样出现在 MCP 的 content[0].text 里。
T30M="$("$ISSUE" issue --key "$W/k.key" --subject u-1 --cap "note:read?created_after=-30d" --nonce n-30m 2>/dev/null)"
export LANDCNOTE_TICKET="$T30M"
export LANDCNOTE_PUBKEY="$PUB"
export LANDC_REVOCATIONS="$W/rev.txt"
CLI_AUTH=(--pubkey "$PUB" --revocations "$W/rev.txt" --ticket "$T30M")

cmp_tool "带约束的票搜同一份库，MCP 与 CLI 逐字节相同（meta 一起）" \
  "$(req search "{\"query\":\"重构\"}")" -- search 重构
check "MCP 侧也看得到 documents 的窗口（-30d，相对形式）" "-30d" \
  "$(jget "d['meta']['visible_range']['documents']" <"$W/a.txt")"
check "MCP 侧也看得到 note 里「我能看到 N 条」的口径" "yes" \
  "$(jget "'yes' if '我能看到' in d['meta']['note'] else 'no'" <"$W/a.txt")"
check "票没覆盖的资源在 MCP 侧同样写 denied" "denied" \
  "$(jget "d['meta']['visible_range']['tasks']" <"$W/a.txt")"
CLI_AUTH=()
unset LANDCNOTE_TICKET LANDCNOTE_PUBKEY LANDC_REVOCATIONS

echo
echo "5b) 身份声明（LANDCNOTE_ACT_AS = 05 要素二 on_behalf_of 的 MCP 入口）"
# 身份是**宿主的配置**，不是 tool 参数：模型一次 arguments 就能改写审计的话，
# 「代谁操作」就失去意义了。这一组同时验「配错被拒」和「模型改不了」。
export LANDCNOTE_PUBKEY="$PUB"
export LANDC_REVOCATIONS="$W/rev.txt"
# 票：agent-a 代 user-b 操作（签发器早就能签，数据平面入口是 2026-11-29 才通的）
# 代谁：本脚本的数据都是无票（本地身份）建的，归属 `u-1`（D054）。
# 所以票必须代表 `u-1`，否则读不到 —— 那读不到不是「代操坏了」，是归属隔离在按设计工作。
# 「as 的身份 ≠ agent 自己的 id」这个用例意图不变：票的主体仍是 agent-a。
TB="$("$ISSUE" issue --key "$W/k.key" --subject agent-a --kind agent \
       --on-behalf-of u-1 --cap "note:read" --nonce n-as 2>/dev/null)"
export LANDCNOTE_TICKET="$TB"

export LANDCNOTE_ACT_AS=user-c
CLI_AUTH=(--pubkey "$PUB" --revocations "$W/rev.txt" --ticket "$TB" --as user-c)
cmp_tool "配错身份（--as user-c）被拒，且两端逐字节相同" \
  "$(req note_read "{\"id\":\"$DID\"}")" -- show "$DID"
check "配错身份 → subject_mismatch" "subject_mismatch" \
  "$(jget "d['error']['denied']['reason']" <"$W/a.txt")"

export LANDCNOTE_ACT_AS=u-1
CLI_AUTH=(--pubkey "$PUB" --revocations "$W/rev.txt" --ticket "$TB" --as u-1)
cmp_tool "代操身份（--as u-1）读得到，且两端逐字节相同" \
  "$(req note_read "{\"id\":\"$DID\"}")" -- show "$DID"
check "代操身份下 ok=true" "True" "$(jget "d['ok']" <"$W/a.txt")"

# 这条是防「身份从参数走」的回归。以前验的是「多给的 `as` 被丢掉，结果仍按
# LANDCNOTE_ACT_AS」，2026-11-29 之后更强：`as` 根本不在 note_read 的参数表里，
# 请求在 MCP 侧就被 -32602 拒掉 —— 模型**无法表达**「我现在是谁」。
# （为什么从「忽略」改成「拒绝」：官方 SDK 客户端不会拿 inputSchema 校验 arguments，
#  忽略的后果是模型以为生效了，然后汇报一个它没做的事。）
OUT_AS="$(printf '%s\n' "$(req note_read "{\"id\":\"$DID\",\"as\":\"user-c\"}")" | "$MCP" 2>/dev/null)"
check "tool 参数里塞 as → -32602（不是静默忽略）" "-32602" "$(printf '%s' "$OUT_AS" | jget "d['error']['code']")"
check "报错点名了那个参数" "yes" \
  "$(printf '%s' "$OUT_AS" | jget "d['error']['message']" | grep -q 'as' && echo yes || echo no)"

check "无票 + LANDCNOTE_ACT_AS → 启动失败（身份来自票，不来自环境变量）" "1" \
  "$( (unset LANDCNOTE_TICKET; "$MCP" </dev/null >/dev/null 2>&1); echo $? )"

CLI_AUTH=()
unset LANDCNOTE_TICKET LANDCNOTE_PUBKEY LANDC_REVOCATIONS LANDCNOTE_ACT_AS

echo
echo "5c) 拒因全覆盖：六种，每种都要两端逐字节相同"
# 05 第 5 步的验收按**拒因**逐条算，不是「跑通一条算一条」。这一段把剩下的
# 四种补齐（not_covered / subject_mismatch 已在 5 与 5b 里），并把「枚举里有几种」
# 钉死。**没有产生者的拒因写不出跨端断言** —— `NoTicket` / `ConstraintViolated`
# 就是补这一段时暴露出来的（D028），留着它们等于让每个读协议的人都以为有七种。

# 从拒绝回执里取拒因名。reason 是外部标签枚举：无载荷的是字符串，
# 带载荷的是单键对象（如 {"malformed":{"detail":"…"}}）。
reason_of() {
  jget "(lambda r: (list(r)[0] if isinstance(r, dict) else r))(d['error']['denied']['reason'])" <"$1"
}

export LANDCNOTE_PUBKEY="$PUB"
export LANDC_REVOCATIONS="$W/rev.txt"

# (1) malformed：票在传输里被截断（复制掉几个字符是最常见的形态）
TM="${TICKET:0:24}"
export LANDCNOTE_TICKET="$TM"
CLI_AUTH=(--pubkey "$PUB" --revocations "$W/rev.txt" --ticket "$TM")
cmp_tool "malformed · 截断的票" "$(req note_read "{\"id\":\"$DID\"}")" -- show "$DID"
check "拒因是 malformed" "malformed" "$(reason_of "$W/a.txt")"

# (2) expired：签一张 1 秒的票，等它过期。不去改系统时间——那验的是别的东西。
TE="$("$ISSUE" issue --key "$W/k.key" --subject u-1 --cap "note:read" --nonce n-exp --ttl 1 2>/dev/null)"
sleep 2
export LANDCNOTE_TICKET="$TE"
CLI_AUTH=(--pubkey "$PUB" --revocations "$W/rev.txt" --ticket "$TE")
cmp_tool "expired · 过期票" "$(req note_read "{\"id\":\"$DID\"}")" -- show "$DID"
check "拒因是 expired" "expired" "$(reason_of "$W/a.txt")"

# (3) revoked：撤销之后同一条命令
TRV="$("$ISSUE" issue --key "$W/k.key" --subject u-1 --cap "note:read" --nonce n-rvk 2>/dev/null)"
"$ISSUE" revoke --file "$W/rev.txt" --nonce n-rvk >/dev/null
export LANDCNOTE_TICKET="$TRV"
CLI_AUTH=(--pubkey "$PUB" --revocations "$W/rev.txt" --ticket "$TRV")
cmp_tool "revoked · 已撤销的票" "$(req note_read "{\"id\":\"$DID\"}")" -- show "$DID"
check "拒因是 revoked" "revoked" "$(reason_of "$W/a.txt")"

# (4) unavailable：撤销表不在。这是 fail-closed 的落点 ——
# 文件没了不能当成「没有撤销记录」，同时它也是唯一一种「值得重试」的拒因。
mv "$W/rev.txt" "$W/rev.hidden"
CLI_AUTH=(--pubkey "$PUB" --revocations "$W/rev.txt" --ticket "$TRV")
cmp_tool "unavailable · 撤销表缺失（fail-closed）" "$(req note_read "{\"id\":\"$DID\"}")" -- show "$DID"
check "拒因是 unavailable" "unavailable" "$(reason_of "$W/a.txt")"
check "unavailable 是唯一 retryable 的拒因" "True" \
  "$(jget "d['error']['denied']['retryable']" <"$W/a.txt")"
mv "$W/rev.hidden" "$W/rev.txt"

CLI_AUTH=()
unset LANDCNOTE_TICKET LANDCNOTE_PUBKEY LANDC_REVOCATIONS

# 枚举必须恰好是这六种，且与上面每一条断言一一对应。
# 加一种而不补断言 → 这里红。这是「协议说几种、代码里就有几种」的唯一保障：
# 反过来也成立 —— 删掉一种而没删断言，上面某条会因为 `reason_of` 取不到而红。
#
# 枚举本体**不在本仓库**了：2026-12-08 迁进 `LandcClientFrame/rust/kit-ticket`
# （D064，一份实现三个应用）。这里改成从 path 依赖的位置去读 —— 检查器的取数位置
# 必须跟着代码走，否则它只会给出「实际：」一个空字符串，看起来像断言写错了。
# 文件读不到时**明确报错退出**，不把「找不到」当成「零种」。
KIT_TICKET="$ROOT/../LandcClientFrame/rust/kit-ticket/src/ticket.rs"
if [ ! -f "$KIT_TICKET" ]; then
  echo "找不到共享库源码：$KIT_TICKET" >&2
  echo "core-note 的 kit 依赖是 path 依赖（../../../LandcClientFrame/rust/kit-*），" >&2
  echo "这一段需要整个 repos/ 同级目录存在；单独 clone 本仓库时它必然缺。" >&2
  exit 2
fi
VARIANTS="$(sed -n '/^pub enum DenyReason {/,/^}/p' "$KIT_TICKET" \
  | grep -oE '^ {4}[A-Z][A-Za-z]+' | tr -d ' ' | sort | paste -sd, -)"
check "拒因枚举恰好六种（每种都有跨端断言）" \
  "Expired,Malformed,NotCovered,Revoked,SubjectMismatch,Unavailable" "$VARIANTS"

echo
echo "6) 错误形状（MCP 只造一种错：-32602）"
jcode() { jget "d['error']['code']"; }
check "坏 JSON → -32700" "-32700" "$(printf '%s\n' '{坏' | "$MCP" 2>/dev/null | jcode)"
check "未知方法 → -32601" "-32601" \
  "$(printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"nope"}' | "$MCP" 2>/dev/null | jcode)"
check "未知 tool → -32602" "-32602" \
  "$(printf '%s\n' "$(req nope '{}')" | "$MCP" 2>/dev/null | jcode)"
OUT="$(printf '%s\n' "$(req search '{}')" | "$MCP" 2>/dev/null)"
check "缺必填 query → -32602" "-32602" "$(printf '%s' "$OUT" | jcode)"
check "错误信息点名缺哪个字段" "yes" "$(printf '%s' "$OUT" | jget "d['error']['message']" | grep -q query && echo yes || echo no)"
check "arguments 不是对象 → -32602" "-32602" \
  "$(printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"lists","arguments":[1]}}' | "$MCP" 2>/dev/null | jcode)"
check "arguments 缺省（合法）→ 正常执行" "False" \
  "$(printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"lists"}}' | "$MCP" 2>/dev/null \
    | jget "d['result']['isError']")"

# 参数形状：多给的字段、错的类型都要拒。理由不是洁癖 —— 官方 SDK 客户端不校验
# arguments，模型多塞的 `since` 会被一路丢掉，然后它向你汇报「只查了最近 7 天」。
OUT_UNK="$(printf '%s\n' "$(req search '{"query":"周报","limit":10}')" | "$MCP" 2>/dev/null)"
check "未知参数 → -32602" "-32602" "$(printf '%s' "$OUT_UNK" | jcode)"
check "未知参数报错点名 limit" "yes" \
  "$(printf '%s' "$OUT_UNK" | jget "d['error']['message']" | grep -q limit && echo yes || echo no)"
check "类型不符（since 传数字）→ -32602" "-32602" \
  "$(printf '%s\n' "$(req tasks '{"since":30}')" | "$MCP" 2>/dev/null | jcode)"
check "布尔写成 \"true\" 仍收（模型常见写法）→ 正常执行" "False" \
  "$(printf '%s\n' "$(req tasks '{"open":"true"}')" | "$MCP" 2>/dev/null | jget "d['result']['isError']")"

echo
echo "7) MCP 里没有第二份业务（源码级断言，不是口头承诺）"
# 只看 [dependencies] 段、且只看非注释行：注释里提到 core-note 是有意的
# （解释为什么不用它），算进去就成了「文档写得好反而红」。
check "依赖声明里没有 core-note" "0" \
  "$(sed -n '/^\[dependencies\]/,/^\[/p' "$ROOT/rust/note-mcp/Cargo.toml" \
    | grep -v '^[[:space:]]*#' | grep -c 'core-note' | tr -d ' ')"
# 只认代码形态：注释里出现 Gate/Resource 这些词是说明性的，`Gate::` 才是抄表
check "代码里没有权限类型（Resource::/Action::/Gate::）" "0" \
  "$(grep -rE 'Resource::|Action::|Gate::' "$ROOT/rust/note-mcp/src" 2>/dev/null | wc -l | tr -d ' ')"

echo
echo "---- 汇总 ----"
printf '  通过 %d，失败 %d\n' "$OK" "$BAD"
if [ "$BAD" -gt 0 ]; then
  exit 1
fi
printf '  注意：本脚本验的是「进程级逐字节」。
        真实客户端的握手（版本协商、通知不回响应、SDK 的 schema 校验）由
        `node tooling/mcp-client/verify.mjs` 覆盖 —— 那份用官方 SDK 当客户端，
        不是我自己拼的 JSON-RPC。**仍不覆盖**的只剩「模型看了 description 会不会
        选对 tool」，那需要模型在环。\n'
exit 0

#!/usr/bin/env bash
# 并发写演练：N 个真实进程同时改同一份库，一条都不许丢。
#
# 为什么要有这个：核心层有 `WriteLock`（旁路文件 + O_EXCL），`save()` 的流程是
# 「拿锁 → 读盘 → 与 base 三方合并 → 原子写」。这些都**只在单元测试里验过**，
# 而真实丢数据的现场是**多个进程**：CLI、桌面端、另一台机器上的客户端。
# 单元测试同进程跑，抢不到「两个进程同时 rename」那种时序。
#
# 判据不是「没报错」，是三条：
#   1. 每个进程都退出 0（不是「大多数成功」）
#   2. 条数 = N + 1，且 id 唯一（丢一条和多一条都算失败）
#   3. 跑完不留 .lock / .tmp 残渣（残锁会让下一次写入等 2 秒再报错）
#
# 用法：N=40 ROUNDS=3 bash tooling/concurrency-drill.sh [--no-build]
#
# 条数对不上时，光知道「丢了」不够，还得知道「谁丢的、丢在哪一步」：
#   LANDCKIT_TRACE=/tmp/trace.log N=60 ROUNDS=3 bash tooling/concurrency-drill.sh
# 核心层会记下每次加载走的分支与每次落盘的 id 差异，跑完本脚本自动调用
# `tooling/trace-report.mjs` 指出具体的回归点（`disk` 比上一次 `out` 还少）。
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
N="${N:-40}"
ROUNDS="${ROUNDS:-3}"
CLI="$ROOT/rust/target/debug/examples/note-ctl"
[ -x "$CLI.exe" ] && CLI="$CLI.exe"

NO_BUILD=0
for a in "$@"; do [ "$a" = "--no-build" ] && NO_BUILD=1; done

if [ "$NO_BUILD" = 0 ]; then
  echo "构建 note-ctl …"
  # 本机 bash 的 PATH 里常常没有 cargo（工具链在 Z: 盘），CI 上则有 —— 两头都要能用。
  CARGO=cargo
  if ! command -v cargo >/dev/null 2>&1; then
    for c in /z/software/conding/tools/cargo/bin/cargo.exe; do
      if [ -x "$c" ]; then
        CARGO="$c"
        export CARGO_HOME=/z/software/conding/tools/cargo
        export RUSTUP_HOME=/z/software/conding/tools/sdk/rustup
        break
      fi
    done
  fi
  ( cd "$ROOT/rust" && "$CARGO" build --offline -p core-note --example note-ctl ) || {
    echo "构建失败" >&2; exit 2; }
fi
[ -x "$CLI" ] || { echo "找不到 note-ctl：$CLI" >&2; exit 2; }

W="$(mktemp -d)"
trap 'rm -rf "$W" 2>/dev/null; true' EXIT

PASS=0
FAIL=0
ck() { # ck <判据> <期望> <实际>
  if [ "$2" = "$3" ]; then
    PASS=$((PASS + 1)); echo "  ✔ $1"
  else
    FAIL=$((FAIL + 1)); echo "  ✘ $1（期望 $2，实际 $3）"
  fi
}

echo "并发写演练：$ROUNDS 轮 × $N 个进程"
for r in $(seq 1 "$ROUNDS"); do
  echo
  echo "第 $r 轮"
  # 每轮一个新目录：不要靠 rm 重置（沙箱/权限会拦掉，且删不掉会让上一轮的数据混进来，
  # 那样报出来的「60 条」是两轮相加，看着像失败其实是我脚本的错）。
  D="$W/r$r"
  mkdir -p "$D"
  DB="$D/conc.json"
  "$CLI" --db "$DB" task-add "种子" >/dev/null 2>&1

  # 一半写任务、一半写笔记：不同资源走不同分支，会碰同一个 next_seq 与同一个文件。
  pids=()
  for i in $(seq 1 "$N"); do
    if [ $((i % 4)) = 0 ]; then
      "$CLI" --db "$DB" add "并发笔记-$i" --body "round $r" >/dev/null 2>&1 &
    else
      "$CLI" --db "$DB" task-add "并发任务-$i" >/dev/null 2>&1 &
    fi
    pids+=($!)
  done

  bad=0
  for p in "${pids[@]}"; do wait "$p" || bad=$((bad + 1)); done
  ck "所有进程退出 0（失败 $bad 个）" "0" "$bad"

  # 条数与 id 唯一性一起看：只数条数会漏掉「两条撞了同一个 id，多的那条被覆盖」
  read -r tasks notes uniq <<<"$(node -e '
    const fs=require("fs");
    const j=JSON.parse(fs.readFileSync(process.argv[1],"utf8"));
    const ids=[...j.tasks,...j.documents].map(x=>x.id);
    const uniq=new Set(ids).size===ids.length ? "yes" : "no";
    console.log(j.tasks.length, j.documents.length, uniq);
  ' "$DB")"
  want_tasks=$((N - N / 4 + 1))
  want_notes=$((N / 4))
  ck "任务数" "$want_tasks" "$tasks"
  ck "笔记数" "$want_notes" "$notes"
  ck "id 无重复" "yes" "$uniq"

  # 丢的是哪几条要打出来：只说「少了 1 条」没法定位，也没有第二次复现的抓手。
  if [ "$tasks" != "$want_tasks" ] || [ "$notes" != "$want_notes" ]; then
    node -e '
      const fs=require("fs");
      const j=JSON.parse(fs.readFileSync(process.argv[1],"utf8"));
      const t=new Set(j.tasks.map(x=>x.title)), d=new Set(j.documents.map(x=>x.title));
      const missT=[],missD=[];
      for(let i=1;i<=Number(process.argv[2]);i++){
        if(i%4===0){ if(!d.has("并发笔记-"+i)) missD.push(i); }
        else { if(!t.has("并发任务-"+i)) missT.push(i); }
      }
      if(missT.length) console.log("    丢的任务序号：" + missT.join(","));
      if(missD.length) console.log("    丢的笔记序号：" + missD.join(","));
    ' "$DB" "$N"
  fi

  ck "不留 .lock" "0" "$(ls "$D"/*.lock 2>/dev/null | wc -l | tr -d ' ')"
  ck "不留 .tmp" "0" "$(ls "$D"/*.tmp 2>/dev/null | wc -l | tr -d ' ')"

  # 跑完还得能读：损坏的文件能通过上面的 JSON.parse，但语义已经乱了
  ck "跑完仍可读（stats 退出 0）" "0" "$("$CLI" --db "$DB" stats >/dev/null 2>&1; echo $?)"
done

echo
echo "结果：$PASS 过 / $FAIL 败"

# 设了 LANDCKIT_TRACE 就跑一次归因报告：条数对不上时，这里能指出**是哪一次落盘**
# 把别人的记录弄没了（核心层的 trace 记录加载分支与每次落盘的 id 差异）。
# 只数条数只能说明「丢了」，说不出「谁丢的、丢在哪一步」。
if [ -n "${LANDCKIT_TRACE:-}" ] && [ -f "$LANDCKIT_TRACE" ]; then
  echo
  echo "—— 追踪归因 ——"
  node "$ROOT/tooling/trace-report.mjs" "$LANDCKIT_TRACE" || exit 1
fi

[ "$FAIL" = 0 ] || exit 1

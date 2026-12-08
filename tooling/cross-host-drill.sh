#!/usr/bin/env bash
# 跨端覆盖演练：一个进程拿着**旧基准**去写，另一个进程刚写进去的东西不许丢。
#
# ## 它补的是并发演练没压到的那一段
#
# `concurrency-drill.sh` 让 N 个进程**同时**写。每个进程 `open` 完立刻写，`base`
# 都是刚读到的，磁盘与 base 相同，于是 `save()` 里 `disk != base` 那条分支**根本没走**。
# 它验的是锁与落盘，不是合并。
#
# 合并要活起来，必须有一个进程**先 open、隔一段时间再写** —— 这段时间里别人写的东西
# 它没看见。桌面端就是这个角色（常驻），但它在每个命令前都 `refresh()`，
# 所以那个窗口只有微秒级，点鼠标撞不稳。`examples/hold-write.rs` 把窗口拉长成
# 可控毫秒数：`READY` 之后睡，睡醒再写。
#
# ## 判据分两层，缺一层就等于没验到
#
# 1. **结果**：holder 写的和 CLI 写的**都在**磁盘上，条数精确、id 无重复。
#    少了任何一条都是「一端把另一端覆盖了」—— 而且退出码全 0、文件合法，
#    只有数条数才看得出来。
# 2. **效力**：trace 里 holder 那次落盘必须 `merge_events>=1`。这一条是给演练
#    自己用的 —— 如果合并路径压根没被走到，上面那层「都在」是别的原因（比如
#    它先写完了、CLI 才写）造成的，等于一场空转的绿。**没有这一层，一个从不
#    合并的实现也能通过。**
#
# 用法：
#   bash tooling/cross-host-drill.sh [--no-build]
#   环境变量：ROUNDS=2 HOLDERS=2 HOLD_MS=2000 CLI_WRITES=4
#
# 变异验证（改完代码要能变红，否则这条演练没证明力）：
#   把 `core-note/src/lib.rs` 里 `if disk != self.base {` 改成 `if false {`，
#   再跑本脚本 —— 第 1 条判据必红，且点得出是哪几个标题丢了。
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ROUNDS="${ROUNDS:-2}"
HOLDERS="${HOLDERS:-2}"
HOLD_MS="${HOLD_MS:-2000}"
CLI_WRITES="${CLI_WRITES:-4}"

CLI="$ROOT/rust/target/debug/note-cli"
[ -x "$CLI.exe" ] && CLI="$CLI.exe"
HOLD="$ROOT/rust/target/debug/examples/hold-write"
[ -x "$HOLD.exe" ] && HOLD="$HOLD.exe"

NO_BUILD=0
for a in "$@"; do [ "$a" = "--no-build" ] && NO_BUILD=1; done

# cargo 可能不在 PATH 上（本机工具链在 Z: 盘），CI 上则有 —— 两头都要能用。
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

if [ "$NO_BUILD" = 0 ]; then
  echo "构建 note-cli 与 hold-write …"
  # 两条命令：`--example` 只作用于它前面的那个包，不能和 `-p note-cli` 混写
  # （混写会报「note-cli 里没有 hold-write 这个 example」）。
  ( cd "$ROOT/rust" && "$CARGO" build --offline -p note-cli ) &&
    ( cd "$ROOT/rust" && "$CARGO" build --offline -p core-note --example hold-write ) || {
    echo "构建失败（examples 属于 core-note 包；先确认 toolchain）" >&2
    exit 2
  }
fi
[ -x "$CLI" ] || { echo "找不到 note-cli：$CLI" >&2; exit 2; }
[ -x "$HOLD" ] || { echo "找不到 hold-write：$HOLD
先跑：cargo build -p core-note --example hold-write" >&2; exit 2; }

W="$(mktemp -d)"
# 每轮一个新目录，不用 rm 重置：沙箱会拦 rm，删不掉就会把上一轮数据混进来
# （concurrency-drill 里踩过，报出来的条数是两轮相加）。
trap 'rm -rf "$W" 2>/dev/null; true' EXIT

# trace 默认打开：第 2 层判据（合并路径有没有被走到）只能从这里看。
# 它只写旁路文件、不碰数据；holder 与 CLI 都继承这个环境变量。
#
# 变量名是 `LANDCKIT_TRACE`（D074）：持久化那层 2026-12-08 迁进
# `LandcClientFrame/rust/kit-store`，名字跟库走。旧名 `LANDCNOTE_TRACE` 已经
# 不生效了 —— 这里显式提醒一句，而不是留兼容分支（静默失效比报错更坏）。
if [ -n "${LANDCNOTE_TRACE:-}" ]; then
  echo "注意：LANDCNOTE_TRACE 已改名为 LANDCKIT_TRACE（持久化层已迁进 LandcClientFrame），本次忽略旧名" >&2
fi
export LANDCKIT_TRACE="${LANDCKIT_TRACE:-$W/trace.log}"

PASS=0
FAIL=0
ck() { # ck <判据> <期望> <实际>
  if [ "$2" = "$3" ]; then
    PASS=$((PASS + 1)); echo "  ✔ $1"
  else
    FAIL=$((FAIL + 1)); echo "  ✘ $1（期望 $2，实际 $3）"
  fi
}

echo "跨端覆盖演练：$ROUNDS 轮 × $HOLDERS 个长驻写者（各持 $HOLD_MS ms 旧基准）"
echo "CLI 在持有期内写 $CLI_WRITES 条；追踪文件 $LANDCKIT_TRACE"

for r in $(seq 1 "$ROUNDS"); do
  echo
  echo "第 $r 轮"
  D="$W/r$r"
  mkdir -p "$D"
  DB="$D/cross.json"

  "$CLI" --db "$DB" task-add "种子" >/dev/null 2>&1 || {
    echo "  种子写入失败，本轮作废" >&2; FAIL=$((FAIL + 1)); continue; }

  # 起长驻写者：它们 `open` 之后 base 就定格在「只有种子」这一刻，然后等门。
  # 门文件由本脚本在 CLI 全部写完之后创建 —— 「持有旧基准」这件事是被构造出来的，
  # 不是靠 sleep 撞出来的。
  #
  # 第一版只靠 `--hold-ms 2000`，实测 CLI 首条启动要 1.6 s（进程启动 + 杀软扫描），
  # 长驻写者偶尔抢在它前面落盘，那一轮 trace 里 `merge_events=0`，判据二报红 ——
  # 红的是演练的时序，不是产品。断言不能建立在「谁快」上。
  GATE="$D/go"
  hpids=()
  for j in $(seq 1 "$HOLDERS"); do
    "$HOLD" --db "$DB" --hold-ms "$HOLD_MS" --wait-file "$GATE" --title "长驻-$r-$j" \
      >"$D/holder-$j.out" 2>&1 &
    hpids+=($!)
  done

  # 必须等它们真的 open 完再让 CLI 写。抢跑的话 CLI 可能先落盘，holder 的 base
  # 就是新的，合并路径根本不会被走到 —— 演练会以「全绿」的样子空转。
  ready=0
  for _ in $(seq 1 200); do
    ready=1
    for j in $(seq 1 "$HOLDERS"); do
      grep -q '^READY' "$D/holder-$j.out" 2>/dev/null || ready=0
    done
    [ "$ready" = 1 ] && break
    sleep 0.05
  done
  ck "长驻写者都已 open（base 定格在种子那一刻）" "1" "$ready"

  # trace 里的 pid 是进程自报的（`READY … pid=P`），不是 `$!`。
  # MSYS 的 `$!` 与 Windows 的 `std::process::id()` 未必同源，混用会让
  # 「判据二层」匹配不到任何一行，然后静默退化成「读不到」。
  tpids=()
  for j in $(seq 1 "$HOLDERS"); do
    tpids+=("$(sed -n 's/^READY .*pid=\([0-9][0-9]*\).*/\1/p' "$D/holder-$j.out" | head -1)")
  done

  # 持有期内：CLI 写入。这些就是长驻写者「没看见」的新增。
  cli_bad=0
  for i in $(seq 1 "$CLI_WRITES"); do
    "$CLI" --db "$DB" task-add "CLI-$r-$i" >/dev/null 2>&1 || cli_bad=$((cli_bad + 1))
  done
  ck "CLI 写入全部退出 0" "0" "$cli_bad"

  # 放行。此刻磁盘上已有种子 + 全部 CLI 记录，而长驻写者的 base 还停在种子版。
  : >"$GATE"

  # 等长驻写者落盘（它们各自会走一次「读盘 → 与旧 base 合并 → 写回」）
  hwrote=0
  hbad=0
  for p in "${hpids[@]}"; do wait "$p" || hbad=$((hbad + 1)); done
  for j in $(seq 1 "$HOLDERS"); do
    grep -q '^WROTE' "$D/holder-$j.out" 2>/dev/null && hwrote=$((hwrote + 1))
  done
  ck "长驻写者全部退出 0" "0" "$hbad"
  ck "长驻写者都写出了记录" "$HOLDERS" "$hwrote"

  # ---- 判据一：结果 ----
  read -r total uniq missing <<<"$(node -e '
    const fs = require("fs");
    const j = JSON.parse(fs.readFileSync(process.argv[1], "utf8"));
    const r = Number(process.argv[2]), n = Number(process.argv[3]), c = Number(process.argv[4]);
    const titles = new Set(j.tasks.map(t => t.title));
    const ids = j.tasks.map(t => t.id);
    const uniq = new Set(ids).size === ids.length ? "yes" : "no";
    const miss = [];
    if (!titles.has("种子")) miss.push("种子");
    for (let i = 1; i <= c; i++) if (!titles.has("CLI-" + r + "-" + i)) miss.push("CLI-" + r + "-" + i);
    for (let j2 = 1; j2 <= n; j2++) if (!titles.has("长驻-" + r + "-" + j2)) miss.push("长驻-" + r + "-" + j2);
    console.log(j.tasks.length, uniq, miss.length ? miss.join(",") : "-");
  ' "$DB" "$r" "$HOLDERS" "$CLI_WRITES")"

  want=$((1 + CLI_WRITES + HOLDERS))
  ck "任务数（种子 1 + CLI $CLI_WRITES + 长驻 $HOLDERS）" "$want" "$total"
  ck "一条都没被覆盖（缺失清单）" "-" "$missing"
  ck "id 无重复" "yes" "$uniq"

  # ---- 判据二：效力（这一层是给演练自己用的）----
  #
  # 长驻写者那一次落盘必须真的走了合并。四种状态要分开，因为后续动作完全不同：
  #   merged  —— 真合并了，这一轮的绿才算数；
  #   same    —— `disk==base`，它先落盘了，这一轮没构造出「持旧基准」；
  #   skipped —— `disk != base` 却没合并事件：**合并被跳过了，这是产品缺陷**
  #              （第一版把这种也归进 same，变异验证时两者混在一起，看不出严重性）；
  #   none    —— `disk=none`，读不到磁盘，合并整段被跳过：最危险的入口。
  trace_check="$(node -e '
    const fs = require("fs");
    const lines = fs.readFileSync(process.argv[1], "utf8").split(/\r?\n/);
    const pids = process.argv.slice(2);
    let merged = 0, same = 0, skipped = 0, none = 0; const lost = [];
    for (const line of lines) {
      const m = line.match(/pid=(\d+) SAVE (.*)$/);
      if (!m || !pids.includes(m[1])) continue;
      const body = m[2];
      const md = /base=(\d+) disk=(none|\d+)/.exec(body);
      const ev = Number((/merge_events=(\d+)/.exec(body) || [0, 0])[1]);
      if (md && md[2] === "none") none++;
      else if (ev > 0) merged++;
      else if (md && md[1] === md[2]) same++;
      else skipped++;
      const lf = /lost=(\S+)/.exec(body);
      if (lf && lf[1] !== "-") lost.push(lf[1]);
    }
    console.log(merged, same, skipped, none, lost.length ? lost.join(";") : "-");
  ' "$LANDCKIT_TRACE" "${tpids[@]}" 2>/dev/null)"

  if [ -z "$trace_check" ]; then
    # trace 读不到不能算过：判据二层是这条演练的核心，看不见就等于没验。
    ck "读到追踪文件（判据二层的前提）" "可读" "读不到 $LANDCKIT_TRACE"
  else
    read -r merged same skipped none lost <<<"$trace_check"
    ck "长驻写者落盘走了合并（merge_events>0）" "$HOLDERS" "$merged"
    ck "没有一次「磁盘变了却没合并」（跳过合并 = 直接覆盖）" "0" "$skipped"
    ck "没有一次「读不到磁盘」（disk=none 会跳过整段合并）" "0" "$none"
    ck "没有落在「disk==base」（那说明这一轮没构造出旧基准）" "0" "$same"
    ck "长驻写者落盘没有丢别人的记录（trace lost 字段）" "-" "$lost"
  fi

  ck "不留 .lock" "0" "$(ls "$D"/*.lock 2>/dev/null | wc -l | tr -d ' ')"
  ck "不留 .tmp" "0" "$(ls "$D"/*.tmp 2>/dev/null | wc -l | tr -d ' ')"
  ck "跑完仍可读（stats 退出 0）" "0" "$("$CLI" --db "$DB" stats >/dev/null 2>&1; echo $?)"
done

echo
echo "结果：$PASS 过 / $FAIL 败"
[ "$FAIL" = 0 ] || exit 1

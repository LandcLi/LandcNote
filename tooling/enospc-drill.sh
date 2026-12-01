#!/usr/bin/env bash
# 在「刚够小、能被真填满」的卷上，验磁盘写满时数据还在不在。
#
# # 为什么必须是真盘
#
# `write_atomic` 的失败分支（写不进、rename 失败、备份轮换中断）在 1.3T 的
# 网络盘上永远走不到。用 mock 让 `write` 返回 ENOSPC 能测代码路径，但测不到
# **真实文件系统的行为**：NTFS 在满的时候是「部分写入」还是「一条不写」？落盘
# 到一半失败会不会留下 0 字节的主文件？这些只有真 ENOSPC 能回答。
#
# # 判据（四条，缺一条就不算过）
#
#   A 写满之后，再来一条写必须**报错**。返回 0 而数据没进去，是最坏的结果：
#     用户以为存上了。这一条防的就是它。
#   B 失败之后，已有的记录一条不少、文件仍合法可读。写失败不能带走别人的数据。
#   C 失败之后，`.bak` 仍是一个可用的完整备份（不是 0 字节、不是不存在）。
#     现在这条大概是红的 —— 见 03-now 洞表「备份轮换不是原子的」。
#   D 把填充文件删掉之后，同一个库还能继续写（不进入永久坏状态）。
#
# # 用法
#
#   bash tooling/enospc-drill.sh            # 默认 V: 盘
#   bash tooling/enospc-drill.sh -d /f     # 指定卷的 MSYS 路径
#   bash tooling/enospc-drill.sh --keep     # 不清填充文件（留着你自己看）
#
# 退出码：0 四条全过｜1 有红（红的是「现在就该红」的也算）｜2 环境不满足
set -uo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 2
REPO_ROOT="$(pwd -W 2>/dev/null || pwd)"

VOL="/v"
KEEP=0
while [ $# -gt 0 ]; do
  case "$1" in
    -d|--volume) VOL="${2:?}"; shift 2 ;;
    --keep) KEEP=1; shift ;;
    *) echo "未知参数: $1" >&2; exit 2 ;;
  esac
done

CLI="$REPO_ROOT/rust/target/debug/note-cli"
[ -x "$CLI.exe" ] && CLI="$CLI.exe"
[ -x "$CLI" ] || { echo "找不到 note-cli（先 cargo build -p note-cli）" >&2; exit 2; }
[ -d "$VOL" ] || { echo "卷不存在：$VOL（挂载虚拟盘后再跑）" >&2; exit 2; }

WS="$VOL/enospc-drill"
DB="$WS/note.json"
FILLER="$VOL/enospc-filler.bin"
BAK="$DB.bak"

cleanup() {
  if [ "$KEEP" -eq 0 ]; then
    rm -f "$FILLER" 2>/dev/null
    rm -rf "$WS" 2>/dev/null
  fi
}
trap cleanup EXIT

PASS=0; FAIL=0
ok()   { echo "  [PASS] $1"; PASS=$((PASS+1)); }
bad()  { echo "  [FAIL] $1"; FAIL=$((FAIL+1)); }

count() { # 读库里有多少条任务；读不出来打印 -1
  local out
  out="$("$CLI" --db "$DB_W" tasks --json 2>&1)" || { echo -1; return; }
  printf '%s' "$out" | python -c '
import sys,json
try: d=json.load(sys.stdin)
except Exception: print(-1); raise SystemExit
print(len((d.get("data") or {}).get("tasks") or []))
' 2>/dev/null || echo -1
}

echo "=== 准备：在 $VOL 上建一个库并写 3 条 ==="
mkdir -p "$WS" || { echo "建目录失败" >&2; exit 2; }
DB_W="$(cygpath -m "$DB" 2>/dev/null || echo "$DB")"

for i in 1 2 3; do
  "$CLI" --db "$DB_W" task-add "磁盘满测试 $i" >/dev/null 2>&1 || {
    echo "初始写入失败（盘上还有空间吗？）" >&2; exit 2; }
done
BASE_COUNT="$(count)"
echo "  初始任务数：$BASE_COUNT"
[ "$BASE_COUNT" = "3" ] || { echo "初始库不对（期望 3），后面结论不可信" >&2; exit 2; }
BASE_SHA="$(sha256sum "$DB" 2>/dev/null | cut -d' ' -f1)"
echo "  初始 sha256：${BASE_SHA:0:16}…"

echo
echo "=== 填满 $VOL ==="
FILL_BYTES="$(python - "$VOL" "$FILLER" <<'PY'
import os, sys
vol, filler = sys.argv[1], sys.argv[2]
# 分块写直到 ENOSPC。留 4 KB 空隙的意义：让下一次「写文件」真的走到 ENOSPC，
# 而不是因为「连目录项都建不出来」失败得莫名其妙。
total = 0
chunk = b"x" * 65536
try:
    with open(filler, "wb") as f:
        while True:
            f.write(chunk); f.flush(); os.fsync(f.fileno())
            total += len(chunk)
except OSError as e:
    print(total, e.errno, file=sys.stderr)
print(total)
PY
)"
echo "  填充：$((FILL_BYTES / 1024)) KB 后写不进去了"
[ "$FILL_BYTES" -gt 0 ] 2>/dev/null || { echo "一个字节都没写进去 —— 盘本来就是满的？" >&2; exit 2; }

echo
echo "=== 判据 A：写满后再写，必须报错 ==="
OUT="$("$CLI" --db "$DB_W" task-add "满了之后这条" 2>&1)"
RC=$?
if [ "$RC" -ne 0 ]; then
  ok "写入被拒（exit=$RC）"
  printf '      报错：%s\n' "$(printf '%s' "$OUT" | head -2 | tr '\n' ' ' | cut -c1-140)"
else
  bad "写入返回 0 —— 命令说成功了，但（见判据 B）数据在不在要另查。"
  printf '      输出：%s\n' "$(printf '%s' "$OUT" | head -2 | tr '\n' ' ' | cut -c1-140)"
fi

echo
echo "=== 判据 B：已有数据一条不能少 ==="
AFTER_COUNT="$(count)"
if [ "$AFTER_COUNT" = "$BASE_COUNT" ]; then
  ok "写失败后仍是 $AFTER_COUNT 条（写失败没带走别人的数据）"
elif [ "$AFTER_COUNT" = "$((BASE_COUNT + 1))" ] && [ "$RC" -eq 0 ]; then
  ok "新记录写进去了，现在是 $AFTER_COUNT 条（判据 A 报的那条是误报）"
else
  bad "写之前 $BASE_COUNT 条，写之后 $AFTER_COUNT 条 —— 丢数据了"
fi

# 文件仍是合法 JSON（能被 CLI 读出来就已经说明了，这里再钉一次字节层面）
if python -c "
import json,sys
json.load(open(sys.argv[1], encoding='utf-8'))
" "$DB" 2>/dev/null; then
  ok "note.json 仍是合法 JSON（没被截断成半截文件）"
else
  bad "note.json 已经不是合法 JSON 了 —— 主文件损坏"
fi

echo
echo "=== 判据 C：备份还在吗 ==="
if [ -f "$BAK" ]; then
  SZ="$(wc -c < "$BAK" | tr -d ' ')"
  if [ "$SZ" -gt 0 ] 2>/dev/null; then
    if python -c "
import json,sys
json.load(open(sys.argv[1], encoding='utf-8'))
" "$BAK" 2>/dev/null; then
      ok ".bak 存在且合法（${SZ} 字节）"
    else
      bad ".bak 存在但已损坏（${SZ} 字节）—— 有备份等于没备份"
    fi
  else
    bad ".bak 是 0 字节 —— 备份轮换把旧备份删了、新的没建成"
  fi
else
  bad ".bak 不存在 —— 写满时它被删掉了，而它是主文件坏掉时唯一的救命手段"
fi

echo
echo "=== 判据 D：腾出空间后还能继续写 ==="
if [ "$KEEP" -eq 0 ]; then
  rm -f "$FILLER"
  OUT2="$("$CLI" --db "$DB_W" task-add "腾出空间之后这条" 2>&1)"
  RC2=$?
  N2="$(count)"
  if [ "$RC2" -eq 0 ] && [ "$N2" -gt 0 ] 2>/dev/null; then
    ok "腾出空间后写入恢复（现在是 $N2 条）"
  else
    bad "腾出空间后仍然写不进去（exit=$RC2）—— 库进入了永久坏状态"
    printf '      %s\n' "$(printf '%s' "$OUT2" | head -2 | tr '\n' ' ' | cut -c1-140)"
  fi
else
  echo "  （--keep，跳过：填充文件还占着盘）"
fi

echo
echo "------------------------------------------------------------"
echo " 通过 $PASS 条，红 $FAIL 条"
if [ "$FAIL" -gt 0 ]; then
  echo " 红的不一定是「实现错了」——C 那条在改之前本来就该红（见 03-now 洞表）。"
  echo " 红的值钱之处是：它现在有可复现的现场了，改完再跑同一条，看它变绿。"
fi
echo "------------------------------------------------------------"
[ "$FAIL" -eq 0 ] || exit 1

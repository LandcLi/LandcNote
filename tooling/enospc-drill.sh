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

CLI="$REPO_ROOT/rust/target/debug/examples/note-ctl"
[ -x "$CLI.exe" ] && CLI="$CLI.exe"
[ -x "$CLI" ] || { echo "找不到 note-ctl（先 cargo build -p core-note --example note-ctl）" >&2; exit 2; }
[ -d "$VOL" ] || { echo "卷不存在：$VOL（挂载虚拟盘后再跑）" >&2; exit 2; }

WS="$VOL/enospc-drill"
DB="$WS/note.json"
# 填充文件放在工作目录里，不放卷根：卷根的 ACL 因卷而异（这台机器上曾出现
# 「根上建文件被拒、子目录里正常」），而这里要验的是写满，不是卷根权限。
FILLER="$WS/filler.bin"
BAK="$DB.bak"

cleanup() {
  if [ "$KEEP" -eq 0 ]; then
    pyrm "$FILLER" "$WS"
  fi
}
trap cleanup EXIT

# 为什么要绕开 rm：这台机器的删除被重定向进回收站，而不是真删。
# 在只有 30 MB 的卷上，「删掉」19 MB 的填充文件不会释放一个字节 ——
# 第二轮跑就从「盘是满的」开始，判据 D 会报出「拒绝访问」这种看不懂的错。
# 实测对照（V:，3 MB 文件）：删除后剩余 0 字节变化；截断后立刻回来 3145728 字节。
# 所以先 os.truncate 到 0（释放空间），再 remove（此时它已经是空文件，进回收站也无所谓）。
pyrm() {
  python - "$@" <<'PY'
import os, shutil, sys

def drop_file(p):
    try:
        if os.path.getsize(p) > 0:
            os.truncate(p, 0)
    except OSError:
        pass
    try:
        os.remove(p)
    except FileNotFoundError:
        pass

for p in sys.argv[1:]:
    if os.path.isdir(p) and not os.path.islink(p):
        for root, _, files in os.walk(p):
            for f in files:
                drop_file(os.path.join(root, f))
        shutil.rmtree(p, ignore_errors=True)
    else:
        drop_file(p)
PY
}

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
  # 失败时把 CLI 的原话打出来：只写「盘上还有空间吗？」等于让人猜，
  # 而这条错误在盘满、锁竞争、权限三种情况下长得完全不一样。
  if ! ERR="$("$CLI" --db "$DB_W" task-add "磁盘满测试 $i" 2>&1)"; then
    echo "初始写入失败（第 $i 条）：$ERR" >&2
    echo "  卷剩余：$(python - "$VOL" <<'PY'
import shutil, sys
print(shutil.disk_usage(sys.argv[1]).free)
PY
) 字节" >&2
    exit 2
  fi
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
# 一档一档往下降，直到 1 字节都写不进去。
#
# 为什么要降档：只用 64 KB 块填，会在「最后一块 64 KB 放不下」时停下，
# 此时盘上还剩最多 64 KB —— 而任务记录只有几百字节，照样写得进去。
# 第一版就是这么错的：判据 A 报「写入返回 0」，其实是脚本没把盘填满。
total = 0
fd = os.open(filler, os.O_WRONLY | os.O_CREAT | os.O_TRUNC | os.O_BINARY)
try:
    for size in (65536, 4096, 512, 1):
        chunk = b"x" * size
        while True:
            try:
                n = os.write(fd, chunk)
            except OSError:
                break
            if n <= 0:
                break
            total += n
            if n < size:          # 部分写入说明这一档到底了，换更小档
                break
    os.fsync(fd)
finally:
    os.close(fd)
print(total)
PY
)"
echo "  填充：$((FILL_BYTES / 1024)) KB 后连 1 字节都写不进去了"
[ "$FILL_BYTES" -gt 0 ] 2>/dev/null || { echo "一个字节都没写进去 —— 盘本来就是满的？" >&2; exit 2; }

# 填满这件事本身要能被证伪：不打印剩余空间，「填满了」就只是脚本的一句话。
FREE_BYTES="$(python - "$VOL" <<'PY'
import shutil, sys
print(shutil.disk_usage(sys.argv[1]).free)
PY
)"
echo "  卷剩余：${FREE_BYTES} 字节"
if [ "${FREE_BYTES:-999999}" -gt 8192 ] 2>/dev/null; then
  echo "  [WARN] 盘上还剩 ${FREE_BYTES} 字节 —— 一条任务记录只有几百字节，照样写得进去，"
  echo "         判据 A 会得到「写入返回 0」这种假红。先修填满逻辑再看结论。"
fi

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
  pyrm "$FILLER"
  # 「腾出空间」本身也要能被证伪：不验剩余空间，D 就只是「删了个文件再写一次」。
  FREE2="$(python - "$VOL" <<'PY'
import shutil, sys
print(shutil.disk_usage(sys.argv[1]).free)
PY
)"
  echo "  删掉填充文件后剩余：${FREE2} 字节"
  if [ "${FREE2:-0}" -lt 1024 ] 2>/dev/null; then
    bad "删了填充文件空间也没回来（剩余 ${FREE2} 字节）—— 删除走了回收站，D 的结论不可信"
  fi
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

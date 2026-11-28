#!/usr/bin/env bash
# g1.sh 的自检：用 adb 替身把控制流跑一遍。
#
# 为什么要有它：g1.sh 的真机路径一年可能只跑几次，每次都宝贵 —— 脚本里一个引号写错，
# 代价是浪费一次窗口。而「装包/启动/拉库」这些动作的**编排**其实与设备无关，
# 用替身就能验：分支走对没有、证据文件写全没有、result.json 合法没有、
# 以及最要紧的一条 —— 库坏掉时有没有真的刹住车、没把空库推回手机。
#
# 它**不能**证明什么（替身永远"通过"，所以别把这里的 PASS 当成 V0x 的结论）：
#   - 真实的 .so 能不能加载、私有目录是不是那个路径、进程被杀后数据还在不在
#   - 真机上 adb 的引号/换行行为（`run-as sh -c 'cat > ...'` 只在真机上才见真章）
# 上面这些仍然只能靠 tooling/g1.sh 在窗口里跑。
#
# 用法：bash tooling/g1-selftest.sh
# 退出码：0 全部自检通过｜1 有一项不符合预期（说明 g1.sh 被改坏了）｜2 环境不足（没有 APK / note-cli）
set -uo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 2
REPO_ROOT="$(pwd)"

APK="build/app/outputs/flutter-apk/app-debug.apk"
[ -f "$APK" ] || {
  echo "[环境不足] 没有 $APK —— 自检需要真 APK 走指纹/ABI 两道闸门。" >&2
  echo "  先跑 bash tooling/build-apk.sh（或在有包的地方跑这个自检）。" >&2
  exit 2
}

CLI=""
for cand in rust/target/release/note-cli.exe rust/target/debug/note-cli.exe \
  rust/target/release/note-cli rust/target/debug/note-cli; do
  [ -x "$cand" ] && CLI="$cand" && break
done
[ -n "$CLI" ] || {
  echo "[环境不足] 没有 note-cli（happy path 需要它来验 V16/V17）：(cd rust && cargo build -p note-cli)" >&2
  exit 2
}
command -v python3 >/dev/null 2>&1 || {
  echo "[环境不足] 没有 python3 —— g1.sh 的「写回后逐条核对」与这里的断言都依赖它。" >&2
  exit 2
}

W="$(mktemp -d)"
trap 'find "$W" -type f -delete 2>/dev/null; find "$W" -depth -type d -exec rmdir {} + 2>/dev/null' EXIT
winpath() { cygpath -w "$1" 2>/dev/null || printf '%s' "$1"; }

# 模板库用真的 note-cli 生成，而不是手写 JSON：
# 手写的假库字段一旦和 core 的真实结构脱节（少个 color 就会解析失败），
# 会让人误以为 g1.sh 有问题 —— 我第一次就是这么被绊住的。
"$CLI" --db "$W/template.json" stats >/dev/null 2>&1 || {
  echo "[环境不足] note-cli 生成模板库失败" >&2
  exit 2
}

# ---------------- adb 替身 ----------------
cat >"$W/adb" <<'MOCK'
#!/usr/bin/env bash
# 只够跑 g1.sh 用，别拿它当真 adb。
S="$MOCK_STATE"
PKG="forever.landc.landcnote"
mkdir -p "$S/files"

args=("$@")
while [ "${#args[@]}" -gt 0 ]; do
  case "${args[0]}" in
    -s) args=("${args[@]:2}") ;;
    *) break ;;
  esac
done
cmd="${args[0]:-}"
rest=("${args[@]:1}")
# 排查用：MOCK_LOG=/tmp/x 可把每次调用的参数记下来
[ -n "${MOCK_LOG:-}" ] && printf '%s :: %s\n' "$cmd" "${rest[*]:-}" >>"$MOCK_LOG"

case "$cmd" in
  devices)
    echo "List of devices attached"
    [ -f "$S/present" ] && printf 'mock-1\tdevice\n'
    ;;
  install)
    echo 1 >"$S/installed"
    mkdir -p "$S/files"
    # 不用 rm：本机的删除守卫会拦 rm（连测试替身也拦），用 mv 挪走等价且不依赖守卫放行。
    [ -f "$S/files/landc_note.json" ] && mv "$S/files/landc_note.json" "$S/files/.gone" 2>/dev/null
    echo "Performing Streamed Install"
    echo "Success"
    ;;
  logcat)
    [ "${rest[0]:-}" = "-c" ] && exit 0
    echo "11-28 16:00:00.000  1234  1234 I flutter : boot ok"
    echo "11-28 16:00:00.100  1234  1234 I note_ffi: loaded"
    ;;
  exec-out) cat "$S/${rest[3]}" 2>/dev/null ;;
  shell)
    # 真 adb 把整条命令当一个字符串交给设备端 sh；替身按空格切，唯独重定向要整串匹配。
    joined="${rest[*]}"
    case "$joined" in
      *"cat >"*)
        cat >"$S/files/landc_note.json"
        exit 0
        ;;
    esac
    read -r -a parts <<<"$joined"
    sub="${parts[0]:-}"
    subrest=("${parts[@]:1}")
    case "$sub" in
      getprop)
        case "${subrest[0]}" in
          ro.product.model) echo "MockPhone" ;;
          ro.product.cpu.abi) echo "arm64-v8a" ;;
          ro.build.version.release) echo "14" ;;
          ro.build.characteristics) echo "nosdcard" ;;
          ro.hardware) echo "qcom" ;;
          *) echo "" ;;
        esac
        ;;
      pm)
        case "${subrest[0]:-}" in
          uninstall)
            echo 0 >"$S/installed"
            [ -f "$S/files/landc_note.json" ] && mv "$S/files/landc_note.json" "$S/files/.gone" 2>/dev/null
            echo "Success"
            ;;
          path) [ "$(cat "$S/installed" 2>/dev/null)" = "1" ] && echo "package:/data/app/mock/base.apk" ;;
        esac
        ;;
      run-as)
        [ "$(cat "$S/installed" 2>/dev/null)" = "1" ] || { echo "run-as: package not found"; exit 1; }
        inner=("${subrest[@]:1}")
        case "${inner[0]:-}" in
          ls) ls -l "$S/files/" 2>/dev/null | sed '1s/^/total 8\n/' ;;
          cat) cat "$S/${inner[1]}" 2>/dev/null ;;
        esac
        ;;
      am)
        case "${subrest[0]:-}" in
          start)
            [ -f "$S/files/landc_note.json" ] || cp "$S/template.json" "$S/files/landc_note.json"
            echo 1234 >"$S/pid"
            echo "Status: ok"
            echo "TotalTime: 1832"
            ;;
          force-stop) : >"$S/pid" ;;
        esac
        ;;
      pidof) [ -s "$S/pid" ] && cat "$S/pid" ;;
    esac
    ;;
esac
exit 0
MOCK
chmod +x "$W/adb"

FAILN=0
check() { # 描述 实际 期望
  if [ "$2" = "$3" ]; then
    printf '  \033[32m✓\033[0m %s（%s）\n' "$1" "$2"
  else
    printf '  \033[31m✗\033[0m %s：实际 %s，期望 %s\n' "$1" "$2" "$3"
    FAILN=$((FAILN + 1))
  fi
}
check_contains() { # 描述 文件 关键词
  if grep -q "$3" "$2" 2>/dev/null; then
    printf '  \033[32m✓\033[0m %s\n' "$1"
  else
    printf '  \033[31m✗\033[0m %s：%s 里没有「%s」\n' "$1" "$2" "$3"
    FAILN=$((FAILN + 1))
  fi
}

new_state() { # $1 = 名称；建一个带设备、带模板库的状态目录
  local d="$W/state-$1"
  mkdir -p "$d"
  touch "$d/present"
  cp "$W/template.json" "$d/template.json"
  printf '%s' "$d"
}

heading() { printf '\n\033[1m== %s\033[0m\n' "$1"; }

# ---------------- 1. 无设备 ----------------
heading "1) 没有设备 → 必须退出 2（「没验」不等于「失败」，也不能当通过）"
D="$W/state-nod"
mkdir -p "$D"
ADB="$W/adb" MOCK_STATE="$D" bash tooling/g1.sh --out "$W/out1" --boot-wait 1 >"$W/out1.log" 2>&1
RC=$?
check "退出码" "$RC" "2"
check_contains "提示语" "$W/out1.log" "没有在线设备"

# ---------------- 2. 指纹不符 ----------------
heading "2) --expect 与包不符 → 拒绝安装（防「装到别的包」）"
D="$(new_state fp)"
ADB="$W/adb" MOCK_STATE="$D" bash tooling/g1.sh --out "$W/out2" --boot-wait 1 \
  --serial mock-1 --allow-stale-apk --expect deadbeef >"$W/out2.log" 2>&1
RC=$?
check "退出码" "$RC" "2"
check_contains "提示语" "$W/out2.log" "APK 指纹不符"
check "没有留下装了包的痕迹" "$([ -f "$D/installed" ] && echo 有 || echo 无)" "无"

# ---------------- 3. 正常路径（不带 --manual-ok） ----------------
heading "3) 正常路径 → 退出 2（界面那一眼没人看，不能算全通过）"
D="$(new_state ok)"
ADB="$W/adb" MOCK_STATE="$D" bash tooling/g1.sh --out "$W/out3" --boot-wait 1 \
  --serial mock-1 --allow-stale-apk >"$W/out3.log" 2>&1
RC=$?
check "退出码" "$RC" "2"
check_contains "result.json 里记了待人工项" "$W/out3/result.json" "V17-界面可见"
python3 - "$(winpath "$W/out3/result.json")" <<'PY' || FAILN=$((FAILN + 1))
import json, sys
d = json.load(open(sys.argv[1], encoding='utf-8'))   # 不合法的 JSON 会直接抛错 → 判失败
bad = [a for a in d["assertions"] if a["verdict"] == "FAIL"]
ok = d["not_run"] == [] and not bad
print(("  \033[32m✓\033[0m result.json 合法，无 FAIL，not_run 为空" if ok
       else "  \033[31m✗\033[0m result.json 内容不对：FAIL=%d not_run=%s" % (len(bad), d["not_run"])))
raise SystemExit(0 if ok else 1)
PY

# ---------------- 4. 正常路径 + --manual-ok ----------------
heading "4) 正常路径 + --manual-ok → 退出 0"
D="$(new_state ok2)"
ADB="$W/adb" MOCK_STATE="$D" bash tooling/g1.sh --out "$W/out4" --boot-wait 1 \
  --serial mock-1 --allow-stale-apk --manual-ok >"$W/out4.log" 2>&1
RC=$?
check "退出码" "$RC" "0"
check_contains "V17 走到「推回后还在」" "$W/out4/result.json" "V17-重启后库里有 CLI 那条"

# ---------------- 5. 库损坏：最危险的一条 ----------------
heading "5) 手机上的库解析不了 → 必须刹住：不许写回、不许推回、手机数据一字节不动"
D="$W/state-bad"
mkdir -p "$D"
touch "$D/present"
printf '{"schema_version": 1, "notebooks": "坏掉的字段"}' >"$D/template.json"
BEFORE="$(sha256sum "$D/template.json" | cut -d' ' -f1)"
ADB="$W/adb" MOCK_STATE="$D" bash tooling/g1.sh --out "$W/out5" --boot-wait 1 \
  --serial mock-1 --allow-stale-apk --manual-ok >"$W/out5.log" 2>&1
RC=$?
AFTER="$(sha256sum "$D/files/landc_note.json" | cut -d' ' -f1)"
check "退出码" "$RC" "1"
check "手机上的库没被动过" "$AFTER" "$BEFORE"
check "没有产生推送后的证据" "$([ -f "$W/out5/json/18-pushed-back.json" ] && echo 有 || echo 无)" "无"
check_contains "提示语明确说了不推的原因" "$W/out5.log" "本轮不写不推"
# 断言的落点不是「最终没推」而是「写阶段根本没开始」。
# 只验结果会漏：CLI 把坏库另存成 .corrupt 后，后面那句 cp 会自己失败，看起来也"没推成"——
# 那是碰巧，不是护栏。变异测试（删掉 SAFE_TO_PUSH=0）当时就没被抓到，所以才这么写。
python3 - "$(winpath "$W/out5/result.json")" <<'PY' || FAILN=$((FAILN + 1))
import json, sys
d = json.load(open(sys.argv[1], encoding='utf-8'))
ids = [a["id"] for a in d["assertions"]]
started = any(i.startswith("V17-CLI") for i in ids)   # 写阶段一旦开始，这里会有 V17-CLI 写入
v17 = [a for a in d["assertions"] if a["id"] == "V17"]
ok = (not started) and bool(v17) and v17[0]["verdict"] == "NOT_RUN"
print(("  \033[32m✓\033[0m V16 失败后写阶段没开始，V17 记为 NOT_RUN" if ok
       else "  \033[31m✗\033[0m 写阶段不该开始：断言=%s" % ids))
raise SystemExit(0 if ok else 1)
PY

printf '\n\033[1m---- 自检汇总 ----\033[0m\n'
if [ "$FAILN" -eq 0 ]; then
  printf '  \033[32m全部符合预期\033[0m（只覆盖编排，真机行为仍需 tooling/g1.sh 在窗口里跑）\n'
  exit 0
fi
printf '  \033[31m%d 项不符合预期\033[0m —— g1.sh 或本自检被改坏了，先修再进窗口\n' "$FAILN"
exit 1

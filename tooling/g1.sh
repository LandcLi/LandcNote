#!/usr/bin/env bash
# G1 的「真机层」六步，压成一条命令。
#
# 为什么需要它：G1 的 17 条判据里有 6 条只能真机证明（V01/V02/V03/V14/V16/V17），
# 每一步都是 adb，但它们前后强耦合 —— 少卸一次包、拿错一个 APK、日志清晚了，
# 结论就会朝「通过」方向偏。R05 踩过两次：待测包丢了只剩旧包、以及不卸载就装
# 会让「首开建库」变成读旧库。这两类错误在屏幕上看不出来，只会在结论里留个假的 PASS。
#
# 契约（与 strategy/08-device-pipeline.md 5.1 一致）：
#   bash tooling/g1.sh [--apk <path>] [--expect <sha256>] [--serial <s>] [--out <dir>]
#                      [--boot-wait <秒>] [--allow-stale-apk] [--manual-ok]
#
# 退出码（三态，沿用 verify.sh 的规矩）：
#   0  全部 PASS，且没有待人工确认项
#   1  有 FAIL（真机上的行为不对）
#   2  环境不满足 / 有脚本无法断言的项（无设备、指纹不符、界面可见性待肉眼看）
#
# ---- 这个脚本**不能**证明什么（写在这里防止下次自己高估它）----
# 1. V17 的最后一跳「App 界面上出现那条任务」是渲染，脚本只能证明库里还在、
#    App 重启后没把它丢掉。界面那一眼仍需人看 10 秒，脚本会把它列进待确认项。
# 2. V12（档位映射）、V13（逾期标红）不在本脚本范围 —— 它们在 L2（flutter test）。
# 3. 本脚本的「真机路径」在写它的时候**没有设备可跑**，只验过「无设备 → 退出 2」。
#    第一次窗口运行时请把 g1-runs/<run>/result.json 留档，逐条核对 detail，
#    不要因为「脚本说 PASS」就跳过看输出。
set -uo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 2
REPO_ROOT="$(pwd -W 2>/dev/null || pwd)"

PKG="forever.landc.landcnote"
ACTIVITY=".MainActivity"
REMOTE_DB="files/landc_note.json"

APK="build/app/outputs/flutter-apk/app-debug.apk"
EXPECT_SHA=""
SERIAL=""
OUT=""
BOOT_WAIT=15
ALLOW_STALE=0
MANUAL_OK=0

while [ $# -gt 0 ]; do
  case "$1" in
    --apk) APK="${2:-}"; shift 2 ;;
    --expect) EXPECT_SHA="${2:-}"; shift 2 ;;
    --serial) SERIAL="${2:-}"; shift 2 ;;
    --out) OUT="${2:-}"; shift 2 ;;
    --boot-wait) BOOT_WAIT="${2:-15}"; shift 2 ;;
    --allow-stale-apk) ALLOW_STALE=1; shift ;;
    --manual-ok) MANUAL_OK=1; shift ;;
    -h | --help)
      awk 'NR>1 && /^set -uo/ {exit} NR>1 {sub(/^# ?/, ""); print}' "${BASH_SOURCE[0]}"
      exit 0
      ;;
    *)
      echo "未知参数：$1（可用：--apk / --expect / --serial / --out / --boot-wait / --allow-stale-apk / --manual-ok）" >&2
      exit 2
      ;;
  esac
done

# 工具链：adb 在 ANDROID_HOME/platform-tools 下，不在系统 PATH 里。
if [ -f "/z/software/conding/project/.workbuddy/skills/local-toolchain/scripts/toolchain-env.sh" ]; then
  set +u
  # shellcheck disable=SC1091
  source "/z/software/conding/project/.workbuddy/skills/local-toolchain/scripts/toolchain-env.sh" >/dev/null 2>&1
  set -u
fi
ADB="${ADB:-adb}"
if ! command -v "$ADB" >/dev/null 2>&1; then
  echo "[环境不满足] 找不到 adb。设 ADB=/path/to/adb，或确认 ANDROID_HOME/platform-tools 在 PATH 里。" >&2
  exit 2
fi

PASS=()
FAIL=()
PEND=()   # 待人看一眼就能定论的项（--manual-ok 可清）
GAP=()    # 本轮确实没验到的项（**任何参数都清不掉**，只能下次窗口补）
REC=()    # result.json 的 assertions 行

jesc() { printf '%s' "$1" | tr -d '\r' | tr '\n' ' ' | sed -e 's/\\/\\\\/g' -e 's/"/\\"/g'; }

record() { # id verdict detail
  REC+=("    {\"id\": \"$1\", \"verdict\": \"$2\", \"detail\": \"$(jesc "$3")\"}")
}
ok() {
  PASS+=("$1")
  record "$1" "PASS" "$2"
  printf '  \033[32mPASS\033[0m  %-34s %s\n' "$1" "$2"
}
bad() {
  FAIL+=("$1")
  record "$1" "FAIL" "$2"
  printf '  \033[31mFAIL\033[0m  %-34s %s\n' "$1" "$2"
}
pend() {
  PEND+=("$1")
  record "$1" "MANUAL" "$2"
  printf '  \033[33m待人看\033[0m %-33s %s\n' "$1" "$2"
}
gap() {
  GAP+=("$1")
  record "$1" "NOT_RUN" "$2"
  printf '  \033[33m未验\033[0m   %-33s %s\n' "$1" "$2"
}

heading() { printf '\n\033[1m==> %s\033[0m\n' "$1"; }

# ---------------- 0. 环境闸门：设备 ----------------
heading "0/6 环境闸门（设备 / 指纹）"

mapfile -t DEVS < <("$ADB" devices | awk 'NR>1 && $2=="device"{print $1}')
if [ "${#DEVS[@]}" -eq 0 ]; then
  cat >&2 <<'EOF'
[环境不满足] 没有在线设备（adb devices 为空）。

  真机需要：USB 调试打开、插上、并在手机上点过「允许调试」。
  没有设备时本脚本什么也证明不了 —— 这不是 FAIL，是「没验」。
  回到窗口前能做的事：bash tooling/verify.sh（L1/L2 本机可跑）。
EOF
  exit 2
fi
if [ -z "$SERIAL" ]; then
  if [ "${#DEVS[@]}" -gt 1 ]; then
    echo "[环境不满足] 有 ${#DEVS[@]} 台设备在线，请用 --serial 指定一台：" >&2
    printf '  %s\n' "${DEVS[@]}" >&2
    exit 2
  fi
  SERIAL="${DEVS[0]}"
fi
case " ${DEVS[*]} " in
  *" $SERIAL "*) ;;
  *)
    echo "[环境不满足] 指定的设备 $SERIAL 不在线（在线：${DEVS[*]}）。" >&2
    exit 2
    ;;
esac

# 模拟器/非 arm64 一律拒跑：Q1 验的是 arm64 上 .so 能否加载，换 ABI 就没意义。
if ! bash tooling/check-real-device.sh "$SERIAL" >/tmp/g1-device.txt 2>&1; then
  cat /tmp/g1-device.txt >&2
  echo "[环境不满足] 上面这台设备不能用于 G1（模拟器或非 arm64）。" >&2
  exit 2
fi
MODEL="$("$ADB" -s "$SERIAL" shell getprop ro.product.model 2>/dev/null | tr -d '\r\n')"
ANDROID_VER="$("$ADB" -s "$SERIAL" shell getprop ro.build.version.release 2>/dev/null | tr -d '\r\n')"
ABI="$("$ADB" -s "$SERIAL" shell getprop ro.product.cpu.abi 2>/dev/null | tr -d '\r\n')"
echo "    设备：$SERIAL  $MODEL  Android $ANDROID_VER  $ABI"

# ---------------- 0b. 环境闸门：APK 指纹 ----------------
if [ ! -f "$APK" ]; then
  echo "[环境不满足] 找不到 APK：$APK" >&2
  echo "  先跑：bash tooling/build-apk.sh（本机 dl.google.com 不通时只能换机器出包）" >&2
  exit 2
fi

APK_SHA="$(sha256sum "$APK" | cut -d' ' -f1)"
APK_SIZE="$(stat -c %s "$APK" 2>/dev/null || echo 0)"
APK_TIME="$(stat -c %y "$APK" 2>/dev/null | cut -d'.' -f1)"

# 指纹校验是这套流程的命门：R05 那次待测包整目录消失、只剩 11-25 的旧包，
# 如果当时直接装，V03 会得到假 FAIL。必须在**安装之前**拦住。
if [ -n "$EXPECT_SHA" ]; then
  if [ "$APK_SHA" != "$EXPECT_SHA" ]; then
    cat >&2 <<EOF
[环境不满足] APK 指纹不符，拒绝安装。

  期望：$EXPECT_SHA
  实际：$APK_SHA
  文件：$APK（$APK_SIZE bytes，$APK_TIME）

  这几乎总是「装到了别的包」：build/ 被清过、你手里是 dist/ 里的历史归档、
  或者出包之后又改过源码。先用 git diff 确认源码状态，再决定是重出包还是换指纹。
EOF
    exit 2
  fi
  echo "    指纹：$APK_SHA（与 --expect 一致）"
else
  echo "    指纹：$APK_SHA"
  echo "    注意：没给 --expect，这个指纹只是**记录**，没有核对过。"
fi

# 源码比包新 → 包不包含当前代码。不是 FAIL，但必须由人事先知道。
NEWER="$(
  find lib -name '*.dart' -newer "$APK" 2>/dev/null
  find rust/src rust/core-note/src -name '*.rs' -newer "$APK" 2>/dev/null
  find pubspec.yaml android/app/build.gradle.kts android/app/build.gradle -newer "$APK" 2>/dev/null
)"
NEWER="$(printf '%s\n' "$NEWER" | grep -v '^$' | head -8)"
if [ -n "$NEWER" ]; then
  echo "    警告：以下源码比这个包新（包不包含这些改动）——"
  printf '%s\n' "$NEWER" | sed 's/^/      /'
  if [ "$ALLOW_STALE" -eq 0 ]; then
    cat >&2 <<'EOF'
[环境不满足] 包比源码旧，拒绝跑（要跑就显式加 --allow-stale-apk）。

  这条闸门不是形式主义：用旧包验新代码，最坏的结果是 PASS 一个已经不存在的实现。
  确实要用这个包（例如只验 V03 首开建库，而新改的是与建库无关的 UI 逻辑）时：
    bash tooling/g1.sh --allow-stale-apk ...
  并在裁决里写明「本包不含 <哪些文件> 的改动，V1x 的结论不得由它得出」。
EOF
    exit 2
  fi
  echo "    已按 --allow-stale-apk 继续：结论只能覆盖包里实际有的代码。"
fi

# ABI 是安装后崩溃的最常见原因，且不需要设备就能查。
if ! bash tooling/check-apk-abis.sh "$APK" >/tmp/g1-abi.txt 2>&1; then
  cat /tmp/g1-abi.txt >&2
  echo "[环境不满足] APK 的 ABI 检查不通过（装上去大概率崩）。" >&2
  exit 2
fi
echo "    ABI：arm64-v8a / x86_64 均带 libnote_ffi.so，无 armeabi-v7a"

# ---------------- 证据目录 ----------------
if [ -z "$OUT" ]; then
  OUT="g1-runs/run-$(date +%Y%m%d-%H%M%S)"
fi
RUN_NAME="$(basename "$OUT")"
mkdir -p "$OUT/json" || exit 2

{
  echo "sha256: $APK_SHA"
  echo "size:   $APK_SIZE"
  echo "built:  $APK_TIME"
  echo "path:   $APK"
  echo "expect: ${EXPECT_SHA:-<未提供>}"
} >"$OUT/apk.txt"
{
  echo "serial:  $SERIAL"
  echo "model:   $MODEL"
  echo "android: $ANDROID_VER"
  echo "abi:     $ABI"
  echo "time:    $(date -Iseconds)"
} >"$OUT/device.txt"
echo "    证据目录：$OUT"

# 任何一步中途退出，也要留下 result.json —— 否则证据只剩半截日志，无法复盘。
finalize() { # $1 = 提前结束的原因（正常跑完传空）
  local reason="${1:-}"
  if [ -n "$reason" ]; then
    record "RUN" "ABORTED" "$reason"
  fi
  {
    printf '{\n'
    printf '  "run": "%s",\n' "$RUN_NAME"
    printf '  "finished": "%s",\n' "$(date -Iseconds)"
    printf '  "aborted": "%s",\n' "$(jesc "$reason")"
    printf '  "apk": {"sha256": "%s", "size": %s, "built": "%s", "expect": "%s"},\n' \
      "$APK_SHA" "${APK_SIZE:-0}" "$APK_TIME" "${EXPECT_SHA:-}"
    printf '  "device": {"serial": "%s", "model": "%s", "android": "%s", "abi": "%s"},\n' \
      "$(jesc "$SERIAL")" "$(jesc "$MODEL")" "$(jesc "$ANDROID_VER")" "$(jesc "$ABI")"
    printf '  "assertions": [\n'
    local i=0
    for r in "${REC[@]}"; do
      i=$((i + 1))
      if [ "$i" -lt "${#REC[@]}" ]; then printf '%s,\n' "$r"; else printf '%s\n' "$r"; fi
    done
    printf '  ],\n'
    printf '  "manual_checks": ['
    local m=0
    for p in "${PEND[@]:-}"; do
      [ -z "$p" ] && continue
      m=$((m + 1))
      [ "$m" -gt 1 ] && printf ', '
      printf '"%s"' "$(jesc "$p")"
    done
    printf '],\n'
    printf '  "not_run": ['
    local g=0
    for p in "${GAP[@]:-}"; do
      [ -z "$p" ] && continue
      g=$((g + 1))
      [ "$g" -gt 1 ] && printf ', '
      printf '"%s"' "$(jesc "$p")"
    done
    printf ']\n}\n'
  } >"$OUT/result.json"

  printf '\n\033[1m---- 裁决 ----\033[0m\n'
  printf '  证据：%s\n' "$OUT"
  printf '  PASS %d 项：%s\n' "${#PASS[@]}" "${PASS[*]:-—}"
  if [ -n "$reason" ]; then
    printf '  \033[31m整轮未跑完\033[0m：%s（后面的判据连机会都没有，不能记为 PASS/NOT_RUN 之外的任何状态）\n' "$reason"
  fi
  if [ "${#FAIL[@]}" -gt 0 ]; then
    printf '  \033[31mFAIL %d 项：%s\033[0m\n' "${#FAIL[@]}" "${FAIL[*]}"
  fi
  if [ "${#GAP[@]}" -gt 0 ]; then
    printf '  \033[33m本轮未验 %d 项：%s\033[0m\n' "${#GAP[@]}" "${GAP[*]}"
    printf '  （这些不是通过，也不是失败 —— 是「没机会证明」。下次窗口要补，任何参数都清不掉）\n'
  fi
  if [ "${#PEND[@]}" -gt 0 ]; then
    printf '  \033[33m待人看一眼 %d 项：%s\033[0m\n' "${#PEND[@]}" "${PEND[*]}"
    printf '  （确认之后用 --manual-ok 重跑可把退出码归 0；不要直接手改 result.json）\n'
  fi
  printf '  VERDICT.md 仍需人写：脚本给的是证据与断言，不是裁决。\n'

  if [ "${#FAIL[@]}" -gt 0 ] || [ -n "$reason" ]; then
    exit 1
  fi
  # 未验项优先于人工项：--manual-ok 只代表人看过界面了，不代表没跑的检查跑过了。
  if [ "${#GAP[@]}" -gt 0 ]; then
    exit 2
  fi
  if [ "${#PEND[@]}" -gt 0 ] && [ "$MANUAL_OK" -eq 0 ]; then
    exit 2
  fi
  exit 0
}

# ---------------- 1. 卸载 → 安装 ----------------
heading "1/6 卸载旧包 → 确认私有目录消失 → 安装"
# 不卸载就装，等于让 V03「首开建库」去读上一轮留下的库 —— 那条会变成假 PASS。
# 这是 R05 记录里最贵的教训之一：屏幕上看起来完全一样。
"$ADB" -s "$SERIAL" shell pm uninstall "$PKG" >/dev/null 2>&1 || true
LEFT="$("$ADB" -s "$SERIAL" shell run-as "$PKG" ls files/ 2>&1 | tr -d '\r')"
case "$LEFT" in
  *landc_note.json*)
    bad "V00-卸载" "卸载后仍能读到 files/landc_note.json —— V03 会是假 PASS，整轮无意义"
    finalize "卸载未生效"
    ;;
  *)
    ok "V00-卸载" "pm path 为空，私有目录已随包删除（run-as 输出：$(printf '%s' "$LEFT" | head -1)）"
    ;;
esac

INSTALL_OUT="$("$ADB" -s "$SERIAL" install -r "$APK" 2>&1 | tr -d '\r')"
printf '%s\n' "$INSTALL_OUT" >"$OUT/evidence-V01-install.txt"   # 原始，不缩进
printf '%s\n' "$INSTALL_OUT" | sed 's/^/    /'
if printf '%s' "$INSTALL_OUT" | grep -q 'Success'; then
  ok "V01-安装" "adb install 返回 Success"
else
  bad "V01-安装" "adb install 输出里没有 Success：$(printf '%s' "$INSTALL_OUT" | tail -2)"
  finalize "安装失败"
fi
PM_PATH="$("$ADB" -s "$SERIAL" shell pm path "$PKG" 2>/dev/null | tr -d '\r')"
case "$PM_PATH" in
  package:*) ok "V01-包已注册" "$PM_PATH" ;;
  *) bad "V01-包已注册" "pm path 为空，包没装上" ;;
esac

# ---------------- 2. 启动 → 扫日志 ----------------
heading "2/6 冷启动 → 等首帧（${BOOT_WAIT}s）→ 扫 logcat 崩溃/加载失败"
# 先清日志：不清的话，上一轮装包的日志会混进来，扫描结果不可信。
"$ADB" -s "$SERIAL" logcat -c >/dev/null 2>&1
AM_OUT="$("$ADB" -s "$SERIAL" shell am start -W -n "$PKG/$ACTIVITY" 2>&1 | tr -d '\r')"
printf '%s\n' "$AM_OUT" >"$OUT/evidence-V02-amstart.txt"
printf '%s\n' "$AM_OUT" | sed 's/^/    /'
case "$AM_OUT" in
  *"Status: ok"* | *"Complete"*) ;;
  *)
    bad "V02-启动命令" "am start 未返回 ok：$(printf '%s' "$AM_OUT" | tail -2)"
    ;;
esac
sleep "$BOOT_WAIT"

PID="$("$ADB" -s "$SERIAL" shell pidof "$PKG" 2>/dev/null | tr -d '\r\n')"
if [ -n "$PID" ]; then
  ok "V02-进程存活" "pid=$PID（${BOOT_WAIT}s 后仍在）"
  "$ADB" -s "$SERIAL" logcat -d --pid="$PID" >"$OUT/logcat-boot.txt" 2>/dev/null
else
  bad "V02-进程存活" "${BOOT_WAIT}s 后 pidof 为空 —— 启动即崩，看 logcat-boot.txt"
  "$ADB" -s "$SERIAL" logcat -d >"$OUT/logcat-boot.txt" 2>/dev/null
fi

# 黑名单来自 V02 判据原文 + Rust panic。用 --pid 过滤过，所以不会撞上系统其它进程。
BAD_RE='UnsatisfiedLinkError|Failed to load native library|cannot locate symbol|dlopen failed|panicked at|FATAL EXCEPTION'
HITS="$(grep -aE "$BAD_RE" "$OUT/logcat-boot.txt" 2>/dev/null | head -5)"
if [ -z "$HITS" ]; then
  ok "V02-加载与崩溃" "logcat 无 $BAD_RE 命中（$(wc -l <"$OUT/logcat-boot.txt" 2>/dev/null || echo 0) 行）"
else
  bad "V02-加载与崩溃" "$(printf '%s' "$HITS" | head -2 | tr '\n' ' | ')"
fi

# ---------------- 3. 首开建库 ----------------
heading "3/6 首开建库：run-as 读私有目录 → 校验 v2"
FILES_LS="$("$ADB" -s "$SERIAL" shell run-as "$PKG" ls -l files/ 2>&1 | tr -d '\r')"
printf '%s\n' "$FILES_LS" >"$OUT/evidence-V03-files.txt"
case "$FILES_LS" in
  *landc_note.json*) ok "V03-库文件存在" "$(printf '%s' "$FILES_LS" | grep landc_note.json | head -1)" ;;
  *)
    bad "V03-库文件存在" "files/ 下没有 landc_note.json：$(printf '%s' "$FILES_LS" | head -2 | tr '\n' ' ')"
    finalize "首开未建库"
    ;;
esac

DB0="$OUT/json/00-before.json"
"$ADB" -s "$SERIAL" exec-out run-as "$PKG" cat "$REMOTE_DB" >"$DB0" 2>/dev/null
SIZE0="$(stat -c %s "$DB0" 2>/dev/null || echo 0)"
if [ "$SIZE0" -lt 2 ]; then
  bad "V03-库可读" "拉回来的文件只有 $SIZE0 字节（exec-out run-as cat 失败？）"
  finalize "拉库失败"
else
  ok "V03-库可读" "$SIZE0 bytes → json/00-before.json"
fi

# 结构校验：有 python 就真解析；没有就退回 grep，并如实标注口径。
if command -v python3 >/dev/null 2>&1; then
  VERDICT="$(python3 - "$DB0" <<'PY'
import json, sys
p = sys.argv[1]
try:
    d = json.load(open(p, encoding='utf-8'))
except Exception as e:
    print("FAIL|不是合法 JSON：%s" % e); raise SystemExit
sv = d.get("schema_version")
lists = len(d.get("task_lists") or [])
docs = len(d.get("documents") or [])
if sv != 2:
    print("FAIL|schema_version=%r（期望 2）" % sv)
else:
    print("PASS|schema_version=2, task_lists=%d, documents=%d" % (lists, docs))
PY
)"
  case "$VERDICT" in
    PASS*) ok "V03-v2 结构" "${VERDICT#PASS|}" ;;
    *) bad "V03-v2 结构" "${VERDICT#FAIL|}" ;;
  esac
else
  if grep -aqE '"schema_version"[[:space:]]*:[[:space:]]*2' "$DB0"; then
    ok "V03-v2 结构" 'schema_version=2（grep 口径：本机无 python3，没做整份 JSON 解析）'
  else
    bad "V03-v2 结构" 'grep 没找到 "schema_version": 2'
  fi
fi

# ---------------- 4. force-stop → 重启 → 再拉 ----------------
heading "4/6 force-stop → 重启 → 再拉一次（证明真的落盘）"
"$ADB" -s "$SERIAL" shell am force-stop "$PKG" >/dev/null 2>&1
sleep 1
PID_GONE="$("$ADB" -s "$SERIAL" shell pidof "$PKG" 2>/dev/null | tr -d '\r\n')"
if [ -z "$PID_GONE" ]; then
  ok "V14-进程已杀" "force-stop 后 pidof 为空（这条不是走过场：没杀干净就证明不了落盘）"
else
  bad "V14-进程已杀" "force-stop 后仍有 pid=$PID_GONE"
fi

"$ADB" -s "$SERIAL" shell am start -W -n "$PKG/$ACTIVITY" >/dev/null 2>&1
sleep "$BOOT_WAIT"
DB1="$OUT/json/after-restart.json"
"$ADB" -s "$SERIAL" exec-out run-as "$PKG" cat "$REMOTE_DB" >"$DB1" 2>/dev/null
SHA0="$(sha256sum "$DB0" 2>/dev/null | cut -d' ' -f1)"
SHA1="$(sha256sum "$DB1" 2>/dev/null | cut -d' ' -f1)"
if [ ! -s "$DB1" ]; then
  bad "V14-重启后库还在" "重启后拉回来的文件是空的"
  # 库空了就不要再往下走：下一步会把空库拷给 CLI，CLI 会「建一个空库」然后推回手机，
  # 于是 V17 会在一片废墟上 PASS —— 那是最坏的一种假绿。
  finalize "重启后库为空，后续步骤无意义"
elif [ "$SHA0" = "$SHA1" ]; then
  ok "V14-重启后库还在" "两次字节一致（sha256 ${SHA0:0:12}…）"
else
  # 字节不一致**未必**是丢数据：core 可能在打开时刷新了 updated_at。
  # 所以这里判 PASS 但把差异记下来 —— 把合法行为判红，比漏判更伤这条断言的可信度。
  ok "V14-重启后库还在" "库仍在且非空，但两次字节不一致（${SHA0:0:12}… → ${SHA1:0:12}…），需人判断是否只是时间戳刷新"
  pend "V14-字节一致性" "两次 sha256 不同，需人确认差异是否仅为 updated_at"
fi

# ---------------- 5. CLI 读 / 写 → 推回 → 重启 → 拉回 ----------------
heading "5/6 CLI 读手机库 → CLI 写入 → 推回 → 重启 → 拉回（V16/V17）"
CLI=""
for cand in rust/target/release/note-cli.exe rust/target/debug/note-cli.exe \
  rust/target/release/note-cli rust/target/debug/note-cli; do
  [ -x "$cand" ] && CLI="$cand" && break
done
if [ -z "$CLI" ]; then
  echo "    没有 note-cli，增量构建一次…"
  (cd rust && cargo build -p note-cli --quiet) >/tmp/g1-cli-build.log 2>&1 || {
    tail -5 /tmp/g1-cli-build.log >&2
  }
  for cand in rust/target/release/note-cli.exe rust/target/debug/note-cli.exe \
    rust/target/release/note-cli rust/target/debug/note-cli; do
    [ -x "$cand" ] && CLI="$cand" && break
  done
fi
if [ -z "$CLI" ]; then
  # 这不是 App 的问题，是「本机没工具」，归待确认而不是 FAIL。
  gap "V16/V17" "note-cli 不存在且构建失败，CLI 跨进程互操作本轮未验（看 /tmp/g1-cli-build.log）"
else
  PHONE0="$OUT/json/16-phone-written.json"
  cp "$DB1" "$PHONE0"
  SAFE_TO_PUSH=1

  # 读库只用一条命令：`lists`。2026-11-28 逐字核对过，实现分支与
  # test/g1-device 上的 CLI 都有这个命令（旧版还有 stats），所以脚本跟着
  # 测试分支走也能跑。
  #
  # **不要写成「lists 失败就试 list/tasks」的重试**：CLI 打开解析不了的库时会
  # 先把它另存成 .corrupt、再建一个空库（见下面的刹车注释）。第一次尝试已经把
  # 文件换成了空库，第二次重试就会在那个空库上「成功」—— 护栏当场失效，
  # 自检场景 5 抓到过（库被改写、还推出了空库）。
  if "$CLI" --db "$PHONE0" lists >"$OUT/evidence-V16-lists.txt" 2>&1; then
    DETAIL="$("$CLI" --db "$PHONE0" stats 2>&1 | tr -d '\r' | head -1)"
    [ -n "$DETAIL" ] || DETAIL="（这版 CLI 没有 stats）"
    ok "V16-CLI 读手机库" "$DETAIL"
  else
    bad "V16-CLI 读手机库" "note-cli 读这份库失败：$(tail -2 "$OUT/evidence-V16-lists.txt" | tr '\n' ' ')"
    # 这里必须刹车，理由实测过：CLI 遇到解析不了的库不是报错退出，而是
    # 「把原文件另存为 .corrupt，再建一个新的空库」（mock 跑通时踩到的）。
    # 若继续往下写、把那个空库推回手机，等于用一次 PASS 抹掉手机上的全部数据。
    SAFE_TO_PUSH=0
    gap "V17" "V16 没读通，本轮不写不推 —— 否则可能把 CLI 新建的空库推回手机，抹掉原有数据"
  fi

  if [ "$SAFE_TO_PUSH" -eq 1 ]; then
    TITLE="来自 CLI 的任务 $(date +%H%M%S)"
    CLI_WRITE="$OUT/json/17-cli-written.json"
    if cp "$PHONE0" "$CLI_WRITE" && "$CLI" --db "$CLI_WRITE" task "$TITLE" >"$OUT/evidence-V17-cliwrite.txt" 2>&1; then
      ok "V17-CLI 写入" "$(tr -d '\r' <"$OUT/evidence-V17-cliwrite.txt" | head -1)"

      # 写后自检：原有条目必须一条不少，任务必须正好 +1。
      # 只 grep 新标题是不够的 —— 空库 + 一条新任务也能 grep 到，而那个空库一旦推回手机，
      # 「V17 PASS」就是在一地废墟上得到的结论。
      if command -v python3 >/dev/null 2>&1; then
        CHECK="$(python3 - "$PHONE0" "$CLI_WRITE" <<'PY'
import json, sys
try:
    a = json.load(open(sys.argv[1], encoding='utf-8'))
    b = json.load(open(sys.argv[2], encoding='utf-8'))
except Exception as e:
    print("FAIL|CLI 写完之后读不回来：%s" % e); raise SystemExit
def ids(d, k): return {x.get("id") for x in (d.get(k) or [])}
lost = [k for k in ("notebooks", "task_lists", "documents", "tasks") if not ids(a, k) <= ids(b, k)]
new_tasks = ids(b, "tasks") - ids(a, "tasks")
if lost:
    print("FAIL|写回后 %s 里的条目丢了" % ",".join(lost))
elif b.get("schema_version") != 2:
    print("FAIL|写回后 schema_version=%r" % b.get("schema_version"))
elif len(new_tasks) != 1:
    print("FAIL|任务条目不是 +1（新增 %d 条）" % len(new_tasks))
else:
    print("PASS|原有条目全在，任务 +1（%s）" % next(iter(new_tasks)))
PY
)"
      else
        CHECK="SKIP|本机没有 python3，无法逐条核对写回后的库，故不推回手机"
      fi
      case "$CHECK" in
        PASS*) ok "V17-原有数据未被写坏" "${CHECK#PASS|}" ;;
        SKIP*)
          SAFE_TO_PUSH=0
          gap "V17" "${CHECK#SKIP|}"
          ;;
        *)
          bad "V17-原有数据未被写坏" "${CHECK#FAIL|}"
          SAFE_TO_PUSH=0
          ;;
      esac
    else
      bad "V17-CLI 写入" "note-cli task 失败：$(tail -2 "$OUT/evidence-V17-cliwrite.txt" 2>/dev/null | tr '\n' ' ')"
      SAFE_TO_PUSH=0
    fi
  fi

  if [ "$SAFE_TO_PUSH" -eq 1 ]; then
    # 推回手机。必须用 stdin 管道：run-as 的 uid 读不到 /data/local/tmp，adb push 到那里没用。
    "$ADB" -s "$SERIAL" shell am force-stop "$PKG" >/dev/null 2>&1
    "$ADB" -s "$SERIAL" shell "run-as $PKG sh -c 'cat > $REMOTE_DB'" <"$CLI_WRITE" 2>/dev/null
    "$ADB" -s "$SERIAL" shell am start -W -n "$PKG/$ACTIVITY" >/dev/null 2>&1
    sleep "$BOOT_WAIT"
    DB2="$OUT/json/18-pushed-back.json"
    "$ADB" -s "$SERIAL" exec-out run-as "$PKG" cat "$REMOTE_DB" >"$DB2" 2>/dev/null
    if grep -aq "$TITLE" "$DB2"; then
      ok "V17-重启后库里有 CLI 那条" "「$TITLE」出现在 json/18-pushed-back.json，App 没把它丢掉"
      pend "V17-界面可见" "请看一眼待办页是否有「$TITLE」（脚本只能验库，验不了渲染）"
    else
      bad "V17-重启后库里有 CLI 那条" "推回后重启，库里找不到「$TITLE」—— 要么推失败，要么 App 启动时覆盖了"
    fi
  fi
fi

finalize ""

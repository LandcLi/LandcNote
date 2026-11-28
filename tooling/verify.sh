#!/usr/bin/env bash
# 一条命令验证「一份 core、三端一致」有没有被改坏。
#
# 用法：
#   bash tooling/verify.sh                  # 全量
#   bash tooling/verify.sh --fast           # 跳过 flutter analyze（SMB 网络盘上它会卡死）
#   bash tooling/verify.sh --changed        # 按「这次改了什么」决定跑哪层（见下）
#   bash tooling/verify.sh --changed --since origin/feat/rust-core   # 与某个 ref 比
#   bash tooling/verify.sh --allow-partial  # 有未覆盖项时也返回 0（给脚本/CI 之外的自动化用）
#
# 分流（--changed）依据 strategy/08-device-pipeline.md 第四节的表：
#
#   改了 rust/core-note/**            → L1 + L2
#   改了 lib/**  test/**              → L2
#   改了 rust/src/**  android/**  pubspec*  → L2 + L3
#
# L3 是「真机层」，本脚本跑不了 —— 它会记成「未覆盖」并指向 tooling/g1.sh，
# 而不是假装跑过。这条比省时间重要：分流最容易变成「没跑 = 通过」。
#
# 退出码（三态，不要只看「有没有报错」）：
#   0  全部通过，且没有未覆盖项 —— 本机结论完整
#   1  有失败项
#   2  没有失败，但有未覆盖项 —— 本机结论不完整，需 CI 补
#
# 为什么是三态：这个项目最贵的错误是把「写了」当成「验了」。脚本如果只有
# 成功/失败两态，那么「本机跑不了的检查」就会被悄悄算成通过。2 就是那个
# 「我没验，别说我验了」的出口。
#
# 四步：Rust 测试 / Flutter 静态检查 / Flutter 测试（L2）/ 出包 ABI 校验。
#
# 与 CI（.github/workflows/ci.yml）的关系：
#   CI 跑第 1、2 项（Linux 上很快）；第 3 项要一个可加载的 native 库、
#   第 4 项要一个真出过的包，都只能在本机跑。
#
# 注意第 3 项：`flutter test` 全 skip 时退出码是 0，所以脚本解析 `+N ~M` 计数，
# 有 skip 就归「未覆盖」而不是「通过」。
#
# 本机限制（2026-11-28 实测，有证据）：`flutter analyze` 会打印
# "Analyzing LandcNote..." 与 analysis server 的 LSP 握手结果之后再无输出，
# 7 分钟时被 SIGTERM（143）杀掉 —— 不是慢，是卡死（Z: 是网络盘）。
# 所以第 2 步带超时，超时后用 `dart analyze` 代跑，并**明确标注为代跑**，
# 绝不当成 `flutter analyze` 通过。
set -uo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
FAST=0
ALLOW_PARTIAL=0
CHANGED=0
SINCE=""
while [ $# -gt 0 ]; do
  case "$1" in
    --fast) FAST=1; shift ;;
    --allow-partial) ALLOW_PARTIAL=1; shift ;;
    --changed) CHANGED=1; shift ;;
    --since)
      SINCE="${2:-}"
      [ -n "$SINCE" ] || { echo "--since 需要一个 ref（例如 origin/feat/rust-core）" >&2; exit 2; }
      CHANGED=1
      shift 2
      ;;
    -h | --help)
      awk 'NR>1 && /^set -uo/ {exit} NR>1 {sub(/^# ?/, ""); print}' "${BASH_SOURCE[0]}"
      exit 0
      ;;
    *)
      echo "未知参数：$1（可用：--fast / --changed / --since <ref> / --allow-partial）" >&2
      exit 2
      ;;
  esac
done

# 工具链（flutter / cargo 都在项目外的统一落位里）
if [ -f "/z/software/conding/project/.workbuddy/skills/local-toolchain/scripts/toolchain-env.sh" ]; then
  set +u
  # shellcheck disable=SC1091
  source "/z/software/conding/project/.workbuddy/skills/local-toolchain/scripts/toolchain-env.sh" >/dev/null 2>&1
  set -u
fi

PASS=()
FAIL=()
UNCOVERED=()
NOTES=()

heading() {
  printf '\n\033[1m==> %s\033[0m\n' "$1"
}

# ---------- 0. 分流：这次到底该跑哪层 ----------
RUN_RUST=1
RUN_ANALYZE=1
RUN_FLUTTER=1
RUN_APK=1
# L3 只有分流时才判得出来（要看改了哪些路径）；全量模式下它不参与，也就不该冒充「未覆盖」。
RUN_L3=0

if [ "$CHANGED" -eq 1 ]; then
  RUN_RUST=0
  RUN_ANALYZE=0
  RUN_FLUTTER=0
  RUN_APK=0
  RUN_L3=0

  cd "$REPO_ROOT" || exit 1
  if [ -n "$SINCE" ]; then
    git rev-parse --verify --quiet "$SINCE" >/dev/null || {
      echo "找不到 ref：$SINCE" >&2
      exit 2
    }
    CHANGED_FILES="$(git diff --name-only "$SINCE" --; git ls-files --others --exclude-standard)"
  else
    # 默认比「工作区 + 暂存区」对 HEAD —— 也就是「我刚改了什么」，这正是日常要判的。
    CHANGED_FILES="$(git diff --name-only HEAD --; git ls-files --others --exclude-standard)"
  fi
  CHANGED_FILES="$(printf '%s\n' "$CHANGED_FILES" | grep -v '^$' | sort -u)"

  if [ -z "$CHANGED_FILES" ]; then
    printf '\n\033[1m==> 分流\033[0m\n'
    echo "  工作区没有改动（与 HEAD 一致）—— 没有东西要验。"
    echo "  要全量跑一次就去掉 --changed。"
    exit 0
  fi

  N_RUST=0
  N_DART=0
  N_L3=0
  OTHER=0
  while IFS= read -r f; do
    case "$f" in
      rust/core-note/*)
        RUN_RUST=1
        RUN_FLUTTER=1
        N_RUST=$((N_RUST + 1))
        ;;
      rust/note-cli/*)
        RUN_RUST=1
        N_RUST=$((N_RUST + 1))
        ;;
      rust/src/*)
        # FFI 绑定层：Dart 侧要跟着改，且装进包才有意义 → L2 + L3
        RUN_FLUTTER=1
        RUN_L3=1
        N_DART=$((N_DART + 1))
        N_L3=$((N_L3 + 1))
        ;;
      lib/* | test/*)
        RUN_FLUTTER=1
        RUN_ANALYZE=1
        N_DART=$((N_DART + 1))
        ;;
      android/* | pubspec.yaml | pubspec.lock)
        RUN_FLUTTER=1
        RUN_L3=1
        RUN_APK=1
        N_L3=$((N_L3 + 1))
        ;;
      tooling/* | *.md | .gitignore | .github/*)
        # 脚本/文档不影响产物，但也不算「验过」—— 记一笔，免得以后以为是漏了。
        OTHER=$((OTHER + 1))
        ;;
      *)
        # 认不出来的路径按最保守的算：全跑。宁可多花 2 分钟，别漏一层。
        RUN_RUST=1
        RUN_ANALYZE=1
        RUN_FLUTTER=1
        RUN_APK=1
        RUN_L3=1
        OTHER=$((OTHER + 1))
        ;;
    esac
  done <<<"$CHANGED_FILES"

  printf '\n\033[1m==> 分流\033[0m（%s）\n' "${SINCE:-工作区 vs HEAD}"
  printf '%s\n' "$CHANGED_FILES" | head -12 | sed 's/^/    /'
  N_ALL="$(printf '%s\n' "$CHANGED_FILES" | wc -l)"
  [ "$N_ALL" -gt 12 ] && echo "    …共 $N_ALL 个文件"
  echo "    命中：rust $N_RUST / dart $N_DART / 打包相关 $N_L3 / 其它 $OTHER"
  echo "    决定：$(
    s=""
    [ "$RUN_RUST" -eq 1 ] && s="$s L1"
    [ "$RUN_FLUTTER" -eq 1 ] && s="$s L2"
    [ "$RUN_L3" -eq 1 ] && s="$s L3(需真机)"
    printf '%s' "${s:- 无}"
  )"
  # 注意别写成 [ -z "$RUN_RUST$RUN_FLUTTER$RUN_APK" ] —— 三个 0 拼起来是 "000"，非空。
  if [ "$RUN_RUST" -eq 0 ] && [ "$RUN_FLUTTER" -eq 0 ] && [ "$RUN_APK" -eq 0 ]; then
    printf '\n\033[1m==> 无需本机检查\033[0m\n'
    echo "  这次只动了脚本/文档，L1/L2/L3 都不会因为它改变。"
    echo "  但注意：改了 tooling/ 里的脚本本身，理应跑一下它自己的自检（如 g1-selftest.sh）。"
    exit 0
  fi
fi

# ---------- 1. Rust core 测试 ----------
if [ "$RUN_RUST" -eq 1 ]; then
  heading "Rust 测试（core-note / FFI / CLI）"
  OUT="$(cd "$REPO_ROOT/rust" && cargo test --workspace --locked 2>&1)"
  RC=$?
  printf '%s\n' "$OUT" | tail -25
  if [ "$RC" -eq 0 ]; then
    PASS+=("Rust 测试")
  else
    FAIL+=("Rust 测试")
  fi
fi

# ---------- 2. Flutter 静态检查 ----------
ANALYZE_TIMEOUT="${VERIFY_ANALYZE_TIMEOUT:-300}"
if [ "$RUN_ANALYZE" -eq 0 ]; then
  # 分流模式下没动 Dart：跳过是**对的**，不该记成「未覆盖」——
  # 否则每次改 Rust 都会多一条假缺口，久了就没人看这一栏了。
  heading "Flutter 静态检查（本次改动不涉及 Dart，跳过）"
elif [ "$FAST" -eq 1 ]; then
  heading "Flutter 静态检查（--fast 跳过）"
  UNCOVERED+=("Flutter analyze（--fast 跳过）")
else
  heading "Flutter 静态检查（超时 ${ANALYZE_TIMEOUT}s；超时即视为本机不可用）"
  OUT="$(cd "$REPO_ROOT" && timeout "$ANALYZE_TIMEOUT" flutter analyze --no-pub --no-fatal-infos 2>&1)"
  RC=$?
  printf '%s\n' "$OUT" | tail -8
  if [ "$RC" -eq 0 ]; then
    PASS+=("Flutter analyze")
  elif [ "$RC" -eq 124 ]; then
    # 卡死：用 dart analyze 代跑，但结论必须标成「代跑」。
    # 注意上面若有 "Unable to determine engine version" / "Unable to find git in
    # your PATH"，那是启动阶段被 SIGTERM 打断的假象 —— 换 6s 超时就什么都不打，
    # 不是环境缺 git、也不是缺 engine。别顺着这两句去查环境。
    echo "    flutter analyze 在 ${ANALYZE_TIMEOUT}s 内无结果（卡死），改用 dart analyze 代跑…"
    SUB="$(cd "$REPO_ROOT" && dart analyze 2>&1)"
    SRC=$?
    printf '%s\n' "$SUB" | tail -8
    if [ "$SRC" -eq 0 ]; then
      UNCOVERED+=("Flutter analyze（本机卡死，dart analyze 代跑通过）")
      NOTES+=("analyze 口径：本机结论来自 dart analyze，CI 用的是 flutter analyze，两者不完全等价")
    else
      FAIL+=("Flutter analyze（dart analyze 代跑报错）")
    fi
  else
    FAIL+=("Flutter analyze")
  fi
fi

# ---------- 3. Flutter 测试（L2：真实 core + UI 层） ----------
# 这一层是 V12（Urgent 并入 high）、V13（逾期标红）等判据的本机出口。
#
# **不能只看退出码**：`flutter test` 在「全部 skip」时退出码是 0，输出
#   "00:00 +0 ~2: All tests skipped."
# 也就是说「L2 根本没跑」在外层看来等于「通过」—— 与本脚本反对的假绿同源。
# 所以必须解析 `+N ~M` 里的 skip 计数，有任何 skip 就归入「未覆盖」。
#
# L2 依赖 note_ffi 动态库；缺库时测试自身会 skip（这是对的，CI 上不该红），
# 所以这里先尝试增量构建一次，构建不出来才退回「未覆盖」。
if [ "$RUN_FLUTTER" -eq 1 ]; then
heading "Flutter 测试（L2：真实 core + UI 层）"
TEST_TIMEOUT="${VERIFY_TEST_TIMEOUT:-300}"
cd "$REPO_ROOT" || exit 1

if [ ! -f "$REPO_ROOT/.dart_tool/package_config.json" ]; then
  echo "    没有 .dart_tool/package_config.json，依赖未解析"
  echo "    先跑：flutter pub get（本机代理会 502，需 --offline 或走镜像）"
  UNCOVERED+=("Flutter 测试（依赖未解析）")
else
  # note_ffi 是 cdylib，`cargo test` 不产出它，要单独 build。
  NATIVE=""
  for cand in "$REPO_ROOT/rust/target/debug/note_ffi.dll" "$REPO_ROOT/rust/target/debug/libnote_ffi.so"; do
    [ -f "$cand" ] && NATIVE="$cand" && break
  done
  if [ -z "$NATIVE" ]; then
    echo "    note_ffi 动态库不存在，尝试增量构建（L2 需要它才能连上真实 core）…"
    BUILT="$(cd "$REPO_ROOT/rust" && cargo build -p note_ffi 2>&1)"
    BRC=$?
    if [ "$BRC" -ne 0 ]; then
      printf '%s\n' "$BUILT" | tail -8
      echo "    构建失败：L2 将整体跳过（Rust 侧问题应已在上一步暴露）"
    fi
    for cand in "$REPO_ROOT/rust/target/debug/note_ffi.dll" "$REPO_ROOT/rust/target/debug/libnote_ffi.so"; do
      [ -f "$cand" ] && NATIVE="$cand" && break
    done
  fi

  OUT="$(timeout "$TEST_TIMEOUT" flutter test --no-pub 2>&1)"
  RC=$?
  printf '%s\n' "$OUT" | grep -E '^[0-9]{2}:[0-9]{2} ' | tail -6
  printf '%s\n' "$OUT" | grep -vE '^[0-9]{2}:[0-9]{2} ' | tail -6

  if [ "$RC" -eq 124 ]; then
    FAIL+=("Flutter 测试（${TEST_TIMEOUT}s 超时）")
  elif [ "$RC" -ne 0 ]; then
    FAIL+=("Flutter 测试")
  else
    # 取最后一行形如 "00:09 +8: All tests passed!" / "00:00 +0 ~2: All tests skipped."
    SUMMARY="$(printf '%s\n' "$OUT" | grep -E '^[0-9]{2}:[0-9]{2} ' | tail -1)"
    PASSED_N="$(printf '%s' "$SUMMARY" | sed -n 's/.*+\([0-9]\+\)\( ~[0-9]\+\)\?:.*/\1/p')"
    SKIP_N="$(printf '%s' "$SUMMARY" | sed -n 's/.* ~\([0-9]\+\):.*/\1/p')"
    PASSED_N="${PASSED_N:-0}"
    SKIP_N="${SKIP_N:-0}"
    if [ "$SKIP_N" -gt 0 ]; then
      # 有 skip 就说明 L2 没全跑，无论通过多少条都不算「覆盖」。
      UNCOVERED+=("Flutter 测试（${PASSED_N} 条通过、${SKIP_N} 条跳过，L2 未全跑）")
      if [ -z "$NATIVE" ]; then
        NOTES+=("L2 跳过是因为缺 note_ffi 动态库；先 cargo build -p note_ffi")
      fi
    else
      echo "    ${PASSED_N} 条通过，无跳过"
      PASS+=("Flutter 测试（${PASSED_N} 条）")
    fi
  fi
fi

fi

# ---------- 4. 出包 ABI 校验 ----------
# 目的：arm64 与 x86_64 各自都必须带 Rust 库；armeabi-v7a 必须不出现
# （cargokit 把 libnote_ffi.so 直接写进 jniLibs，flutter 的 --target-platform 管不到它）。
#
# 只认 tooling/build-apk.sh 的产物，**不回退到 dist/ 里的历史归档包**：
# 那些包是旧构建流程留下的，不含后续修复，拿它校验会得出「ABI 全对」的假绿，
# 而实际被测的代码早就换了（2026-11-28 的真实教训：dist/ 里躺着一个 11-25 的包）。
if [ "$RUN_APK" -eq 1 ]; then
heading "APK ABI 校验（只认 build 输出）"
APK="$REPO_ROOT/build/app/outputs/flutter-apk/app-debug.apk"
if [ ! -f "$APK" ]; then
  echo "    build/app/outputs/flutter-apk/app-debug.apk 不存在"
  echo "    先跑：bash tooling/build-apk.sh（本机 dl.google.com 不通时只能换机器出包）"
  UNCOVERED+=("APK ABI 校验（没有 build 产物）")
else
  REL="${APK#"$REPO_ROOT"/}"
  SIZE="$(stat -c %s "$APK" 2>/dev/null || echo '?')"
  MTIME="$(stat -c %y "$APK" 2>/dev/null | cut -d'.' -f1)"
  SHA="$(sha256sum "$APK" | cut -d' ' -f1)"
  echo "    文件：$REL"
  echo "    大小：$SIZE bytes"
  echo "    构建：$MTIME"
  echo "    sha256：$SHA"

  # 产物是否早于源码：只提示，不判失败。
  # 只看真正参与 APK 构建的 src（tests/ 改一百遍也不影响包内容）。
  # 判据是 mtime 而非内容，所以「改了又改回来」也会命中 —— 要下结论得看
  # `git diff`，别只看这里列出的文件名。
  NEWER="$(
    find "$REPO_ROOT/lib" -name '*.dart' -newer "$APK" 2>/dev/null
    find "$REPO_ROOT/rust" -path '*/src/*' -name '*.rs' -newer "$APK" 2>/dev/null
  )"
  NEWER="$(printf '%s\n' "$NEWER" | grep -v '^$' | head -5)"
  if [ -n "$NEWER" ]; then
    echo "    注意：以下 src 文件的 mtime 比这个包新（不代表内容变过），请用 git diff 确认 ——"
    printf '%s\n' "$NEWER" | sed 's/^/      /'
    NOTES+=("APK 早于部分 src 的 mtime；若要用它下结论，先 git diff 确认内容是否真变了")
  fi

  LIBS="$(unzip -l "$APK" 2>/dev/null | awk '/lib\/.*\.so$/ {print $4}')"
  BAD=""
  case "$LIBS" in
    *armeabi-v7a*) BAD="出现了 armeabi-v7a（该 ABI 没有 Rust 库，装上会崩）" ;;
  esac
  for abi in arm64-v8a x86_64; do
    case "$LIBS" in
      *"lib/$abi/libnote_ffi.so"*) ;;
      *) BAD="${BAD:+$BAD；}缺少 lib/$abi/libnote_ffi.so" ;;
    esac
  done
  if [ -z "$BAD" ]; then
    echo "    arm64-v8a / x86_64 均带 libnote_ffi.so，无 armeabi-v7a ✓"
    PASS+=("APK ABI 校验")
  else
    echo "    ✗ $BAD"
    FAIL+=("APK ABI 校验")
  fi
fi

fi

# L3（真机层）本脚本跑不了。分流判定它该跑时，必须记成「未覆盖」并指明去哪跑，
# 否则「这次改了 android/，verify.sh 全绿」就会变成一句很危险的结论。
if [ "$CHANGED" -eq 1 ] && [ "$RUN_L3" -eq 1 ]; then
  UNCOVERED+=("真机层 L3（改了 android / pubspec / FFI 绑定）→ bash tooling/g1.sh，需窗口")
fi

# ---------- 汇总 ----------
printf '\n\033[1m---- 汇总 ----\033[0m\n'
printf '  通过 %d 项：%s\n' "${#PASS[@]}" "${PASS[*]:-—}"
if [ "${#UNCOVERED[@]}" -gt 0 ]; then
  printf '  \033[33m未覆盖 %d 项：%s\033[0m\n' "${#UNCOVERED[@]}" "${UNCOVERED[*]}"
fi
if [ "${#NOTES[@]}" -gt 0 ]; then
  printf '  口径说明：\n'
  for n in "${NOTES[@]}"; do printf '    - %s\n' "$n"; done
fi
if [ "$CHANGED" -eq 1 ]; then
  printf '  本次分流：%s（只跑了改动涉及的层）\n' "$(
    s=""
    [ "$RUN_RUST" -eq 1 ] && s="$s L1"
    [ "$RUN_FLUTTER" -eq 1 ] && s="$s L2"
    [ "$RUN_APK" -eq 1 ] && s="$s 出包"
    printf '%s' "${s:- 无}"
  )"
  printf '  （分流是省时间，不是降标准；要一份完整结论就跑不带参数的全量）\n'
fi
printf '  （真机行为不在本脚本覆盖范围内：那 6 条在 tooling/g1.sh，需窗口）\n'

if [ "${#FAIL[@]}" -gt 0 ]; then
  printf '  \033[31m失败 %d 项：%s\033[0m\n' "${#FAIL[@]}" "${FAIL[*]}"
  exit 1
fi
if [ "${#UNCOVERED[@]}" -gt 0 ]; then
  printf '  \033[33m没有失败，但结论不完整 —— 上面 %d 项本机没验到\033[0m\n' "${#UNCOVERED[@]}"
  if [ "$ALLOW_PARTIAL" -eq 1 ]; then
    exit 0
  fi
  exit 2
fi
printf '  \033[32m全部通过\033[0m（本机可验的项已全部覆盖）\n'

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
# 每一项有四种结局，**必须分开**（这是本脚本存在的理由）：
#
#   通过 PASS      跑了，是好的
#   失败 FAIL      跑了，不好
#   未覆盖 GAP     该跑，本机跑不了（没产物 / 卡死 / 缺依赖）→ 退出码 2
#   未跑 SKIP      本次改动不涉及这一层，不适用 → 只打印，不影响退出码
#
# 退出码：
#   0  没有失败、没有未覆盖（可能仍有「未跑」项，此时文案会写明是哪几项）
#   1  有失败项
#   2  没有失败，但有未覆盖项 —— 本机结论不完整，需 CI 补
#
# 为什么是四态：这个项目最贵的错误是把「写了」当成「验了」，第二贵的是把
# 「没跑」当成「通过」。脚本如果只有成功/失败两态，「本机跑不了的检查」就会
# 被悄悄算成通过。2 是「我没验，别说我验了」的出口；SKIP 则保证**即使 exit 0，
# 汇总也必须列出哪些层这次根本没跑**，且不再出现笼统的「全部通过」。
#
# 2026-11-28 的真实教训（R06）：分流模式下改 rust/ 不会置 RUN_APK，ABI 校验
# 整块被跳过且不留任何痕迹，屏幕上是「全部通过」—— 于是有人可以据此写出
# 「ABI 已验」。所以现在：ABI 那一段无论跑没跑都必须表态，有 build 产物就顺手验。
#
# 四步：Rust 测试 / Flutter 静态检查 / Flutter 测试（L2）/ 出包 ABI 校验；
# 外加两步只在改动涉及 rust/ 或契约脚本时跑：
#   第 5 项 CLI / MCP 契约（真 exe、逐字节）
#   第 6 项 跨端覆盖（两个真进程，一个持旧基准 —— 压三方合并那条分支）
#
# 为什么契约要单列一项：05 落地表第 5/6 步的验收是「CLI 与 MCP 返回逐字节相同」，
# Rust 单元测试验不了这句话（它只看得到纯函数），只能真跑两个 exe 再 cmp。
# 为什么跨端覆盖要单列：并发演练里每个进程 open 完立刻写，`base` 都是新的，
# 合并分支走不到；「桌面端开着时敲 CLI」才是它的真实形状，只有真进程能压。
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
# 同一天晚些时候又发现：**dart analyze 也一样会挂住**（全量跑卡 12 分钟无输出，
# 只能手动 kill）。所以代跑也带自己的超时（VERIFY_DART_TIMEOUT，默认 180s），
# 两个都不返回就记「未覆盖」—— 本机这一层没有结论，CI 上有。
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
GAP=()   # 该跑却没跑成 → 退出码 2
SKIP=()  # 本次不适用 → 只打印，不清零也不判失败
NOTES=()

heading() {
  printf '\n\033[1m==> %s\033[0m\n' "$1"
}

# ---------- 0. 分流：这次到底该跑哪层 ----------
RUN_RUST=1
RUN_ANALYZE=1
RUN_FLUTTER=1
RUN_APK=1
RUN_CONTRACT=1
# L3 只有分流时才判得出来（要看改了哪些路径）；全量模式下它不参与，也就不该冒充「未覆盖」。
RUN_L3=0

if [ "$CHANGED" -eq 1 ]; then
  RUN_RUST=0
  RUN_ANALYZE=0
  RUN_FLUTTER=0
  RUN_APK=0
  RUN_CONTRACT=0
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
      rust/Cargo.toml | rust/Cargo.lock)
        # 改了 workspace 成员或依赖：核心与契约都要重跑（新 crate 会被漏掉）。
        RUN_RUST=1
        RUN_CONTRACT=1
        N_RUST=$((N_RUST + 1))
        ;;
      rust/core-note/*)
        RUN_RUST=1
        RUN_CONTRACT=1
        RUN_FLUTTER=1
        N_RUST=$((N_RUST + 1))
        ;;
      rust/note-cli/* | rust/note-mcp/*)
        RUN_RUST=1
        RUN_CONTRACT=1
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
      tooling/cli-contract.sh | tooling/mcp-contract.sh)
        # 契约脚本自己改了就必须跑一遍 —— 否则「改了验收、却没验」。
        RUN_CONTRACT=1
        OTHER=$((OTHER + 1))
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
        RUN_CONTRACT=1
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
    [ "$RUN_CONTRACT" -eq 1 ] && s="$s 契约+跨端"
    [ "$RUN_FLUTTER" -eq 1 ] && s="$s L2"
    [ "$RUN_L3" -eq 1 ] && s="$s L3(需真机)"
    # 有包就顺手验 ABI —— 这里得提前说出来，否则下面「决定：无」却跑了一段，看着像 bug。
    [ "$RUN_APK" -eq 0 ] && [ -f "$REPO_ROOT/build/app/outputs/flutter-apk/app-debug.apk" ] && s="$s ABI(顺手)"
    printf '%s' "${s:- 无}"
  )"
  # 注意别写成 [ -z "$RUN_RUST$RUN_FLUTTER$RUN_APK" ] —— 三个 0 拼起来是 "000"，非空。
  # 条件里多一条「build/ 里没有包」：有包就顺手验一次 ABI（几秒钟），
  # 别让「改文档 → 无需本机检查 → exit 0」把一次现成的证据也丢掉。
  if [ "$RUN_RUST" -eq 0 ] && [ "$RUN_FLUTTER" -eq 0 ] && [ "$RUN_APK" -eq 0 ] &&
    [ "$RUN_CONTRACT" -eq 0 ] &&
    [ ! -f "$REPO_ROOT/build/app/outputs/flutter-apk/app-debug.apk" ]; then
    printf '\n\033[1m==> 无需本机检查\033[0m\n'
    echo "  这次只动了脚本/文档，L1/L2/L3 都不会因为它改变。"
    echo "  build/ 里也没有包 —— 所以这次连 ABI 结论都没有（这不等于「ABI 是对的」）。"
    echo "  另：改了 tooling/ 里的脚本，理应跑一下它自己的自检（如 g1-selftest.sh）。"
    exit 0
  fi
fi

# ---------- 1. Rust core 测试 ----------
if [ "$RUN_RUST" -eq 1 ]; then
  heading "Rust 测试（core-note / FFI / CLI）"
  OUT="$(cd "$REPO_ROOT/rust" && cargo test --workspace --locked 2>&1)"
  RC=$?
  # 不要只 tail：实测 `--workspace` 跑了 108 条、4 个 target，而屏幕上只剩末尾
  # 几条 doctest，读的人会以为「一共就跑了 7 条」（R06 的真反馈）。
  # 先逐行打出每个 target 的 test result，再给合计。
  printf '%s\n' "$OUT" | grep -E '^test result:' | sed 's/^/    /'
  N_PASS="$(printf '%s\n' "$OUT" | sed -n 's/^test result: ok\. \([0-9][0-9]*\) passed.*/\1/p' | awk '{s+=$1} END {print s+0}')"
  N_TARGET="$(printf '%s\n' "$OUT" | grep -c '^test result:')"
  if [ "$RC" -eq 0 ]; then
    echo "    合计 ${N_PASS} 条通过（${N_TARGET} 个 target）"
    PASS+=("Rust 测试（${N_PASS} 条 / ${N_TARGET} 个 target）")
  else
    # 失败时才打尾部 —— 这时要的是错误上下文，不是计数。
    printf '%s\n' "$OUT" | tail -30
    # 另一个 cargo 进程占着 target 锁时，cargo 会一直等、最终被 timeout 杀掉，
    # 输出里全是 "Blocking waiting for file lock"，看着像代码红了。
    # 这跟「跳过 = 通过」是同一类错误的反面：**假红也会让人不信脚本**。
    # 所以既不算失败也不算通过，记 GAP（该验没验到 → exit 2），提示重跑。
    if printf '%s\n' "$OUT" | grep -q "Blocking waiting for file lock\|waiting for file lock on"; then
      echo "    ✗ 这不是代码失败：另一个 cargo 进程占着 target 锁，本次没跑起来"
      GAP+=("Rust 测试（target 锁被占，未得出结果）—— 等编译结束后重跑")
    else
      echo "    合计 ${N_PASS} 条通过（${N_TARGET} 个 target），失败信息见上方"
      FAIL+=("Rust 测试")
    fi
  fi
else
  heading "Rust 测试（本次改动不涉及 rust/，未跑）"
  SKIP+=("Rust 测试 L1（本次改动不涉及 rust/）")
fi

# ---------- 2. Flutter 静态检查 ----------
ANALYZE_TIMEOUT="${VERIFY_ANALYZE_TIMEOUT:-300}"
DART_TIMEOUT="${VERIFY_DART_TIMEOUT:-180}"
if [ "$RUN_ANALYZE" -eq 0 ]; then
  # 分流模式下没动 Dart：这一层不适用。记 SKIP 而不是 GAP —— 否则每次改 Rust
  # 都会多一条假缺口，久了就没人看这一栏了。但 SKIP 会进汇总，**不影响退出码**
  # 却会阻止「全部通过」这句话出现：分流本来就没跑全，凭什么说全过。
  heading "Flutter 静态检查（本次改动不涉及 Dart，未跑）"
  SKIP+=("Flutter analyze（本次改动不涉及 Dart）")
elif [ "$FAST" -eq 1 ]; then
  heading "Flutter 静态检查（--fast 跳过）"
  # 显式要的跳过算 SKIP 不算 GAP：否则 --fast 永远 exit 2，这个开关就没人用了。
  # 但汇总里必须照实写出「类型检查这次没做」，别让它悄悄变成「已通过」。
  SKIP+=("Flutter analyze（--fast 主动跳过；类型检查这次没做）")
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
    # 代跑也必须带超时：本机（Z: 网络盘）实测 dart analyze 同样会挂住 ——
    # 2026-11-28 全量跑卡了 12 分钟没有一行输出，只能手动 kill。
    # 「验证工具自己卡死」比「某条检查没跑」更糟：它连结论都产不出来。
    SUB="$(cd "$REPO_ROOT" && timeout -k 10 "$DART_TIMEOUT" dart analyze 2>&1)"
    SRC=$?
    printf '%s\n' "$SUB" | tail -8
    if [ "$SRC" -eq 124 ] || [ "$SRC" -eq 143 ]; then
      GAP+=("Flutter analyze（flutter 与 dart analyze 都没在限定时间内返回，本机无法做静态检查）")
    elif [ "$SRC" -eq 0 ]; then
      GAP+=("Flutter analyze（本机卡死，dart analyze 代跑通过）")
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
  GAP+=("Flutter 测试（依赖未解析）")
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
      GAP+=("Flutter 测试（${PASSED_N} 条通过、${SKIP_N} 条跳过，L2 未全跑）")
      if [ -z "$NATIVE" ]; then
        NOTES+=("L2 跳过是因为缺 note_ffi 动态库；先 cargo build -p note_ffi")
      fi
    else
      echo "    ${PASSED_N} 条通过，无跳过"
      PASS+=("Flutter 测试（${PASSED_N} 条）")
    fi
  fi
fi

else
  heading "Flutter 测试（本次改动不涉及 Dart，未跑）"
  SKIP+=("Flutter 测试 L2（本次改动不涉及 Dart）")
fi

# ---------- 4. 出包 ABI 校验 ----------
# 目的：arm64 与 x86_64 各自都必须带 Rust 库；armeabi-v7a 必须不出现
# （cargokit 把 libnote_ffi.so 直接写进 jniLibs，flutter 的 --target-platform 管不到它）。
#
# 取**最新**的包，不认它在哪个目录，认它比不比其他 src 新：
# 旧规则是「只认 build/ 输出，不回退 dist/」，理由是 dist/ 里躺过一个 11-25 的旧包，
# 拿它校验会得出「ABI 全对」的假绿（2026-11-28 教训）。但 12-11 换了出包流程之后，
# 这条规则反过来制造了同一类假绿：`tooling/build-android.sh` 在**本地副本**里构建
# （Gradle 在 UNC 路径上会失败），结束时还清掉 build/，于是仓库里的 build/ 永远停在
# 上一次旧流程的产物上（实测停在 12-05），而它照样被当成「本次产物」给了 PASS。
# 所以判据换成「比所有参与构建的 src 都新」—— 旧包不管放在哪个目录都不能拿来下结论。
pick_newest_apk() {
  local best="" best_t=0 f t
  for f in "$REPO_ROOT/build/app/outputs/flutter-apk/app-debug.apk" "$REPO_ROOT"/dist/*.apk; do
    [ -f "$f" ] || continue
    t=$(stat -c %Y "$f" 2>/dev/null || echo 0)
    if [ "$t" -gt "$best_t" ]; then
      best="$f"
      best_t="$t"
    fi
  done
  printf '%s' "$best"
}
APK="$(pick_newest_apk)"
DO_APK=0
APK_WHY=""
if [ "$RUN_APK" -eq 1 ]; then
  DO_APK=1
  APK_WHY="改动涉及打包路径"
elif [ -n "$APK" ]; then
  DO_APK=1
  APK_WHY="改动不涉及打包，但盘上有产物，顺手验"
fi

if [ "$DO_APK" -eq 1 ]; then
heading "APK ABI 校验（$APK_WHY；取最新产物，见本节注释）"
if [ -z "$APK" ]; then
  echo "    build/ 与 dist/ 里都没有 .apk"
  echo "    先跑：bash tooling/build-android.sh debug"
  GAP+=("APK ABI 校验（改了打包路径但没有产物）")
else
  REL="${APK#"$REPO_ROOT"/}"
  SIZE="$(stat -c %s "$APK" 2>/dev/null || echo '?')"
  MTIME="$(stat -c %y "$APK" 2>/dev/null | cut -d'.' -f1)"
  SHA="$(sha256sum "$APK" | cut -d' ' -f1)"
  echo "    文件：$REL"
  echo "    大小：$SIZE bytes"
  echo "    构建：$MTIME"
  echo "    sha256：$SHA"

  # 产物必须比所有参与构建的 src 新，否则它不是「这次代码的包」，任何结论都不成立。
  # 只看真正参与 APK 构建的 src（tests/ 改一百遍也不影响包内容）。
  # 判据是 mtime 而非内容，所以「改了又改回来」也会命中 —— 那种情况重新出一次包即可。
  NEWER="$(
    find "$REPO_ROOT/lib" -name '*.dart' -newer "$APK" 2>/dev/null
    find "$REPO_ROOT/rust" -path '*/src/*' -name '*.rs' -newer "$APK" 2>/dev/null
  )"
  NEWER="$(printf '%s\n' "$NEWER" | grep -v '^$' | head -5)"
  if [ -n "$NEWER" ]; then
    echo "    ✗ 这个包早于以下 src，不是当前代码的产物："
    printf '%s\n' "$NEWER" | sed 's/^/      /'
    echo "      → 重跑 bash tooling/build-android.sh debug 再下结论"
    GAP+=("APK ABI 校验（盘上的包早于当前 src，结论不成立）")
  else
    # ABI 期望不是写死的清单，而是「包里有的每个 ABI 都必须带 Rust 库」：
    # 出包允许裁到单 ABI（tooling/build-android.sh --abi），写死 arm64+x86_64 会把
    # 一个正确的单 ABI 包判成失败；而「有引擎没 Rust 库」的半残目录才是真问题。
    LIBS="$(unzip -l "$APK" 2>/dev/null | awk '/lib\/.*\.so$/ {print $4}')"
    ABIS="$(printf '%s\n' "$LIBS" | cut -d/ -f2 | sort -u | grep -v '^$')"
    BAD=""
    for abi in $ABIS; do
      case "$LIBS" in
        *"lib/$abi/libnote_ffi.so"*) ;;
        *) BAD="${BAD:+$BAD；}lib/$abi 有引擎但缺 libnote_ffi.so" ;;
      esac
    done
    case "$LIBS" in
      *armeabi-v7a*) BAD="${BAD:+$BAD；}出现了 armeabi-v7a（该 ABI 没有 Rust 库，装上会崩）" ;;
    esac
    if [ -z "$ABIS" ]; then
      BAD="包里一个 .so 都没有"
    fi
    echo "    包内 ABI：$(printf '%s' "$ABIS" | tr '\n' ' ')"
    if [ -z "$BAD" ]; then
      echo "    每个 ABI 都带 libnote_ffi.so，无 armeabi-v7a ✓"
      PASS+=("APK ABI 校验")
    else
      echo "    ✗ $BAD"
      FAIL+=("APK ABI 校验")
    fi
  fi
fi

else
  heading "APK ABI 校验（本次未跑）"
  echo "    build/ 与 dist/ 里都没有 .apk"
  echo "    → 这次没有「ABI 对不对」的结论，别把本轮当成 ABI 已验"
  SKIP+=("APK ABI 校验（没有产物，且改动不涉及打包）")
fi

# L3（真机层）本脚本跑不了。分流判定它该跑时，必须记成「未覆盖」并指明去哪跑，
# 否则「这次改了 android/，verify.sh 全绿」就会变成一句很危险的结论。
if [ "$CHANGED" -eq 1 ] && [ "$RUN_L3" -eq 1 ]; then
  GAP+=("真机层 L3（改了 android / pubspec / FFI 绑定）→ bash tooling/g1.sh，需窗口")
fi

# ---------- 5. CLI / MCP 契约（真 exe） ----------
# 这一层不能由 Rust 单元测试替代：`cmp` 要的是「两个进程的输出」，
# 单元测试只拿得到纯函数的返回值。
if [ "$RUN_CONTRACT" -eq 1 ]; then
  heading "CLI / MCP 契约（真 exe，逐字节比对）"
  for script in cli-contract.sh mcp-contract.sh; do
    OUT="$(cd "$REPO_ROOT" && bash "tooling/$script" --no-build 2>&1)"
    RC=$?
    N_OK="$(printf '%s\n' "$OUT" | sed -n 's/.*通过 \([0-9][0-9]*\)，失败 [0-9].*/\1/p' | tail -1)"
    N_BAD="$(printf '%s\n' "$OUT" | sed -n 's/.*通过 [0-9][0-9]*，失败 \([0-9][0-9]*\).*/\1/p' | tail -1)"
    case "$RC" in
      0)
        echo "    $script：${N_OK:-?} 条通过"
        PASS+=("$script（${N_OK:-?} 条）")
        ;;
      2)
        # 缺 python3 / 产物没构建 —— 与「跑了但红」必须分开，否则会去查不存在的 bug。
        echo "    $script：环境不满足，未得出结果"
        GAP+=("$script（环境不满足，见 tooling/$script 的退出码 2）")
        ;;
      *)
        printf '%s\n' "$OUT" | grep '✗' | head -10 | sed 's/^/    /'
        echo "    $script：${N_BAD:-?} 条失败"
        FAIL+=("$script（${N_BAD:-?} 条失败）")
        ;;
    esac
  done
else
  heading "CLI / MCP 契约（本次改动不涉及 rust/ 或契约脚本，未跑）"
  SKIP+=("CLI / MCP 契约（本次改动不涉及）")
fi

# ---------- 6. 跨端覆盖（两个真进程，一个持旧基准） ----------
# 第 5 项验的是「两个 exe 的输出逐字节相同」，这一项验的是「两个进程写同一份文件」。
# 分工不能混：并发演练（concurrency-drill）让 N 个进程同时写，但每个进程 open 完
# 立刻写、`base` 都是新的，**三方合并那条分支根本走不到**；这里让一个进程先 open、
# 隔一段时间再写，中间由另一个进程写入 —— 那才是「桌面端开着时敲 CLI」的真实形状。
#
# 与第 5 项同条件跑（都是 rust/ 或契约脚本的改动才会碰坏它）。
if [ "$RUN_CONTRACT" -eq 1 ]; then
  heading "跨端覆盖（长驻写者持旧基准 vs CLI 运行中写入）"
  OUT="$(cd "$REPO_ROOT" && bash tooling/cross-host-drill.sh --no-build 2>&1)"
  RC=$?
  N_OK="$(printf '%s\n' "$OUT" | sed -n 's/^结果：\([0-9][0-9]*\) 过 .*/\1/p' | tail -1)"
  N_BAD="$(printf '%s\n' "$OUT" | sed -n 's/^结果：[0-9][0-9]* 过 \/ \([0-9][0-9]*\) 败.*/\1/p' | tail -1)"
  case "$RC" in
    0)
      echo "    跨端覆盖：${N_OK:-?} 条通过（含「合并路径真的被走到」的效力判据）"
      PASS+=("跨端覆盖（${N_OK:-?} 条）")
      ;;
    2)
      echo "    跨端覆盖：环境不满足（缺 note-cli 或 examples/hold-write），未得出结果"
      GAP+=("跨端覆盖（产物缺失，先跑一次 cargo test --workspace 或加 --no-build 之外的默认那条）")
      ;;
    *)
      printf '%s\n' "$OUT" | grep '✘' | head -10 | sed 's/^/    /'
      echo "    跨端覆盖：${N_BAD:-?} 条失败"
      FAIL+=("跨端覆盖（${N_BAD:-?} 条失败）")
      ;;
  esac
else
  heading "跨端覆盖（本次改动不涉及 rust/ 或契约脚本，未跑）"
  SKIP+=("跨端覆盖（本次改动不涉及）")
fi

# ---------- 汇总 ----------
# 三条硬规矩：
#   1. 「未跑」必须永远打印（哪怕退出码 0）—— 它和「通过」是两件事
#   2. 只有一项未跑项都没有时，才允许出现「全部通过」四个字
#   3. 未覆盖项逐条列出，不挤成一行
printf '\n\033[1m---- 汇总 ----\033[0m\n'
printf '  通过 %d 项：%s\n' "${#PASS[@]}" "${PASS[*]:-—}"
if [ "${#SKIP[@]}" -gt 0 ]; then
  printf '  \033[36m未跑 %d 项（本次不涉及 / 主动跳过，**不等于通过**）：\033[0m\n' "${#SKIP[@]}"
  for s in "${SKIP[@]}"; do printf '    - %s\n' "$s"; done
fi
if [ "${#GAP[@]}" -gt 0 ]; then
  printf '  \033[33m未覆盖 %d 项（该验的本机没验到）：\033[0m\n' "${#GAP[@]}"
  for g in "${GAP[@]}"; do printf '    - %s\n' "$g"; done
fi
if [ "${#NOTES[@]}" -gt 0 ]; then
  printf '  口径说明：\n'
  for n in "${NOTES[@]}"; do printf '    - %s\n' "$n"; done
fi
if [ "$CHANGED" -eq 1 ]; then
  printf '  本次分流：%s（只跑了改动涉及的层）\n' "$(
    s=""
    [ "$RUN_RUST" -eq 1 ] && s="$s L1"
    [ "$RUN_CONTRACT" -eq 1 ] && s="$s 契约+跨端"
    [ "$RUN_FLUTTER" -eq 1 ] && s="$s L2"
    if [ "$RUN_APK" -eq 1 ]; then s="$s 出包"; elif [ "$DO_APK" -eq 1 ]; then s="$s ABI(顺手)"; fi
    printf '%s' "${s:- 无}"
  )"
  printf '  （分流是省时间，不是降标准；要一份完整结论就跑不带参数的全量）\n'
fi
printf '  （真机行为不在本脚本覆盖范围内：那 6 条在 tooling/g1.sh，需窗口）\n'

if [ "${#FAIL[@]}" -gt 0 ]; then
  printf '  \033[31m失败 %d 项：\033[0m\n' "${#FAIL[@]}"
  for f in "${FAIL[@]}"; do printf '    - %s\n' "$f"; done
  exit 1
fi
if [ "${#GAP[@]}" -gt 0 ]; then
  printf '  \033[33m没有失败，但结论不完整 —— 上面 %d 项本机没验到\033[0m\n' "${#GAP[@]}"
  if [ "$ALLOW_PARTIAL" -eq 1 ]; then
    printf '  （--allow-partial：强行返回 0；这份结论仍然不覆盖上面那些项）\n'
    exit 0
  fi
  exit 2
fi
# 走到这里没有失败、没有未覆盖。但如果还有「未跑」项，就不能说「全部通过」——
# 那句话会被引用成「ABI 验过了」「analyze 过了」，而实际只是这次没轮到它。
if [ "${#SKIP[@]}" -gt 0 ]; then
  printf '  \033[32m实跑 %d 项全部通过\033[0m；另有 %d 项本次未跑（见上，不构成本轮结论）\n' "${#PASS[@]}" "${#SKIP[@]}"
else
  printf '  \033[32m全部通过\033[0m（本机可验的项已全部覆盖）\n'
fi

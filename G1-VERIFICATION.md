# G1 真机验证 · 派工单

> **2026-12-14 注（D124）**：`desktop/`（Tauri 独立壳）已删除 —— **桌面端 ≡ 插件端**，
> 界面只有一份 `rust/note-plugin/webui/index.html`（宿主 webview 里跑，独立窗口三栏 / 底部面板单栏）。
> 本文以下记录的是当时的形态；凡提到 `desktop/ui/index.html` 或 `landc-note-desktop.exe` 的地方，
> 现在分别对应那份 webui 与「XiAnHost + 内嵌 note」的 ②形态产物。

> **读者**：另一台机器上的 agent。这份文档是你的任务书、验收标准和通信协议，读完即可开工。
>
> **署名约定**：本文作者称「甲方」（原开发环境上的 agent，负责 core 与三端代码）；你称「乙方」。
>
> 基线分支：`feat/rust-core`　｜　文档版本：v2（2026-12-01，新增第 12 节 R07 派工）

---

## 0. 一句话

移动端的**代码和出包都通了，但一次都没在真实设备上跑过**。请你在有真机的环境里把它跑起来，按第 6 节的用例逐条点验，按第 7 节交证据，按第 8 节的协议回报。**判据不是「没崩」，而是「UI 显示的规则确实来自 Rust core」。**

---

## 1. 为什么需要你

原开发环境是一台 Proxmox VE 上的 Windows 虚拟机（Xeon E5-2630L v3 @1.8GHz + KVM 嵌套虚拟化）。在这台机器上试过 Android 模拟器，结论是**算力不够，不是配置问题**：

- `dex2oat` 首次启动编译速度 100–300 ms/方法（正常机器是几十微秒）
- `apexd` → `zygote` → `system_server` 链路能推进，`pm list packages` 一度可用（247 个包），但 `sys.boot_completed` 跑了 **1.5 小时从未置位**
- watchdog 反复把超时的 `system_server` 杀掉，永远停在半启动状态

所以移动端这一列在验证矩阵里全是 🟡（**代码接通、`flutter analyze` 0 error、APK 能出包，但没有任何一次真实点击**）。按项目自己的规矩，🟡 不能算通过。

**G1 是当前唯一阻塞「Rust core 改造完成」的事。** 你把它关掉，这次改造就收尾了。

---

## 2. 你在验什么：三条硬判据

不要用「能打开、没闪退」当通过标准。必须同时成立这三条：

### J1 · 启动链路成立
APK 装上、冷启动后：Rust 动态库加载成功 → flutter_rust_bridge 初始化成功 → core 在应用私有目录建出数据文件。

### J2 · 领域规则确实来自 Rust core（**最重要**）
不是「功能看起来对」，而是**有证据表明 Dart 侧没有第二份实现**。最强证据有两个形态：

- **形态 A**：让 UI 显示 core 的原文错误。core 的错误文案是硬编码的中文字符串，Dart 若自己实现规则，措辞几乎不可能逐字一致：
  - 文件夹超层 → `参数错误：已达到最大层级限制（3层）`
  - 任务超层 → `参数错误：已达到最大层级限制（4层）`
  - （注意两个数字不同，这是 core 里 `MAX_FOLDER_DEPTH` 与 `MAX_TASK_DEPTH + 1` 的差别，别以为是笔误）
- **形态 B**：手机 UI 里操作产生的数据，被**另一个进程**（CLI，直接 `use core_note`，完全不经过 Flutter）原样读出。

### J3 · 双向互操作
手机写的数据 CLI 能读；CLI 写的数据推回手机后 App 能显示。

> **三条中任意一条不成立，G1 判定不通过。** 前两条都成立但第三条失败，仍然是架构没验证成功——因为「三端共用一份 core」正是这次改造的全部意义。

---

## 3. 我需要什么（你最后要交回来的东西）

按重要性排序。没有这些我无法关掉 G1。

| # | 交付物 | 为什么必须有 |
|---|---|---|
| 1 | 构建所用的 commit SHA（40 位） | 我要确认验的是哪份代码。你验的和我推的不是同一个 commit，结论无效 |
| 2 | APK 的 sha256 + 内部 `.so` 清单 | 证明装的就是你构建的那个包，且两个 ABI 都带 Rust 库 |
| 3 | 真机指纹（型号/Android 版本/ABI/serial/`ro.build.fingerprint`/`ro.kernel.qemu`） | 证明是**真机**不是模拟器。`ro.kernel.qemu` 必须为空或 `0` |
| 4 | 每个用例的 PASS / FAIL + 证据文件 | 逐条可核对，不接受「整体正常」 |
| 5 | **4 份 JSON 快照**：初始 / 手机写入后 / CLI 写入后 / 推回手机后 | J2 形态 B 与 J3 的唯一硬证据 |
| 6 | 完整 logcat（冷启动那一段） | 判断 so 加载与 FFI 初始化 |
| 7 | 超层拒绝时 UI 上的文案（截图或可复制文本） | J2 形态 A 的唯一硬证据 |
| 8 | 环境版本：flutter / dart / rustc / NDK / 设备型号 | 出问题时我要能复现 |
| 9 | **明确列出你没能验证的项及原因** | 我要知道覆盖边界。写「未验证」不会被扣分，编造会被判失败 |

**我不需要**：桌面端点验（已做过）、重新跑 Rust 单测的逐步输出（CI 会跑）、代码风格意见、G4–G8 的改进建议。

---

## 4. 环境要求

### 必需
| 项 | 要求 |
|---|---|
| 手机 | **真机**，`arm64-v8a`，Android 8.0+，开启 USB 调试。这是**唯一硬判据来源** |
| 主机 | Windows / macOS / Linux 皆可；**必须把仓库放在本地盘**（不要放 OneDrive、iCloud、SMB 网络盘） |
| Flutter | stable，建议 3.50.x（CI 用 3.50.1） |
| Rust | stable，需 `aarch64-linux-android` 目标 |
| Android | SDK + NDK（版本用 `flutter.ndkVersion`，不要手改）、`adb`、JDK 17 |
| 磁盘 | 构建峰值约 4 GB；APK 约 128 MB |

### 可选
一台能跑起来的 **x86_64 模拟器**，可以顺带验第二个 ABI。但**模拟器结论不能替代真机**，只作加分项。

### 网络
若 `pub get` / `cargo` 慢，按仓库根目录 `MIRROR_CONFIG.md` 设国内镜像（`PUB_HOSTED_URL` / `FLUTTER_STORAGE_BASE_URL`）。

---

## 5. 拉代码与构建

### 5.1 取代码

**两个仓，必须并排。** `rust/core-note` 用 `path = "../../../LandcClientFrame/rust/kit-*"`
吃兄弟仓，只 clone 一个仓连 `cargo metadata` 都过不去：

```
error: failed to load manifest for workspace member `...\LandcNote\rust\core-note`
Caused by: failed to load manifest for dependency `kit-err`
Caused by: failed to read `...\LandcClientFrame\rust\kit-err\Cargo.toml`
Caused by: 系统找不到指定的路径。 (os error 3)
```

**看到这段就说明是漏了第二个 clone，不是代码坏了。**

```bash
git clone git@github.com:LandcLi/LandcNote.git
git clone git@github.com:LandcLi/LandcClientFrame.git    # 目录名必须正好是这个，别改名
cd LandcNote
git checkout feat/rust-core
git rev-parse HEAD          # ★ 记下这个 SHA，后面所有证据都要带上它
```

两个仓都是**公开**的（匿名 `https://github.com/LandcLi/<仓>` 返回 200），所以没有配 SSH key
就用 https 地址 clone，两个都能直接拿到；有 key 就用上面的 SSH 写法。

### 5.2 先确认 core 自身是好的（30 秒）

```bash
cd rust
cargo test --workspace --locked
cd ..
```

**判据是 `0 failed`，不是总条数。** 总条数随提交增长，看到比下面这个数大是**正常**的，别当成「不符」：

> 2026-12-10 在 `feat/rust-core` 的 `c7090bf` 上实测 **186 passed / 0 failed**（16 个套件）：
> core-note 140（单测 74 + constraints 8 + go_ticket 8 + owner 8 + persist_generic 6 +
> public_api 3 + ticket 33）、note-plugin 11（note-mcp / note-cli 已删，D143）、note-ffi 7、doctest 1。
>
> （此前这里写「62 项（core-note 53 + FFI 7 + CLI 1 + doctest 1）」—— 那个数早就过期了，
> 而且漏了 mcp/plugin 两个套件。**别再把会变的数字写成判据**。）

这一步出现任何 `failed`（不是条数不符）才是环境或代码的问题，**不要继续往下做**，
直接按第 8 节报告。

### 5.3 构建 APK

```bash
rustup target add aarch64-linux-android x86_64-linux-android
flutter pub get
flutter build apk --debug
```

产物：`build/app/outputs/flutter-apk/app-debug.apk`（约 128 MB，fat 包）。

**只要 arm64 单 ABI 时**（包会小很多，装机更快）：

```bash
# Git Bash / Linux / macOS
ORG_GRADLE_PROJECT_landcnoteAbis=arm64-v8a \
  flutter build apk --debug --target-platform android-arm64
```

> ⚠️ `landcnoteAbis` 必须和 `--target-platform` **一致**。原因是 Rust 的 `libnote_ffi.so` 由 cargokit 直接写进 `jniLibs`，`--target-platform` 管不到它——两者不一致会得到「引擎有、Rust 库没有」的半残目录。这个坑已经吃过一次（G2）。

### 5.4 校验 ABI（必做，别跳）

```bash
unzip -l build/app/outputs/flutter-apk/app-debug.apk | grep 'lib/.*\.so'
```

**期望**：
- 有 `lib/arm64-v8a/libnote_ffi.so` 和 `lib/x86_64/libnote_ffi.so`
- **没有** `lib/armeabi-v7a/` 任何内容（该 ABI 刻意不支持，装了必崩）

把完整输出存到 `evidence/apk-so-list.txt`。

### 5.5 构建 CLI（交叉验证要用）

```bash
cd rust && cargo build --release -p core-note --example note-ctl
# 产物：rust/target/release/examples/note-ctl（Windows 是 note-ctl.exe）
```

### 5.6 关于仓库自带的构建脚本——**在你这台机器上不要用**

`tooling/build-android.sh` 是专门为「源码在 SMB 网络盘、构建必须在本地盘」这个畸形环境写的，里面全是 `robocopy` / `cygpath` / `MSYS_NO_PATHCONV` 的绕坑逻辑。你的环境正常，直接用 `flutter build apk` 即可。误用该脚本反而会因为它硬编码 `C:/dev/landcnote` 而失败。

同理，`tooling/verify.sh` 里也有 `/z/software/...` 的硬编码路径，在你的机器上会跳过工具链注入，属于正常现象，不是 bug。

> 唯一值得你知道的坑：**在 Windows 的 Git Bash 里跑 `adb push <本地文件> /data/local/tmp/xxx`，路径会被 MSYS 改写成 `C:/Program Files/Git/data/local/tmp/xxx`**，导致 push 失败。凡是有 `/data/local/tmp/...` 这类设备端绝对路径的命令，前面加 `MSYS_NO_PATHCONV=1`。

---

## 6. 测试用例

图例：**级别** — 🔴 硬判据（不过则 G1 不过）｜🟡 常规（应过，失败要报告）｜⚪ 可选（加分/没条件可标 NOT_RUN）

前置：V01 之前先 `adb logcat -c` 清一次日志。

### A · 启动链路

| ID | 级别 | 操作 | 期望 | 证据文件 |
|---|---|---|---|---|
| **V01** | 🔴 | `adb install -r build/app/outputs/flutter-apk/app-debug.apk` | 输出 `Success`；`adb shell pm list packages \| grep landcnote` 出现 `package:forever.landc.landcnote` | `evidence/V01-install.txt` |
| **V02** | 🔴 | `adb shell am start -n forever.landc.landcnote/.MainActivity`，等 30 秒 | 出现首屏。**logcat 中不得出现**：`UnsatisfiedLinkError`、`Failed to load native library`、`cannot locate symbol`、Rust panic、`frb` 相关异常 | `evidence/V02-logcat-boot.txt` |
| **V03** | 🔴 | `adb shell run-as forever.landc.landcnote ls -l files/` | 存在 `landc_note.json`（core 在应用私有目录建的库） | `evidence/V03-files.txt` + `json/00-before.json` |

> V02 的判据只看「有没有加载失败」，不看启动快慢。首屏超过 30 秒但最终出来了，记 PASS 并在备注里写实际耗时。
>
> V03 的路径来源：`lib/core/di/injection.dart` 用的是 `getApplicationSupportDirectory()`，在 Android 上映射到
> `/data/data/forever.landc.landcnote/files/`。若 `files/` 下没看到，用
> `adb shell run-as forever.landc.landcnote find . -name landc_note.json` 定位后按实际路径调整后续命令。

### B · 笔记域

| ID | 级别 | 操作 | 期望 | 证据文件 |
|---|---|---|---|---|
| **V04** | 🟡 | 新建笔记本 → 新建笔记 → 正文输入三行文字 | 笔记标题**自动取正文首行**（core 的自动标题规则）。正文显示完整，无吞字 | `evidence/V04.png` 可选 + `json/after-V04.json` |
| **V05** | 🟡 | 笔记本内建文件夹，逐层嵌套至第 3 层，再尝试建**第 4 层** | **被拒绝**，UI 显示 core 原文：`参数错误：已达到最大层级限制（3层）`。前 3 层必须能建成 | `evidence/V05-reject.txt`（文案）+ `V05.png` |
| **V06** | 🟡 | 收藏一篇笔记 → 查看「最近文档」 | 收藏状态生效；最近文档列表出现该笔记 | `json/after-V06.json` |
| **V07** | 🟡 | 搜索框输入一个只出现在某篇正文里的词 | 命中该笔记，并显示命中上下文片段（snippet） | `evidence/V07.txt` |

### C · 任务域

| ID | 级别 | 操作 | 期望 | 证据文件 |
|---|---|---|---|---|
| **V08** | 🟡 | 新建清单 → 新建任务 → 给它加子任务 | 清单、任务、子任务都能建立；任务树正确显示层级 | `json/after-V08.json` |
| **V09** | 🔴 | 在**第 3 层任务**下再加一层子任务（即创建第 4 层） | **被拒绝**，UI 显示 core 原文：`参数错误：已达到最大层级限制（4层）` | `evidence/V09-reject.txt` + `V09.png` |
| **V10** | 🔴 | 勾选某子任务为完成 → 再取消勾选 | 完成时：祖先链按 core 规则联动。**取消时：父任务被一并拉回未完成**（`completed_at` 清空） | `json/after-V10-done.json`、`json/after-V10-undone.json` |
| **V11** | 🟡 | 删除整个清单（确认对话框） | 该清单下所有任务**连同子任务级联消失** | `json/after-V11.json` |
| **V12** | ⚪ | 优先级：分别设 低/中/高，观察显示。再手工把 JSON 中某任务 `priority` 改成 `Urgent` 字符串，重进 App | 低/中/高正常显示。**`Urgent` 应显示为「高」**（core 5 档 → Dart 4 档的映射规则：`medium↔Normal`，`Urgent` 读出并入 `high`） | `evidence/V12.txt` |
| **V13** | 🟡 | 给任务设一个过去的截止时间 | 显示截止时间并**标红（逾期）**；时间按东八区格式 | `evidence/V13.png` |

### D · 持久化与迁移

| ID | 级别 | 操作 | 期望 | 证据文件 |
|---|---|---|---|---|
| **V14** | 🔴 | `adb shell am force-stop forever.landc.landcnote`，再重新启动 | 之前建的笔记、清单、任务**全部还在**（证明落盘，不是内存态） | `json/after-V14.json` |
| **V15** | ⚪ | 造一份 schema v1 的 JSON（把 `schema_version` 改成 `1`、去掉 v2 新增字段），推到设备上替代原文件，重启 App | 能启动，数据迁移到 v2 且原有内容不丢。若你无法确定 v1 结构，标 NOT_RUN 并说明 | `json/v1-input.json`、`json/v2-output.json` |

### E · 架构判据（**最重要的两条**）

| ID | 级别 | 操作 | 期望 | 证据文件 |
|---|---|---|---|---|
| **V16** | 🔴 | 把手机上的库拉下来，用 **CLI** 读它 | CLI 能原样读出手机上建的清单/任务/笔记。**CLI 是完全不经过 Flutter 的另一进程，直接 `use core_note`** | `json/16-phone-written.json` + `evidence/V16-cli.txt` |
| **V17** | 🔴 | 用 CLI 往这份 JSON 里加一条任务 → 推回手机 → 重启 App | App 界面上出现这条「来自 CLI 的任务」 | `json/17-cli-written.json`、`json/18-pushed-back.json` + `V17.png` |

#### V16 / V17 的精确命令

```bash
PKG=forever.landc.landcnote

# ---- V16：手机 → CLI ----
# exec-out 比 shell 干净：不做 CRLF 转换，拿到的就是原始字节
adb exec-out run-as $PKG cat files/landc_note.json > json/16-phone-written.json

# CLI 读它（CLI 只认路径，文件在本地即可）
./rust/target/release/examples/note-ctl --db json/16-phone-written.json lists   | tee evidence/V16-lists.txt
./rust/target/release/examples/note-ctl --db json/16-phone-written.json tasks   | tee evidence/V16-tasks.txt

# ---- V17：CLI → 手机 ----
cp json/16-phone-written.json json/17-cli-written.json
./rust/target/release/examples/note-ctl --db json/17-cli-written.json task "来自 CLI 的任务" | tee evidence/V17-cliwrite.txt

# 推回去（Git Bash 上必须加 MSYS_NO_PATHCONV=1，否则设备路径会被改写）
MSYS_NO_PATHCONV=1 adb push json/17-cli-written.json /data/local/tmp/phone.json
MSYS_NO_PATHCONV=1 adb shell run-as $PKG cp /data/local/tmp/phone.json files/landc_note.json

# 重启 App（必须先 force-stop，core 只在启动时 open 数据文件）
adb shell am force-stop $PKG
adb shell am start -n $PKG/.MainActivity
# 界面上应出现「来自 CLI 的任务」→ 截图存 evidence/V17.png
# 再拉一次确认设备侧已是合并后的版本
adb exec-out run-as $PKG cat files/landc_note.json > json/18-pushed-back.json
```

> **V16/V17 才是「一套 core 三端共用」成立与否的判据。** V01–V15 只证明「App 能用」；只有 V16/V17 能证明「App 用的是那份 core」。请优先保证这两条有干净证据。

---

## 7. 证据规范

### 7.1 目录结构

所有产出放在 **`g1-runs/R<NN>/`**（NN 两位轮次号，第一轮是 `R01`）：

```
g1-runs/R01/
  state.yaml               ← 状态机，见 8.2
  RESULT.md                ← 人读的总结（按 _TEMPLATE.md 填）
  result.yaml              ← 机器读的结果（我要用它判定，格式必须严格）
  device.txt               ← 真机指纹
  env.txt                  ← 工具链版本
  apk.txt                  ← APK 的 sha256 + so 清单
  evidence/                ← 每用例一个文件，命名 V<ID>-<描述>.txt|png
  json/                    ← JSON 快照
```

### 7.2 `device.txt` 必须包含（证明是真机）

```bash
adb devices -l                                    > device.txt
adb shell getprop ro.product.model               >> device.txt
adb shell getprop ro.product.manufacturer        >> device.txt
adb shell getprop ro.build.version.release       >> device.txt
adb shell getprop ro.product.cpu.abi             >> device.txt
adb shell getprop ro.serialno                    >> device.txt
adb shell getprop ro.build.fingerprint           >> device.txt
adb shell getprop ro.kernel.qemu                 >> device.txt   # ★ 必须为空或 0，否则是模拟器
```

### 7.3 `result.yaml` 格式（严格照抄结构，字段名不要改）

```yaml
round: R01
commit: "<40 位 SHA>"
apk_sha256: "<64 位>"
built_at: "2026-11-27T10:00:00+08:00"
device:
  model: "Pixel 7"
  android: "14"
  abi: "arm64-v8a"
  serial: "XXXX"
  fingerprint: "google/panther/..."
  is_emulator: false
env:
  flutter: "3.50.1"
  dart: "3.x.x"
  rustc: "1.8x.x"
  ndk: "26.x"
cases:
  V01: { status: PASS, evidence: "evidence/V01-install.txt", note: "" }
  V02: { status: PASS, evidence: "evidence/V02-logcat-boot.txt", note: "首屏 8 秒" }
  # ... V03 ~ V17 逐条写全，一条都不能省
summary:
  pass: 15
  fail: 1
  not_run: 1
  blocked: 0
self_verdict: G1_PASS        # G1_PASS 或 G1_FAIL（你的自评，最终裁决权在甲方）
```

`status` 只能是四个值：`PASS` / `FAIL` / `NOT_RUN` / `BLOCKED`

- `FAIL` 必须在 `note` 里写「期望 vs 实际」
- `NOT_RUN` 必须写原因（没设备、没条件、依赖项失败…）
- **不允许留空、不允许写「应该没问题」**

### 7.4 证据质量要求

- **文本优先**。logcat、CLI 输出、getprop 都是纯文本，最能核验，优先于截图。
- 截图不是唯一证据。**只有截图没有对应 JSON/日志的用例，我会要求补证据。**
- 截图总量控制在 12 张以内，单个文件小于 1 MB。仓库不收大文件。
- 不要提交 APK 进 git（`*.apk` 已在 `.gitignore`，提交会被忽略，白费力气）。我要的是 `apk.txt` 里的 sha256。

---

## 8. 交互协议（甲乙双方，只通过 git 通信）

我们之间没有即时通信渠道，**git 就是唯一的消息总线**。请严格按下面执行，否则我会读不懂你的状态。

### 8.1 分支模型

| 分支 | 谁能写 | 用途 |
|---|---|---|
| `feat/rust-core` | **只有甲方** | 代码基线。乙方只读，不许 push |
| `test/g1-device` | **只有乙方** | 测试产出。甲方只在这里写 `VERDICT.md` |

```bash
git checkout feat/rust-core && git pull
git checkout -b test/g1-device        # 首次创建；后续轮次直接切换
```

### 8.2 允许写入的范围（硬约束）

✅ **只允许**写 `g1-runs/**`

❌ **禁止**修改：`lib/`、`rust/`、`android/`、`tooling/`、`test/`、根目录任何 `.md`（含本文档 `G1-VERIFICATION.md`）

理由：如果你改了代码，你验的就不是我要发布的那个版本了。**发现 bug 请报告，不要顺手修**。修复由我在基线分支做，你再拉新一轮。

### 8.3 状态机：`g1-runs/R<NN>/state.yaml`

这个文件我一眼就能看出你到哪了。只能取四个值：

```yaml
state: RUNNING      # WAITING_FOR_TASK | RUNNING | BLOCKED | DONE
updated: "2026-11-27T12:00:00+08:00"
progress: "已完成 V01-V11，正在做 V16"
```

| 状态 | 含义 | 我收到后的动作 |
|---|---|---|
| `RUNNING` | 正在做，不需要我 | 不打扰你 |
| `BLOCKED` | 卡住了，等我回答 | 我去读 `QUESTION.md` 并回 `ANSWER.md` |
| `DONE` | 本轮做完，请裁决 | 我读 `result.yaml`，写 `VERDICT.md` |

### 8.4 轮次与裁决

- 第一轮 `R01`，全量跑。
- 我裁决后写在 `g1-runs/R01/VERDICT.md`，内容两种：
  - **`ACCEPTED`** → G1 关闭，你收工，不再需要动
  - **`REWORK`** → 里面会列具体缺口（编号 `Q1`、`Q2`…，每条指明哪个用例、缺什么证据、要补什么操作）
- 收到 `REWORK` 后你在 **`R02`** 里做**增量重跑**（只跑失败项 + 相关回归），不要覆盖 `R01`。历史轮次保留，这是我判断「是否真的修好了」的依据。

### 8.5 提问通道

卡住时**不要猜、不要跳过**：

1. 写 `g1-runs/R<NN>/QUESTION.md`，说清：卡在哪一步、报错原文、你已经试过什么、有哪几个可选方向
2. `state.yaml` 改成 `BLOCKED`
3. push，然后**停手**
4. 我在同目录写 `ANSWER.md` 并 push
5. 你拉取后继续，把 `state.yaml` 改回 `RUNNING`

### 8.6 提交信息契约

只为让我能用一条 `git log` 判断有没有新内容，请严格遵守前缀：

| 场景 | 格式 |
|---|---|
| 乙方交结果 | `test(g1): R01 <摘要>`（例：`test(g1): R01 Pixel7 通过 15/17，V09 失败`） |
| 乙方提问 | `question(g1): R01 <问题摘要>` |
| 甲方裁决 | `verdict(g1): R01 ACCEPTED` 或 `verdict(g1): R01 REWORK` |
| 甲方回答 | `answer(g1): R01` |

### 8.7 push 之后

```bash
git add g1-runs/R01
git commit -m "test(g1): R01 <摘要>"
git push -u origin test/g1-device
```

**push 完就停手**，不要再自己往下做，也不要在没有 `VERDICT.md` 的情况下开始 R02。

### 8.8 你绝不能做的事

- ❌ 自行宣布 G1 通过（自评写 `G1_PASS` 只是建议，裁决权在甲方）
- ❌ 修改基线分支或往 `feat/rust-core` push
- ❌ 在一个轮次目录里覆盖上一轮的结果
- ❌ 用模拟器结论顶替真机
- ❌ 把「没报错」写成 PASS。PASS 必须有第 6 节对应的期望被**观察到**
- ❌ 编造或推测证据。写 `NOT_RUN` + 原因，比编一条好看，我也不会因此判失败

---

## 9. 不要做的事（避免白费功夫）

| ❌ | 为什么 |
|---|---|
| 用 `tooling/build-android.sh` 构建 | 那是给 SMB 网络盘环境的绕坑脚本，硬编码 `C:/dev/landcnote`，你的机器上会失败 |
| 重新生成 frb 绑定 | `lib/src/rust/` 已入库，除非你改了 `rust/src/api/` |
| 重新走桌面端（Tauri）点验 | 已做过，见 `HANDOVER.md` 第 3 节 |
| 跑 `flutter analyze` 修 warning | 不是本次任务，且既有 info 级提示是有意保留的 |
| 提交 APK / 大量截图 | `*.apk` 已被 gitignore；仓库不收大文件 |
| 修 bug | 只报告。改了我验的就不是发布版本了 |

---

## 10. 常见失败及含义（省你排查时间）

| 现象 | 大概率原因 | 你需要做的 |
|---|---|---|
| `UnsatisfiedLinkError` / `Failed to load native library` | Rust 目标没编进 APK | 回 5.4 校验 `.so` 是否齐全；确认 `rustup target add aarch64-linux-android` 已执行 |
| 启动即崩，logcat 有 Rust panic | frb 版本不匹配 | `pubspec.yaml` 锁的是 `flutter_rust_bridge: 2.13.0`，Rust 侧是 `=2.13.0`。升级过依赖的话回退 |
| `files/` 下没有 `landc_note.json` | core 初始化没走到，或应用私有目录不可写 | 看 logcat 里 `init_app` 前后有没有异常；确认 APK 是 debug（`run-as` 只在 debuggable 包上可用） |
| **UI 错误文案和 core 原文不一致** | ⚠️ **关键问题**：Dart 侧存在第二份实现 | 立刻按 `BLOCKED` 上报，附 UI 原文和 core 期望原文的对比。这直接违反架构约束 |
| 第 4 层能建成功（没被拒） | core 规则没被调用 | 同上，按 `BLOCKED` 上报 |
| `adb push` 报路径不对 | Git Bash 路径改写 | 命令前加 `MSYS_NO_PATHCONV=1` |
| CLI 读不出手机数据 | 拉下来的 JSON 是空的或被截断 | 用 `adb exec-out` 而不是 `adb shell`，避免 CRLF 转换 |
| 推回后 App 看不到新任务 | App 没重启（core 只在启动时 open） | `force-stop` 后重新 `am start` |

---

## 11. 甲方这边已确认的事实（你不用重复验证）

- Rust 测试：**全绿、0 failed**（`cargo test --workspace --locked`；2026-12-10 实测 186 项，
  06 月那次记的是 62 项 —— **条数会涨，别拿数字对**，只要没有 `failed` 就行）
- 桌面端（Tauri）：已完成真实点击点验，8 项操作逐一核对，含「第 4 层被拒并显示 core 原文」「取消子任务完成 → 父任务被拉回」
- APK：曾出过 128 MB fat 包，`lib/arm64-v8a` 与 `lib/x86_64` 各自都带 `libnote_ffi.so`，无 `armeabi-v7a`
- `flutter analyze --no-fatal-infos`：0 error

**未验证的只有移动端**，也就是你要做的事。

---

## 附：开工前自检清单

```
[ ] 仓库在本地盘，路径不含中文/空格
[ ] git rev-parse HEAD 已记录到 result.yaml 的 commit
[ ] cargo test --workspace --locked 0 failed（条数会涨，见 5.2）
[ ] 两个仓都在：LandcNote 与并排的 LandcClientFrame（见 5.1）
[ ] flutter build apk --debug 成功
[ ] unzip -l 校验：arm64-v8a / x86_64 都有 libnote_ffi.so，无 armeabi-v7a
[ ] adb devices 能看到真机，且 ro.kernel.qemu 为空/0
[ ] note-ctl 已构建（cargo build -p core-note --example note-ctl）
[ ] g1-runs/R01/state.yaml 已创建，state: RUNNING
```

---

## 12. R07 追加派工（2026-12-01 · 甲方）

### 12.1 为什么有这一轮

R06 的六步（V00 / V01 / V02 / V03 / V14 / V16 / V17）我已裁决 `ACCEPTED`。同一份 `state.yaml` 也写明了
`not_run: V04–V13、V15`。也就是说：**平台层通了，界面层一次没验**。

第 2 节的三条硬判据里，J1（启动链路）与 J3（双向互操作）已经由 R06 关掉；
**J2（领域规则确实来自 Rust core）现在只能靠 V05 / V09 的拒绝文案来证明**，而这两条落在界面层。
所以 G1 差的就是这一轮。

### 12.2 范围（只做这些）

| 用例 | 级别 | 为什么在这一轮 |
|---|---|---|
| **V05** | 🟡（对 J2 是硬判据） | 文件夹第 4 层被拒 + UI 显示 core 原文（**3 层**） |
| **V09** | 🔴 | 任务第 4 层被拒 + UI 显示 core 原文（**4 层**）—— 两个数字不同，抄错就说明 Dart 有第二份实现 |
| **V10** | 🔴 | 取消子任务完成时父任务被拉回、`completed_at` 清空 |
| V04 / V06 / V07 / V08 / V11 / V12 / V13 | 🟡 | 常规用例，应过；失败照样记 FAIL |
| V15 | ⚪ | 造不出 v1 就 NOT_RUN，别硬编 |

**不做**：票 / 权限相关判据（另开一轮，配一张含票改动的包）；L1/L2（已由 `verify.sh` 覆盖）；代码修改。

### 12.3 怎么点（没有人在屏幕前，用 adb 代手）

这台机器的手机是无线 adb（`--serial` 见 R06 的 `device.txt`），没有人会替你点屏幕。
允许且建议用：

```bash
adb -s <serial> exec-out uiautomator dump /dev/tty   # 抓当前界面树（XML）
adb -s <serial> shell input tap <x> <y>
adb -s <serial> shell input text "文本"              # 中文可能不行，必要时用 base64 或改英文再核 JSON
adb -s <serial> exec-out screencap -p > evidence/V05.png
```

**判定拒绝文案的证据必须是 UI 树属性原文**（`content-desc` 或 `text`，以实际承载者为准；
不是截图里的字，也不是你自己复述的话）。Flutter 把语义标签放在 `content-desc`，`text=` 通常恒空 ——
那是 uiautomator 的固有表现，不是 App 的缺陷，取承载语义的那个属性即可（R07 实测如此，见 13 节）。
存成 `evidence/V<ID>-reject.txt`，并把那一行的原文贴进 `result.json` 的 `detail`。

期望原文（逐字）：

- V05：`参数错误：已达到最大层级限制（3层）`
- V09：`参数错误：已达到最大层级限制（4层）`

> 这两个数字不同不是笔误：core 里 `MAX_FOLDER_DEPTH` 与 `MAX_TASK_DEPTH + 1` 本来就是两个值。
> 如果你看到的文案数字反了、或者措辞像人话但不一样（例如「最多支持三层」），**那就是 Dart 侧有第二份实现**，
> 立刻按 `BLOCKED` 上报，别顺手改。

### 12.4 交付（照 R01 结构）

`g1-runs/R07/`：`state.yaml` / `RESULT.md` / `result.json` / `device.txt` / `env.txt` / `apk.txt` / `evidence/` / `json/`。

每条 UI 用例至少三样：**操作命令序列** + **UI 树片段** + **对应 json 快照**。
V10 必须给 `json/after-V10-done.json` 与 `json/after-V10-undone.json`，并在 `detail` 里写清
父任务 `completed_at` 从什么值变成了什么值。

APK：沿用 R06 那份也可以（本轮不动代码），但 `apk.txt` 里的 sha256 必须与 `state.yaml` 的
`dispatched_sha256` 一致；不一致要写 `deviation`。

### 12.5 状态

开工时 `state.yaml` 写 `RUNNING`；卡住写 `QUESTION.md` + `BLOCKED`；做完写 `DONE` 后 push `test/g1-device`
并停手等我裁决。提交信息前缀照 8.6：`test(g1): R07 <摘要>`。


## 13. R07 裁决（2026-12-02 · 甲方）

完整裁决在 `test/g1-device:g1-runs/R07/VERDICT.md`（提交 `1233f1e`）。要点：

- **ACCEPTED，限界面层 11 条，基线 `ff31445`。** PASS 14 / FAIL 0 / NOT_RUN 3（V01–V03 由 R06 覆盖）。
- **J2 关闭**：V05 显示「（3层）」、V09 显示「（4层）」，各 18 码点逐字相等；落盘核对 F4 / T4 均未入库。
- **基线更正**：乙方 `RESULT.md` 写的 `fcb60d7` 晚于包构建约 9 小时，包里不可能有它。
  APK 构建于 2026-11-28 06:54，那一刻 `feat/rust-core` 在 `ff31445`。
- **12.3 措辞已按实测修订**（`text=` → UI 树属性原文），这条是判据写窄了，不是乙方的偏离。
- **V15 口径定为 PASS**：启动不回写是有意的（只读打开不该动磁盘），判据是
  「数据不丢 + 首次写操作正确落盘 v2 + 重启仍可读」。
- **未闭环**：`ff31445` 之后 core 有 6 个改行为的提交（并发落盘 / fsync / id / 排序 / 残留 `.tmp` / 票化），
  所以「最新代码在真机上跑过」仍不成立。G1 还差一轮**带票 APK** 的真机验证（R08）。

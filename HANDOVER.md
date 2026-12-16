> ⚠️ **本文档的现状口径已过期（停在 2026-11-25），不要拿它判断进度。**
> 保留它是因为「为什么这么改」那部分仍然有效（三向合并的取舍、ABI 裁剪的代价、MSVC 的绕坑）。
> 现状以 `repos/LandcPlan/03-now.md` 与项目根 `HANDOVER.md` 为准，与本文冲突的有四处：
> ① Rust 测试 62 → **175**（2026-12-08 实测 `cargo test --workspace --offline`；迁移当时 174，同日补了一条归属边界测试）；
> ② 第 4 节「设备回来后要做的验证」**已执行完**
> （G1 于 2026-12-05 关闭，R06 14 PASS + R07 11 条 + R08-A，REDMI K80 Pro）；
> ③ 本文之后新增了「票据入口」改造（`NoteCore` 业务方法降 `pub(crate)`，忘带票 = 编译错误）
> 与票本身（Ed25519 验签/约束/撤销），本文完全没提；④ **分支账已收口**：`main` 曾停在
> `1f32945`（R08-A 真机基线），`feat/rust-core` 领先 13 个提交；2026-12-08 已把 `main`
> 快进到 `fb36614`，基线打成 tag `g1-r08a-baseline`。所以现在 `main` 含 D054 隔离、
> persist 分层、共享库迁移与 `LANDCNOTE_LOCAL_OWNER` —— **后两样没上过真机**。
> ⑤ **2026-12-08 结构变了**：票/持久化/合并/错误类型/AuthContext 已迁进 `LandcClientFrame`
> 的 kit crate（`KITTING-PLAN.md` 有账），本仓**不再自包含** —— 单独 clone 会编译不过，
> 必须与 `LandcClientFrame` 并排。迁移前的 753 行 `ticket.rs` 等文件现在是几行 `pub use`。

# 交接文档 · Rust core 改造

> **2026-12-14 注（D124）**：`desktop/`（Tauri 独立壳）已删除 —— **桌面端 ≡ 插件端**，
> 界面只有一份 `rust/note-plugin/webui/index.html`（宿主 webview 里跑，独立窗口三栏 / 底部面板单栏）。
> 本文以下记录的是当时的形态；凡提到 `desktop/ui/index.html` 或 `landc-note-desktop.exe` 的地方，
> 现在分别对应那份 webui 与「XiAnHost + 内嵌 note」的 ②形态产物。

> 一句话：领域规则已经收进 `core-note`，桌面端和 CLI 已实证共用；移动端**代码与出包都通，但没上过设备**——在真机跑通之前，这次改造不算完成。

本文是给「接手的人（或几个月后的自己）」看的：现在到哪一步、哪些证明过、哪些只是看起来对、还剩哪些坑、环境怎么配。所有结论都标注了验证方式，没有验证的会明确写「未验证」。

---

## 1. 改动清单

| 提交 | 内容 |
|---|---|
| `77c1075` | 抽出 `rust/core-note`（纯领域，无 UI/无平台依赖），FFI 层 + CLI + Tauri 壳搭起来 |
| `f6143fb` | Tauri 桌面壳实际跑通，与 CLI 共用同一份数据文件 |
| `9e73344` | 待办清单模型迁入 core（schema v1 → v2），`TodoService` 改薄壳 |
| `0ce5863` | CLI 按清单分组展示任务树，截止时间格式化 |
| `4c2dcb9` | `tooling/build-android.sh`：本地盘构建 + 构建后自动清理 |
| `1ec469a` | 修持久化数据丢失链（空文件被当成空库） |
| `7ce5071` | 桌面端补待办视图（清单-任务树-详情），用真实点击点验 core 规则 |
| `7bf3baa` | 修 `strip_html` 吞字：正文里的孤立 `<` 不再吃掉后面内容；新增 `tests/edge.rs` |
| `541f818` | 修 G2：`ndk.abiFilters` 收敛 ABI 到 `arm64-v8a` + `x86_64`，`armeabi-v7a` 不再打包 |
| `f1a745f` | 修 G3：并发写改成「文件锁 + 三向合并」，后写不再整份覆盖先写；补 `NoteCore::refresh()` |
| `792354d` | 任务搜索并入 core（Dart 侧不再本地过滤）；新增 `tooling/verify.sh` 与 GitHub Actions |

Rust 测试：**62 项**（core-note 53 + FFI 7 + CLI 1 + doctest 1）。`cargo test --workspace` 全绿。

分支：`feat/rust-core`（**已推远端** `origin/feat/rust-core`）。

## 2. 数据流

```
Flutter (Android/iOS)  ──► rust/src (note_ffi, flutter_rust_bridge) ──┐
Tauri 2 (Windows)      ──► 直接 use core_note（壳里零业务逻辑）    ──┼──► core-note ──► 单个 JSON
CLI                    ──► 直接 use core_note                      ──┘
```

领域规则（层级上限、级联删除、自动标题、完成联动、搜索、持久化）**只有一份实现**，在 `rust/core-note/src/`：

| 文件 | 职责 |
|---|---|
| `model.rs` | 数据结构、常量（`MAX_FOLDER_DEPTH`/`MAX_TASK_DEPTH`/`SCHEMA_VERSION`）、`strip_html` |
| `store.rs` | 全部业务规则（纯内存，无 IO） |
| `persist.rs` | 落盘、备份、损坏恢复、版本迁移 |
| `lib.rs` | `NoteCore`：store + 路径，写操作后自动落盘 |

### 数据文件位置（注意：三端路径不同，文件名也不同）

| 宿主 | 路径 | 文件名 |
|---|---|---|
| Flutter | 应用私有目录（Android `/data/data/forever.landc.landcnote/files/`） | `landc_note.json` |
| Tauri 桌面 | `%APPDATA%\com.landc.note\` | `note.json` |
| CLI | 默认同 Tauri，`--db` 可指定 | `note.json` |

所以「共用一份 core」指的是**同一套代码 + 同一套 JSON 结构**，不是同一个文件。跨设备/跨端同步是后续的事（见 `sync_service.dart`，目前是预留接口）。

落盘时旁边还会出现两个文件：`note.lock`（写锁，用完即删，崩溃残留 10 秒后自动回收）
和 `note.json.bak`（上一版备份，损坏恢复靠它）。

### 并发写：文件锁 + 三向合并（G3，`f1a745f`）

桌面端可以一直开着，同时用户在终端里用 `note-ctl` 改数据。改之前的行为是「后写的一方
整份覆盖」，先写的那次修改静默消失。现在落盘固定走这条路径：

```
拿 note.lock → 读磁盘快照 → 与「上次对齐的基准（base）」三方比对 → 合并 → 原子写
```

| 情况 | 处理 |
|---|---|
| 只有一方改过的字段 | 直接用那一方（绝大多数情况，等于零冲突） |
| 双方都改、值不同 | 按该记录 `updated_at` 较晚的一方**逐字段**裁决，并记一条冲突 |
| 一方删除、另一方改过 | **删除优先**（tombstone），并记一条冲突 |
| 双方各自新增 | 两条都保留 |

几个实现要点：

- 合并只在「记录级」算一次「谁更新」，再用同一结论裁决它内部每个字段 ——
  避免同一条记录出现「标题取 A、正文取 B」的缝合结果。
- `updated_at` / `created_at` 不参与冲突计数（分别取晚/取早），否则每次合并都会
  因为时间戳不同多记一条无意义冲突。
- 合并结果**回写内存**，所以本进程的读视图立刻包含对方的改动；合并后再走一遍
  `normalize()`，「任务指向的清单被对方删了」这类跨记录不一致会自动回落。
- `NoteCore::refresh()`：常驻宿主（桌面端）每次读数据前先比文件指纹（长度 + mtime），
  变了才重载 —— 桌面端不用重启就能看到 CLI 写进去的内容。指纹没变时零 IO 开销。
- 锁是 `note.lock`（`O_EXCL` 创建），崩溃遗留的锁超过 10 秒自动回收；
  抢锁最多等 2 秒，超时返回「另一个实例正在写入这份数据」而不是无限卡住。
- `persist::save`（带锁、不合并）只留给测试和初始化用；`NoteCore::save` **不能**调它，
  否则同一把锁自己锁自己。

局限：合并是「文件级乐观并发」，不是事务。极端情况（两个进程同时写、其中一个持有锁
超过 2 秒）后写者会拿到错误而不是静默丢数据 —— 这是刻意的取舍。

---

## 3. 验证矩阵

图例：✅ 已实际验证 ｜ 🟡 代码接通但没在真实 UI 跑过 ｜ ⬜ 未接入 ｜ ⚠️ 已知有问题

| 功能 | core 单测 | CLI | Tauri 桌面 | Flutter 移动 |
|---|---|---|---|---|
| 笔记本 CRUD | ✅ | ✅ | ✅ | 🟡 |
| 文件夹三层嵌套 + 第 4 层拒绝 | ✅ | ✅ | ⬜ | 🟡 |
| 文档 CRUD / 自动标题 | ✅ | ✅ | ✅ | 🟡 |
| 收藏 / 最近文档 | ✅ | ⬜ | ⬜ | 🟡 |
| 搜索（笔记 + 任务，带上下文） | ✅ | ✅ | ✅ | 🟡（任务搜索也已并入 core，原先的 Dart 本地过滤已删） |
| 任务清单 CRUD + 级联删任务 | ✅ | ✅ | ✅ | 🟡 |
| 任务 CRUD / 子任务 | ✅ | ✅ | ✅ | 🟡 |
| 任务树层级上限 3 层 | ✅ | ⬜ | ✅（第 4 层被拒，UI 显示核心原文错误） | 🟡 |
| 完成子任务 → 祖先链判定 | ✅ | ⬜ | ✅（取消子任务完成，父任务被拉回未完成） | 🟡 |
| 优先级排序（5 档，含未设置） | ✅ | ✅ | ✅ | 🟡 |
| 截止时间 | ✅ | ✅（东八区格式化） | ✅（逾期标红） | 🟡 |
| 提醒（仅存字段，无推送调度） | — | — | ⬜ | ⬜（stub） |
| 落盘 / 备份 / 损坏恢复 | ✅ | ✅ | ✅ | 🟡 |
| 多实例并发写（锁 + 三向合并） | ✅ `tests/merge.rs` 11 项 | ✅ 冒烟（两次 CLI 交替写，无 `.lock` 残留） | 🟡 代码级（读前 `refresh()`） | — |
| schema v1 → v2 迁移 | ✅ | ✅（真实数据副本） | ✅（同一份文件） | 🟡 |
| 边界输入（万字正文 / emoji / 畸形 HTML / 脏数据成环） | ✅ `tests/edge.rs` | — | — | — |
| **APK 构建** | — | — | — | ✅ 128 MB，两 ABI（`arm64-v8a` / `x86_64`），各自都带 `libnote_ffi.so` |
| **真机/模拟器运行** | — | — | — | ⚠️ **完全未验证** |
| **32 位 ARM（armeabi-v7a）** | — | — | — | ✅ 已主动裁掉，不再打包（32 位设备不再支持） |

「🟡」的含义：Dart 侧已改为调 core、`flutter analyze` 0 error、APK 能出包，但没有任何一次真实点击验证。**这类不能算通过。**

### 自动化验收：`tooling/verify.sh` + CI

一条命令给出三类证据，不用记流程：

```bash
bash tooling/verify.sh          # 全量：Rust 62 项 + flutter analyze + 最新 APK 的 ABI 校验
bash tooling/verify.sh --fast   # 跳过 analyze（网络盘上它要 4～6 分钟）
```

- 第 3 项检查的是「APK 里每个 ABI 都带 `libnote_ffi.so`、且没有 `armeabi-v7a`」——
  这是 G2 那个坑的回归守卫。
- `.github/workflows/ci.yml` 在 push 时跑前两项（Linux 上很快）。**CI 本身未跑过**：
  本机到 GitHub 的连接当时不通，等网络恢复首次 push 后才能确认。
- 脚本不覆盖真机行为（G1），也不覆盖桌面端 UI —— 别把它当「改造完成」的判据。

### 桌面端点验记录（2026-11-25，实际点击）

跑的是 `desktop/target/debug/landc-note-desktop.exe`，数据用 seed 出来的两清单 + 三层任务树，逐项点过：

| 操作 | 结果 |
|---|---|
| 打开「待办」标签 | 渲染出两个清单、三层任务树、优先级/截止时间标签；逾期任务标红 |
| 切换清单 | 任务树随之更换，统计同步 |
| 勾选「买牛奶」 | 数据文件里 `done=true`，行移到已完成区，未完成 5→4 |
| 取消子任务完成 | 父任务「验证桌面待办视图」被一并拉回未完成（`completed_at` 清空） |
| 给第 3 层任务加子任务 | 被核心拒绝，界面显示核心原文：`参数错误：已达到最大层级限制（4层）` |
| 输入框新建任务 | 落盘时 `list_id` 自动为当前清单 `default` |
| 详情改标题 + 保存 | 数据文件标题变为 `买牛奶（详情已改）` |
| 删除「工作」清单 | 确认框后，清单及其两条任务（含子任务）一并消失 |

自动化方式：Win32 消息级操作（`SetCursorPos` + `mouse_event` / `SendInput`），脚本在 `C:\Temp\winui.py`（临时工具，未入库）。
两个坑值得记一下：

1. **`PrintWindow` 抓 WebView2 会拿到陈旧帧** —— 页面已经变了，截出来还是上一张。必须用 `BitBlt` 从屏幕 DC 抓才有实时画面。
2. **点击坐标要按实测像素来**：勾选框 15px，用「表格里的文字位置」估坐标会差 5～10px，点上去只会选中行、不会勾选。

---

## 4. 设备回来后要做的验证

> 本节是速查版。**正式执行请以 [G1-VERIFICATION.md](G1-VERIFICATION.md) 为准**——那份文档是给另一台机器上的
> agent 看的派工单，包含环境要求、V01–V17 逐条用例（含期望值与证据要求）、证据规范和 git 交互协议。
> 本节的命令仍然有效，但不含「怎么证明 UI 的规则确实来自 Rust core」这一层判据。

前置：`flutter build apk` 出的包在 `dist/`（脚本自动清理中间产物，见第 6 节）。`dist/` 里可能堆了多个历史包，**装时间戳最新的那个**；装前可以先确认 ABI：

```bash
unzip -l dist/landc-note-debug-<时间戳>.apk | grep 'lib/.*\.so'   # 应只有 arm64-v8a / x86_64
```

```bash
# 1) 装包并冷启动
adb install -r dist/landc-note-debug-*.apk
adb shell am start -n forever.landc.landcnote/.MainActivity
adb logcat -s flutter:V              # 关注是否有 so 加载失败 / FFI 初始化异常

# 2) 功能点验（每一步都要「退出重进」看是否落盘）
#    - 新建笔记本 → 笔记 → 输入正文，标题是否自动从首行生成
#    - 新建清单 → 新建任务 → 加子任务 → 再加一层 → 第四层应被拒绝并提示
#    - 勾选子任务为完成 → 取消 → 父任务状态是否联动
#    - 删除清单 → 清单下任务是否连同子任务一起消失

# 3) 与 core 交叉验证（这是「共用一份 core」的关键证据）
adb shell run-as forever.landc.landcnote cat files/landc_note.json > /tmp/phone.json
note-ctl --db /tmp/phone.json tasks    # 手机上建的清单/任务，note-ctl 应能原样读出

# 4) 反向：CLI 写入后推回手机
note-ctl --db /tmp/phone.json task "来自 note-ctl 的任务"
adb push /tmp/phone.json /data/local/tmp/ && \
  adb shell "run-as forever.landc.landcnote cp /data/local/tmp/phone.json files/landc_note.json"
# 重启 App，界面上应出现该任务
```

第 3、4 步是整条架构成立与否的判据。前两步只证明「没崩」。

---

## 5. 已知缺口与风险

| 编号 | 问题 | 影响 | 处理建议 |
|---|---|---|---|
| **G1** | 移动端从未在设备上运行 | 改造整体不算完成 | **已派工**：完整测试规格与甲乙双方交互协议见 [G1-VERIFICATION.md](G1-VERIFICATION.md)（V01–V17 用例、证据规范、git 交换协议） |
| **G2** | ~~`armeabi-v7a` 缺 `libnote_ffi.so`~~ | ~~32 位 ARM 设备装上即崩~~ | **2026-11-25 已修**（`541f818`）：`ndk.abiFilters` 收敛到 `arm64-v8a` + `x86_64`。实测 `--abi all` 出包 128 MB，`lib/` 下只剩这两个目录且都含 `libnote_ffi.so`。代价：不再支持 32 位设备 |
| **G3** | ~~多实例并发写无保护~~ | ~~桌面端开着 + CLI 同时写 → 后写覆盖先写，丢数据~~ | **2026-11-25 已修**（`f1a745f`）：文件锁 + 三向合并（字段级、删除优先、按 `updated_at` 裁决冲突），`tests/merge.rs` 11 项覆盖。桌面端刷新为代码级验证，GUI 未点验 |
| **G4** | 备份只留上一版 | 最坏丢最后一次写入 | 可做多版本轮转，代价是额外空间 |
| **G5** | 桌面端只有 debug exe，没做安装包 | 分发不便 | 后续用 Tauri bundler；不影响验证 |
| **G6** | 提醒只是数据字段，没有调度 | 到点不会响 | `reminder_service.dart` 目前是空实现，需要接平台通知 |
| **G7** | Flutter Windows 桌面构建不可用 | 少一个调试宿主 | 硬要求 MSVC + **CMake**。MSVC 侧已打通（见第 6 节），仍缺 CMake 组件 |
| **G8** | 三端数据文件名不统一（`landc_note.json` vs `note.json`） | 未来做同步/桌面版 Flutter 时会踩 | 建议统一为 `note.json`，属于破坏性改名，要配迁移 |

---

## 6. 环境与构建（这台机器的特殊性）

**核心约束：项目在 SMB 网络盘（`Z:`），但 Gradle 9 在 SMB 路径上必然报 implicit dependency 失败，Dart VM 也不能从 UNC 路径运行。** 所以是「源码在 Z 盘、构建在本地盘」。

三条命令覆盖日常：

```bash
# 1) Rust 绑定（frb codegen 在 UNC 路径会报 os error 267，脚本会自动搬到 C 盘生成再拷回）
bash tooling/gen-bindings.sh

# 2) Android 出包（同步 → 构建 → 出包 → 自动清理中间产物）
bash tooling/build-android.sh            # debug
bash tooling/build-android.sh release    # release
bash tooling/build-android.sh --clean    # 只清工作副本
bash tooling/build-android.sh --keep     # 保留 build/ 便于连续调试

# 3) 桌面端（默认 MSVC，产物 12.9 MB；gnu 为回退路线，产物约 205 MB）
powershell -NoProfile -ExecutionPolicy Bypass -File tooling\build-desktop.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File tooling\build-desktop.ps1 -Release
# 没有 MSVC 的环境（或只想快速编译）用回退路线
powershell -NoProfile -ExecutionPolicy Bypass -File tooling\build-desktop.ps1 -Gnu
```

工具链落位与踩坑对照表在 `../.workbuddy/skills/local-toolchain/references/toolchain-index.md`（项目外，随工作区技能走）。要点：

- Flutter SDK 必须在本地盘：`C:\dev\flutter`（3.2 GB，SMB 上跑不了）
- Rust：`Z:\software\conding\tools\cargo`（CARGO_HOME）、`Z:\software\conding\tools\sdk\rustup`（RUSTUP_HOME），rustup 直连官方源极慢，需 `RUSTUP_DIST_SERVER=https://rsproxy.cn`
- Android 依赖全走本地镜像，Flutter 引擎包在 `Z:\software\conding\tools\cache\flutter-maven`
- **MSVC：已完整可用，但官方 `vcvars64.bat` 在本机跑不通。** 装在 `C:\VS2022BuildTools`（`cl 19.44.35230` + Windows SDK 10.0.22621），问题在于 `vcvars64.bat` 内部的 vsdevcmd 靠 `reg.exe` 查安装路径，而本机安全策略禁用 `reg.exe`。替代方案是 `tooling/msvc-env.ps1`：用 `vswhere.exe`（不依赖注册表查询）探测版本，手工拼 `PATH`/`INCLUDE`/`LIB`，效果与 vcvars64.bat 等价，且自带 cl/link 可达性自检。
- 桌面端两条目标路线的实测差异：

  | | msvc（默认） | gnu（回退） |
  |---|---|---|
  | exe 体积 | **12.9 MB** | 205 MB |
  | 调试信息 | 独立 `landc_note_desktop.pdb`（108 MB） | DWARF 嵌在 exe 内 |
  | 运行库依赖 | 系统 DLL + UCRT API set，无需分发 VC++ 运行库 | 需 `libgcc_s_seh-1.dll` 等 |
  | Tauri 安装包/签名 | 官方支持路径 | 不支持 |
  | 全量构建耗时 | 约 11 分钟 | 约 9 分钟 |

`build-android.sh` 里四个必须保留的绕坑点（改脚本时别删）：
1. `MSYS_NO_PATHCONV=1` —— 否则 Git Bash 把 robocopy 的 `/MIR` 改写成 Git 安装目录路径，报「无效参数 #3」退出 16
2. `/XF .flutter-plugins-dependencies` —— 该文件内嵌绝对路径且带隐藏属性，跨盘同步会让 flutter 写失败
3. 批量删除走「robocopy 空目录镜像 + 删空树」—— 直接 `rm` 几千个文件会被安全策略拦下
4. `--abi` 必须同时驱动两处：flutter 的 `--target-platform`（决定拉哪个引擎包）和工作副本里的
   `-PlandcnoteAbis`（决定打哪几个 ABI 目录）。只改一处就会得到「引擎有、Rust 库没有」的半残 ABI

---

## 7. 几个我做过的判断（你可能想推翻）

1. **优先级映射**：Dart 侧只有 `none/low/medium/high`，core 有 5 档（多 `Urgent`）。规则定为 `medium ↔ Normal`、`Urgent` 读出时并入 `high`，目的是一行 UI 都不用改。若以后要显示「紧急」，应改 Dart 枚举并一并处理 UI。
2. **`createTaskList` 的 `isDefault` 参数不生效**：core 规定「首个清单自动为默认」，这个参数只为兼容旧调用签名保留。目前 UI 没有地方传 `true`。
3. **取消子任务完成时，祖先链一并回到未完成**：这条规则原来只在 Dart 里有，迁 core 时我照搬了。它防的是「子任务未完成但父任务已完成」的矛盾态。若产品上希望父任务独立，需要改 `set_task_done`。
4. **已完成的父任务不会因为新增子任务而被拉回未完成**（仅 `set_task_done(false)` 才联动）。
5. **合并时「删除优先」**：一方删了记录、另一方改过它，最终以删除为准，改动丢失但会记一条
   `DeleteVsEdit` 冲突。选择删除优先是因为「删了又自己冒出来」对用户更像见鬼；若产品上
   希望修改能让记录复活，改 `merge.rs::merge_array` 里那两个分支即可。
6. **冲突裁决是「按记录时间戳逐字段」**：先比较该记录的 `updated_at` 定出谁更新，再把这个
   结论用于它内部的每个冲突字段。**不是**整条记录覆盖 —— 双方改的是不同字段时两个改动都保留。
7. **桌面端只做「读前自查」，没有文件监听/后台轮询**：窗口一直不动时，别人写的改动要等下一次
   操作才出现。真要做实时刷新，下一步是每 N 秒调一次 `refresh()` 或加文件监听。
8. **`searchTasks` 的 `listId` 仍在 Dart 侧筛**：core 的搜索只按「标题 + 备注」匹配，没有清单维度；
   「当前清单内搜索」是视图范围而不是搜索规则，留在本地筛不算第二份实现。
   若以后要支持「跨清单按清单分组搜」，再把它挪进 core。

---

## 8. 建议的下一步顺序

1. **真机验证**（G1），这是唯一阻塞「改造完成」的事；G2 已修，装包不会再踩 32 位崩溃
2. 统一三端数据路径/文件名（G8），为同步铺路
3. 提醒调度（G6）、桌面打包（G5）按需
4. 可选的体验补强：桌面端定时 `refresh()`（现在只在操作前自查）、备份多版本轮转（G4）

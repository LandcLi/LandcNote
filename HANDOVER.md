# 交接文档 · Rust core 改造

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

Rust 测试：**51 项**（core-note 40 + FFI 7 + CLI 4）。`cargo test --workspace` 全绿。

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

---

## 3. 验证矩阵

图例：✅ 已实际验证 ｜ 🟡 代码接通但没在真实 UI 跑过 ｜ ⬜ 未接入 ｜ ⚠️ 已知有问题

| 功能 | core 单测 | CLI | Tauri 桌面 | Flutter 移动 |
|---|---|---|---|---|
| 笔记本 CRUD | ✅ | ✅ | ✅ | 🟡 |
| 文件夹三层嵌套 + 第 4 层拒绝 | ✅ | ✅ | ⬜ | 🟡 |
| 文档 CRUD / 自动标题 | ✅ | ✅ | ✅ | 🟡 |
| 收藏 / 最近文档 | ✅ | ⬜ | ⬜ | 🟡 |
| 搜索（笔记 + 任务，带上下文） | ✅ | ✅ | ✅ | 🟡 |
| 任务清单 CRUD + 级联删任务 | ✅ | ✅ | ✅ | 🟡 |
| 任务 CRUD / 子任务 | ✅ | ✅ | ✅ | 🟡 |
| 任务树层级上限 3 层 | ✅ | ⬜ | ✅（第 4 层被拒，UI 显示核心原文错误） | 🟡 |
| 完成子任务 → 祖先链判定 | ✅ | ⬜ | ✅（取消子任务完成，父任务被拉回未完成） | 🟡 |
| 优先级排序（5 档，含未设置） | ✅ | ✅ | ✅ | 🟡 |
| 截止时间 | ✅ | ✅（东八区格式化） | ✅（逾期标红） | 🟡 |
| 提醒（仅存字段，无推送调度） | — | — | ⬜ | ⬜（stub） |
| 落盘 / 备份 / 损坏恢复 | ✅ | ✅ | ✅ | 🟡 |
| schema v1 → v2 迁移 | ✅ | ✅（真实数据副本） | ✅（同一份文件） | 🟡 |
| 边界输入（万字正文 / emoji / 畸形 HTML / 脏数据成环） | ✅ `tests/edge.rs` | — | — | — |
| **APK 构建** | — | — | — | ✅ 128 MB，两 ABI（`arm64-v8a` / `x86_64`），各自都带 `libnote_ffi.so` |
| **真机/模拟器运行** | — | — | — | ⚠️ **完全未验证** |
| **32 位 ARM（armeabi-v7a）** | — | — | — | ✅ 已主动裁掉，不再打包（32 位设备不再支持） |

「🟡」的含义：Dart 侧已改为调 core、`flutter analyze` 0 error、APK 能出包，但没有任何一次真实点击验证。**这类不能算通过。**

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
note-cli --db /tmp/phone.json tasks      # 手机上建的清单/任务，CLI 应能原样读出

# 4) 反向：CLI 写入后推回手机
note-cli --db /tmp/phone.json task "来自 CLI 的任务"
adb push /tmp/phone.json /data/local/tmp/ && \
  adb shell "run-as forever.landc.landcnote cp /data/local/tmp/phone.json files/landc_note.json"
# 重启 App，界面上应出现该任务
```

第 3、4 步是整条架构成立与否的判据。前两步只证明「没崩」。

---

## 5. 已知缺口与风险

| 编号 | 问题 | 影响 | 处理建议 |
|---|---|---|---|
| **G1** | 移动端从未在设备上运行 | 改造整体不算完成 | 第 4 节逐条走一遍 |
| **G2** | ~~`armeabi-v7a` 缺 `libnote_ffi.so`~~ | ~~32 位 ARM 设备装上即崩~~ | **2026-11-25 已修**（`541f818`）：`ndk.abiFilters` 收敛到 `arm64-v8a` + `x86_64`。实测 `--abi all` 出包 128 MB，`lib/` 下只剩这两个目录且都含 `libnote_ffi.so`。代价：不再支持 32 位设备 |
| **G3** | 多实例并发写无保护 | 桌面端开着 + CLI 同时写 → 后写覆盖先写，丢数据 | 需要产品决策：拒绝写入 / 写前重载 / 字段级合并。**未做** |
| **G4** | 备份只留上一版 | 最坏丢最后一次写入 | 可做多版本轮转，代价是额外空间 |
| **G5** | 桌面端只有 debug exe，没做安装包 | 分发不便 | 后续用 Tauri bundler；不影响验证 |
| **G6** | 提醒只是数据字段，没有调度 | 到点不会响 | `reminder_service.dart` 目前是空实现，需要接平台通知 |
| **G7** | Flutter Windows 桌面构建不可用 | 少一个调试宿主 | 硬要求 MSVC + CMake；当前 MSVC 已装但 `vcvars` 端到端未验证 |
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

# 3) 桌面端
cd desktop && cargo build                # 走 gnu，不需要 MSVC（见 desktop/.cargo/config.toml）
```

工具链落位与踩坑对照表在 `../.workbuddy/skills/local-toolchain/references/toolchain-index.md`（项目外，随工作区技能走）。要点：

- Flutter SDK 必须在本地盘：`C:\dev\flutter`（3.2 GB，SMB 上跑不了）
- Rust：`C:\Users\landc\.cargo`、`.rustup`，rustup 直连官方源极慢，需 `RUSTUP_DIST_SERVER=https://rsproxy.cn`
- Android 依赖全走本地镜像，Flutter 引擎包在 `Z:\software\conding\tools\cache\flutter-maven`
- MSVC 装在 `C:\VS2022BuildTools`（编译器已就位，`vcvars64.bat` 会调 `reg.exe`，在受限会话里跑不通，未做端到端验证）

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

---

## 8. 建议的下一步顺序

1. **真机验证**（G1），这是唯一阻塞「改造完成」的事；G2 已修，装包不会再踩 32 位崩溃
2. 确定 G3 的并发写策略（产品决策，动手前先定）
3. 统一三端数据路径/文件名（G8），为同步铺路
4. 提醒调度（G6）、桌面打包（G5）按需

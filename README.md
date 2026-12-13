# LandcNote

个人专属的、数据自主的效率管理应用。集笔记和待办于一体，使用个人云存储进行数据同步。

## 功能特性

- **笔记管理** - 创建笔记本、文档、三层文件夹，支持收藏
- **待办管理** - 任务列表、任务、子任务，支持优先级和截止日期
- **全局搜索** - 搜索笔记和任务内容，带命中上下文
- **云同步** - 支持个人云存储数据同步（预留接口）

## 架构：一套 Rust core，多端复用

领域逻辑（数据结构、层级限制、级联删除、自动标题、搜索）**只有一份实现**：`rust/core-note`。
它不依赖 Flutter、不依赖 Tauri，任何宿主都能直接 `use core_note`。

```
                 ┌──────────────────────┐
   Flutter  ────►│ rust/src (note_ffi)  │──┐
   (Android)     │ flutter_rust_bridge  │  │
                 └──────────────────────┘  │
                                           ├──►┌───────────────┐
                 ┌──────────────────────┐  │   │ rust/core-note│──► note.json
    Tauri 2 ────►│ desktop/ (壳)        │──┘   │  领域核心      │
   (Windows)     │ 直接依赖 core-note    │      └───────────────┘
                 └──────────────────────┘              ▲
                                                       │
                 ┌──────────────────────┐              │
    CLI      ───►│ rust/note-cli        │──────────────┘
                 └──────────────────────┘
```

意义：桌面端与移动端**共用同一套 core**，UI 各自实现，后端代码只有一份。
两端的接口约定就是 `note.json` 这一个文件——用 Flutter 写一条笔记，
`note-cli --db <同一路径> list` 立刻能读到。

### 平台与载体（D121）

**桌面端只能是 Tauri，移动端只能是 Flutter**，不许交叉。

| 端 | 唯一载体 | 代码位置 |
|---|---|---|
| 移动：Android（iOS 未建壳） | **Flutter / Dart** | `lib/` + `android/` |
| 桌面：Windows | **Tauri 2 / Rust + webview** | `desktop/` |

`windows/` 是 `flutter create` 生成的 Flutter 桌面 runner，**不是产品桌面端**。
保留它只为让 Flutter 侧的 core 消费路径能在这里编译；**不要用它构建发布版**，
也不要因为它存在就认为「Flutter 桌面端」是产品的一部分。

### 目录

```
rust/
├── Cargo.toml          # workspace（note_ffi + core-note + note-cli）
├── core-note/          # ★ 领域核心：模型 / 存储 / 持久化 / 三向合并 / 搜索，纯 std
├── src/                # note_ffi：flutter_rust_bridge 绑定层（只做 DTO 转换）
├── note-cli/           # 命令行壳：调试与跨宿主验证
└── tests/ffi.rs        # FFI 层测试

desktop/                # Tauri 2 桌面壳（独立 Cargo 项目，不拖慢 core 构建）
├── src/main.rs         # 窗口 + 命令转发，零业务逻辑
├── tauri.conf.json
└── ui/index.html       # 极简前端（vanilla JS + __TAURI__.core.invoke）

rust_builder/           # cargokit：Flutter 构建时自动编译 Rust
tooling/gen-bindings.sh # 重新生成 frb 绑定
tooling/build-android.sh # 本地盘出包 + 自动清理
tooling/verify.sh       # 一条命令验收（测试 + 静态检查 + ABI）

lib/
├── core/data/services/ # Dart 薄壳：DTO -> 实体、内存快照、调用 core
├── core/di/            # 服务装配 + 打开 Rust 资料库
├── src/rust/           # ★ 生成代码（不要手改）
└── features/           # 笔记 / 待办 / 搜索 / 设置
```

## 开发环境

- Flutter SDK >= 3.3.0（Dart 3.3+）
- Rust 1.x（`x86_64-pc-windows-gnu` 即可，core 与 Tauri 桌面端都不需要 MSVC）
- Android 构建需 NDK；**桌面端（Tauri，`desktop/`）**需要 MSVC + CMake + WebView2。
  Flutter 的 `windows/` runner 虽然也能编，但它不是产品桌面端（D121），不要用那个出发布版。

> 当前进度、三宿主验证矩阵、已知缺口与设备回来后的复验步骤，见 [HANDOVER.md](HANDOVER.md)。
>
> **移动端（G1）尚未在真实设备上跑过。** 负责真机验证的一方请从 [G1-VERIFICATION.md](G1-VERIFICATION.md) 开始——
> 那里有完整的环境要求、V01–V17 测试用例、证据规范和甲乙双方的 git 交互协议。
>
> **准备做 UI 美化的**，直接读 [UI-REFRESH-BRIEF.md](UI-REFRESH-BRIEF.md)：
> 改哪里、哪些一个字不能动（错误文案是 J2 判据的唯一证据）、怎么验，一页说完。

## 常用命令

```bash
# Dart 依赖
flutter pub get

# 一条命令验收：Rust 测试 + Flutter 静态检查 + APK 的 ABI 校验
bash tooling/verify.sh          # 全量（analyze 在网络盘上约 6 分钟）
bash tooling/verify.sh --fast   # 跳过 analyze，只跑 Rust 测试与 ABI 校验

# Rust 测试（core-note 53 + FFI 7 + CLI 1）
cd rust && cargo test --workspace

# 命令行冒烟
cd rust && cargo run -p note-cli -- --db /tmp/t.json add 测试笔记
cd rust && cargo run -p note-cli -- --db /tmp/t.json list

# 重新生成跨语言绑定（改动 rust/src/api/** 后必须跑）
bash tooling/gen-bindings.sh

# 出包（同步到本地盘 → 构建 → 出包 → 自动清理中间产物）
bash tooling/build-android.sh debug           # 只出 arm64-v8a
bash tooling/build-android.sh debug --abi all # arm64-v8a + x86_64（模拟器可用）
bash tooling/build-android.sh release

# 运行
flutter run -d <device>

# 桌面端（走 gnu 工具链，不需要 MSVC）
cd desktop && cargo run
```

### 关于绑定生成

`flutter_rust_bridge` 的代码生成依赖 `cargo expand`，它在 UNC 路径（如 `\\NAS\...`）上会
因 `\\?\UNC\` 前缀失败。所以 `tooling/gen-bindings.sh` 会把源码同步到本地盘工作副本
（默认 `C:\dev\frbwork`，可用 `FRB_WORK_DIR` 覆盖）、生成后再把产物拷回仓库。

**源码永远以仓库为准**，工作副本只是临时目录，不要在里面改代码。

## 数据文件

单个 JSON 文件，两端路径不同但结构一致：

| 端 | 路径 |
|---|---|
| Android | `/data/data/forever.landc.landcnote/files/landc_note.json`（`getApplicationSupportDirectory()`） |
| Windows（Tauri，产品桌面端） | `%APPDATA%\com.landc.note\note.json` |
| Windows(Flutter runner) | `%APPDATA%\<app>\landc_note.json` —— 仅 `windows/` 那个非产品 runner 会用到 |

写入采用「临时文件 + `.bak` 轮换」；JSON 损坏时会另存 `.corrupt` 再报错，不会静默清空。

> 注意：上表两个 Windows 路径不通用。**产品桌面端（Tauri）用的是 `com.landc.note\note.json`**，
> 拿 `landc_note.json` 去喂它读不到东西 —— 这正是「两个桌面实现」留下的坑（D121）。

## 许可证

MIT License

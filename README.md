# LandcNote

个人专属的、数据自主的效率管理应用。集笔记和待办于一体，使用个人云存储进行数据同步。

## 功能特性

- **笔记管理** - 创建笔记本、文档、三层文件夹，支持收藏
- **待办管理** - 任务列表、任务、子任务，支持优先级和截止日期
- **全局搜索** - 搜索笔记和任务内容，带命中上下文
- **云同步** - 支持个人云存储数据同步（预留接口）

## 架构：一套 Rust core，两份 UI

领域逻辑（数据结构、层级限制、级联删除、自动标题、搜索）**只有一份实现**：`rust/core-note`。
它不依赖 Flutter、不依赖任何 UI 框架，任何宿主都能直接 `use core_note`。

```
                     ┌──────────────────────┐
      Flutter  ─────►│ rust/src (note_ffi)  │──┐
  (Android，移动端)  │ flutter_rust_bridge  │  │
                     └──────────────────────┘  │
                                               ├──►┌────────────────┐
                     ┌──────────────────────┐  │   │ rust/core-note │──► note.json
   插件 webui  ─────►│ rust/note-plugin     │──┘   │   领域核心      │
 (桌面 ≡ 插件，一份) │  cdylib + webui/     │      └────────────────┘
                     └──────────────────────┘             ▲
                              ▲                           │
                    装进 / 编入 LandcXiAnHost              │
                   ①插件 zip   ②独立 exe                   │
                     ┌──────────────────────┐             │
        CLI      ───►│ rust/note-cli        │─────────────┘
                     └──────────────────────┘
```

意义：**桌面端和移动端都只有一份 UI**（D124）。桌面形态不产生界面代码，只产生打包结果：

- **① 插件包**（`landc.note-*.zip`）装进 `LandcXiAnHost`，界面就是 `webui/index.html`
- **② 独立 exe**（宿主 + 内嵌本插件）里，界面**还是同一份** `webui/index.html`

同一份 `index.html` 服务两种容器，靠**容器高度**自适应：独立窗口（1024×720）三栏，
底部面板（约 280 高）单栏。所以「桌面端有几个界面」有唯一答案：一个。

两端的接口约定就是 `note.json` 这一个文件——用 Flutter 写一条笔记，
`note-cli --db <同一路径> list` 立刻能读到。

### 平台与载体（D121 / D122 / D124）

| 端 | 唯一载体 | 代码位置 | 产物 |
|---|---|---|---|
| 移动：Android（iOS 未建壳） | **Flutter / Dart** | `lib/` + `android/` | APK |
| 桌面：Windows | **插件 webui（HTML/JS）** | `rust/note-plugin/webui/index.html` | ① zip / ② exe |

**桌面端就是插件端**：宿主提供 webview 容器，插件提供界面。LandcNote 不再有自己的桌面壳。
`windows/`（Flutter 桌面 runner）与 `desktop/`（Tauri 独立壳）**都已删除** ——
它们让「桌面端有几个」没有唯一答案，而实际只需要一份 webui。

`flutter build windows` 在本仓会报「没有 windows 平台」，这是**预期**；桌面版走宿主。

### 目录

```
rust/
├── Cargo.toml          # workspace（note_ffi + core-note + note-plugin + note-cli + note-mcp）
├── core-note/          # ★ 领域核心：模型 / 存储 / 持久化 / 三向合并 / 搜索，纯 std
├── src/                # note_ffi：flutter_rust_bridge 绑定层（只做 DTO 转换）
├── note-plugin/        # ★ 桌面端 ≡ 插件端：cdylib（12 个导出）+ webui/index.html（唯一界面）
│   └── webui/index.html  # 一份界面服务两种容器：独立窗口三栏 / 底部面板单栏
├── note-cli/           # 命令行壳：调试与跨宿主验证
├── note-mcp/           # MCP 服务：给 AI 用
└── tests/ffi.rs        # FFI 层测试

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

- Flutter SDK >= 3.3.0（Dart 3.3+）—— 只用于移动端
- Rust 1.x（`x86_64-pc-windows-gnu` 即可；`core-note` 与插件都不需要 MSVC）
- Android 构建需 NDK
- 桌面端**没有本仓自己的构建**（D124）：出 ① 插件包 / ② 独立 exe 都在契约仓
  `bash ../LandcClientFrame/tooling/build-artifacts.sh rust/note-plugin`。
  那条路对 ② 需要 MSVC + CMake + WebView2（Tauri 宿主的依赖，不是本仓的）。
  `windows/` 已删（D122）、`desktop/` 已删（D124）：`flutter build windows` 在本仓不成立。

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

# 桌面端：不再有本仓自己的壳。出插件包（①）或独立 exe（②）都在契约仓：
bash ../LandcClientFrame/tooling/build-artifacts.sh rust/note-plugin --release
```

### 关于绑定生成

`flutter_rust_bridge` 的代码生成依赖 `cargo expand`，它在 UNC 路径（如 `\\NAS\...`）上会
因 `\\?\UNC\` 前缀失败。所以 `tooling/gen-bindings.sh` 会把源码同步到本地盘工作副本
（默认 `C:\dev\frbwork`，可用 `FRB_WORK_DIR` 覆盖）、生成后再把产物拷回仓库。

**源码永远以仓库为准**，工作副本只是临时目录，不要在里面改代码。

## 数据文件

单个 JSON 文件，两个形态路径不同但结构一致：

| 端 | 路径 |
|---|---|
| Android | `/data/data/forever.landc.landcnote/files/landc_note.json`（`getApplicationSupportDirectory()`） |
| 桌面（宿主内嵌插件） | `%APPDATA%\landc.xian.host\plugin-data\landc.note\notes\landc_note.json` |

写入采用「临时文件 + `.bak` 轮换」；JSON 损坏时会另存 `.corrupt` 再报错，不会静默清空。

> 桌面那份由**宿主代管**（插件只拿到 `data_dir`，不自己拼路径）：所以 ① 插件包和
> ② 独立 exe 用的是同一个目录 —— 换成 ② 之后数据不会「消失」，它还在宿主的数据目录里。

## 许可证

MIT License

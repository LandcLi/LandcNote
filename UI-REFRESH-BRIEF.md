# UI 美化交接说明

> **2026-12-14 注（D124）**：`desktop/`（Tauri 独立壳）已删除 —— **桌面端 ≡ 插件端**，
> 界面只有一份 `rust/note-plugin/webui/index.html`（宿主 webview 里跑，独立窗口三栏 / 底部面板单栏）。
> 本文以下记录的是当时的形态；凡提到 `desktop/ui/index.html` 或 `landc-note-desktop.exe` 的地方，
> 现在分别对应那份 webui 与「XiAnHost + 内嵌 note」的 ②形态产物。

> 给接手视觉改造的人（或 agent）。读完这一页就能开工，不需要先读完全部文档。
> 只讲三件事：**改哪里、不许碰哪里、怎么证明没改坏**。

## 0. 一句话

把两个端的视觉做好看。**领域规则和错误文案一个字都不能动** —— 这个项目全部的技术价值
在于「一套 Rust core，多端共用」，UI 美化是它的外围，不是它的替代。

## 1. 两个端

| 端 | 技术栈 | 入口 | 规模 |
|---|---|---|---|
| 移动端（Android） | Flutter 3.50 / Dart 3.3+ / Material 3 | `lib/app/app.dart` + `lib/features/*/presentation/pages/`（7 页） | 2795 行 |
| 桌面端（Windows） | Tauri 2 + 单文件 vanilla HTML/CSS/JS | `desktop/ui/index.html` | 670 行 |

CLI 与 MCP 没有 UI，不在本次范围。仓库没有 `ios/` `macos/` `linux/` 目录，别去加。

当前视觉现状：

- **Flutter**：`ColorScheme.fromSeed(seedColor: Colors.blue)` + `useMaterial3: true`，其余全默认；
  无深色模式；无共享组件库；没有设计 token。
- **桌面**：8 个 CSS 变量（`--bg / --panel / --line / --text / --muted / --accent / --danger / --warn`），
  accent `#2196f3`；布局是顶栏 + 三栏；同样没有深色模式。
- 两端配色同源（都是 Material 蓝）但各写一套。改的时候顺手把语义对齐：
  **同一个 token 名，两端取同一个值**。

## 2. 红线

### 2.1 错误文案必须原样上屏（最重要的一条）

Flutter 侧 `lib/core/utils/core_error.dart` 的 `coreErrorMessage()` 把 core 抛出的
`AnyhowException` 剥壳，**返回值就是 core 的原文**。桌面侧对应 `desktop/ui/index.html`
里的 `call()`：`catch (e) → toast(e, true)`，注释写着「core 的错误都是人话，直接抛给用户看，
不做二次包装」。

为什么不能动 —— 这是判据 **J2「领域规则确实来自 core」的唯一证据通道**：

- 文件夹建到第 4 层 → 屏幕必须出现 `参数错误：已达到最大层级限制（3层）`
- 任务建到第 4 层 → 屏幕必须出现 `参数错误：已达到最大层级限制（4层）`

**两个数字不同是故意的**（core 里 `MAX_FOLDER_DEPTH` 与 `MAX_TASK_DEPTH + 1` 本来就是两个值）。
美化时若把它们「统一」成 3 或 4，或者改写成「最多支持三层」，就等于 UI 侧长出了第二份规则
实现 —— 整个架构的立论当场失效。

| | |
|---|---|
| ✅ 允许 | 换容器（SnackBar → 自绘 toast / 顶部横幅 / 带图标）、改配色、改位置、改动画、改停留时长 |
| ❌ 禁止 | 改 `coreErrorMessage()` 的返回逻辑、在它外面拼前后缀、按错误类型映射成人话 |

### 2.2 不许改的文件 / 目录

| 路径 | 原因 |
|---|---|
| `rust/core-note/**` | 领域核心（模型 / 层级 / 级联 / 搜索 / 持久化），两端唯一实现 |
| `rust/src/**` | FFI 边界；真需要改，改完必须跑 `tooling/gen-bindings.sh` 重新生成 |
| `lib/src/rust/**` | 生成代码，手改会被下次生成覆盖 |
| `lib/core/**` | Dart 薄壳 + DI + 错误出口。**这里是「没有第二份规则」的地方** |
| `test/**`、`rust/tests/**` | 契约测试；美化不该逼着它们改，改了就是信号 |
| `g1-runs/**` | 真机测试证据，另一台机器正在往里写 R07 |
| `tooling/**` | 构建与验收脚本 |

### 2.3 桌面端不要引入前端构建链

不要引 React / Vue / Vite / npm 依赖。CI 的桌面端 job 是直接 `cargo build` 后起真实窗口
读 DOM，**没有 npm install 这一步**。当前设计（单文件 vanilla）就是为了「`cargo run` 直接能跑」。
如果确实要拆文件，拆成 `index.html + app.css + app.js` 三件即可，别加打包器。

Flutter 侧同理：能用 Material 自带组件解决的不要新增 pub 依赖。新增依赖会让 CI 重新解析
依赖、也会改动 `pubspec.lock`，属于「为了好看引入风险」。

### 2.4 发现别的问题怎么办

视觉问题随便改。但如果发现的是**规则判断错误**（层级算错、级联删多了、搜索漏了），
不要顺手改 —— 在 PR 描述里列出来。那是 core 的事，改错一处会同时影响三个宿主。

## 3. 可以改的地方

### 3.1 移动端

- `lib/app/app.dart`：整段 `ThemeData` 可以换。建议用显式 `ColorScheme` + `TextTheme` +
  组件主题，而不是 `fromSeed`（种子色生成的色板对中文界面偏灰）。
- `lib/features/*/presentation/pages/*.dart`：布局、间距、字重、圆角、阴影、图标、动效、空状态。
- 可新增 `lib/app/theme/**`（token）与 `lib/shared/widgets/**`（复用组件）。
- 建议加 `darkTheme` + `themeMode: ThemeMode.system`。
- 中文排版：正文 14–15px / 行高 1.6–1.7；标题靠字重区分，不要只靠字号。

### 3.2 桌面端

- `desktop/ui/index.html`，CSS / JS / HTML 都在里面。
- 拆文件可以，前提是改动 `rust/note-plugin/webui/index.html` 后宿主里能正常渲染、
  `frontendDist` 指向仍然正确。
- 桌面端没有前端构建步骤，改完直接 `cargo run` 就能看效果。

### 3.3 层级要看得见，但不要替 core 做判断

文件夹最多 3 层、任务最多 4 层。UI 上应该**看得出层级**（缩进 / 引导线 / 面包屑）。
但不许写「到第 3 层就禁用新建按钮」这种客户端预判 —— **入口一律给出，真超层让 core 拒，
把原文显示出来**。现有代码里这条有注释（`notebook_detail_page.dart`、`todos_page.dart`），
别删。

## 4. 怎么验（全过才算完成）

### 4.1 本机验收

```bash
cd Z:\software\conding\project\repos\LandcNote
bash tooling/verify.sh --fast
```

期望：Rust 测试全绿、ABI 校验有结论、退出码 0 或 2。
退出码 **2** 表示「有项目本机跑不了」，脚本会写明是哪项 —— 那不是失败，但也不能当成通过。

用 `--fast` 是因为本仓库在 SMB 网络盘上，`flutter analyze` 会卡死（脚本里记了这条）。

### 4.2 CI 必须走 PR

`ci.yml` 的 push 触发只监听 `main` 和 `feat/rust-core`。**美化分支直接 push 不会跑任何 CI**，
那时候「没看到红」是假的。做法：

```
push feat/ui-refresh  →  开 PR 到 feat/rust-core  →  等四个 job 全绿
```

四个 job（都对应真实断言，不是空跑）：

| job | 验什么 |
|---|---|
| Rust core 测试 | `cargo test --workspace`、时钟冻结、CLI/MCP 契约逐字节、MCP 官方 SDK |
| 桌面端（真起窗口，读 DOM） | 11 项：CLI 写的数据桌面端看得见 |
| 票据端到端（真控制平面） | 53 项 + 一键部署脚本 |
| Flutter 静态检查 | `flutter analyze --no-fatal-infos` |

### 4.3 文案复核（美化独有的必做项）

桌面端亲手造一次超层：进笔记 → 建到第 4 层文件夹 → 看 toast 是不是 core 原文。
移动端：R07 回来后对照 `g1-runs/R07/evidence/V05-reject.txt`；没回来就至少确认代码里
仍然是 `Text(coreErrorMessage(e))`，没被包一层。

### 4.4 数据不变

美化前后用同一个 `note.json` 打开，条目数、层级、完成状态一致。再交叉读一次：

```bash
cd rust && cargo run -p core-note --example note-ctl -- --db <同一个文件> tasks
```

## 5. 顺序（会影响别人的工作）

- **R07（真机界面层 15 条用例）正在另一台机器上跑**，它抓的是**美化前**的界面。
  不要动 `test/g1-device` 分支，不要动 `g1-runs/`。
- 从 `feat/rust-core` 切 `feat/ui-refresh` 开工。
- 美化合并后，V05 / V09 需要重新确认一次 —— R07 的结论不自动延续到新界面。
  你只要在 PR 里写清「界面结构是否变化、错误文案是否仍由同一个出口渲染」，
  重跑由甲方安排。

## 6. 这台机器的环境

| 项 | 值 |
|---|---|
| 仓库 | `Z:\software\conding\project\repos\LandcNote`（SMB 网络盘） |
| Flutter | `C:\dev\flutter\bin\flutter`（3.50.1 stable，不在 PATH） |
| Rust | `CARGO_HOME=Z:\software\conding\tools\cargo`、`RUSTUP_HOME=Z:\software\conding\tools\sdk\rustup` |
| 桌面端运行 | 装 ① 插件包进 `LandcXiAnHost`，或跑 ② 独立 exe（D124：桌面端≡插件端，界面是 `rust/note-plugin/webui/index.html`） |
| 已知坑 | `flutter analyze` 在 SMB 上卡死；删除走 safe-delete（不进回收站）；写 `.cmd` 必须纯 ASCII |

## 7. 交付

- 分支 `feat/ui-refresh`，PR 到 `feat/rust-core`，**不要自己合并**（由甲方裁决）
- commit 前缀 `style(ui):`
- PR 描述包含：改了哪些文件、两端截图、`verify.sh` 输出、CI 链接、文案复核结果、
  界面结构是否变化

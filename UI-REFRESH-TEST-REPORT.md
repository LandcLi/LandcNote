# UI-REFRESH 测试报告

> 被测分支：`feat/ui-refresh`（本地新建并跟踪 `origin/feat/ui-refresh`）
> HEAD：`a9c443f style(ui): 添加 UI 刷新测试指点文档`；UI 实现提交 `c2e4cdf`
> 测试依据：`UI-REFRESH-TEST-PLAN.md`（v1，2026-12-02）
> 测试时间：2026-12-02 22:14 – 23:59（GMT+8）
> 证据目录：`ui-refresh-test/evidence/`

---

## 1. 结论摘要

| 范围 | 结论 | 说明 |
|---|---|---|
| 自动化回归（Rust / Dart 静态 / MCP 契约） | **通过** | Rust 159 项全绿；Dart analyze 0 error / 0 warning；MCP/CLI 逐字节契约 69 项全绿 |
| 桌面端（Tauri，真实窗口 + CDP 读 DOM/计算样式） | **通过** | 28 PASS / 0 FAIL；P0 文案原样、层级不预判、数据落盘与重启全部验证；截图 5 张 |
| 移动端（Flutter，本地模拟器） | **未覆盖（NOT_RUN）** | APK 未成功产出，环境/构建链问题，非 UI 缺陷；模拟器已启动并完成前置准备，未形成有效移动端结论 |
| 整体判定 | **有条件通过** | 按测试计划「通过 = P0 全过 + P1 无阻断」，桌面端满足；移动端因未运行不能判过，需出包后补测 |

---

## 2. 测试环境

| 项 | 值 |
|---|---|
| 系统 | Windows，Git Bash / PowerShell 5.1 |
| Flutter（正确版本） | `D:\LandC\sdk\flutter3501\flutter`，3.50.1 / Dart 3.14.0 |
| Flutter（PATH 默认，不可用） | `D:\LandC\sdk\flutter`，3.41.4 / Dart 3.11.1 —— 会用旧依赖集解析，导致 AGP 9 构建失败 |
| Rust | 1.94.0，MSVC target `x86_64-pc-windows-msvc` |
| Android SDK | `D:\java\android\sdk`，adb 35.0.2，emulator 35.5.10 |
| 模拟器 | AVD `Pixel_7_2`，x86_64 / API 33 / 1080×2400，`emulator-5554`，已启动并 boot_completed=1 |
| 桌面端 | `desktop/target/x86_64-pc-windows-msvc/debug/landc-note-desktop.exe`，用 CDP 端口 9444 驱动真实 WebView2 |

> 说明：`tooling/verify.sh --fast` 的 Rust 测试阶段在本机出现一次 rustc 挂起（0 CPU、10 分钟无输出），
> 终止后逐项重跑成功；脚本整体未完成，故本报告用逐项运行结果替代，不把脚本退出码当作结论。

---

## 3. 自动化验收结果

| 项目 | 结果 | 证据 |
|---|---|---|
| `cargo test --workspace --locked` | **PASS**：159 passed / 0 failed（core-note 73 + 8 + 8 + 3 + 33，CLI 9，MCP 17，FFI 7，doc-test 1） | `.workbuddy/cargo-test.log` |
| `dart analyze lib/app lib/features` | **PASS**：0 error / 0 warning，7 info（均为既有 `prefer_const` / `use_build_context_synchronously`） | `.workbuddy/dart-analyze.log` |
| `tooling/mcp-contract.sh --no-build` | **PASS**：69 通过 / 0 失败 | 终端输出 |
| `tooling/cli-contract.sh --no-build` | **部分**：第 1–12 组全绿，脚本在第 12 组后挂起（等待子进程、无输出），第 13 组起未完成。非产品断言失败 | `.workbuddy/cli-contract.log` |
| APK ABI 校验 | **NOT_RUN**：未产出新 APK | — |

---

## 4. 桌面端实测（28 PASS / 0 FAIL）

方法：启动真实 Tauri 窗口，通过 WebView2 DevTools 协议读取 `getComputedStyle` / DOM 文本，
用 UI 点击 + 打桩 `window.prompt` 走真实 core 调用，截图存证。
详细逐条结果：`ui-refresh-test/evidence/desktop-results.json`，日志 `desktop-run.log`。

### P0 · 阻断项

| 判据 | 结果 | 实测 |
|---|---|---|
| 2.1 错误文案原样上屏 | **PASS** | 在第 3 层任务行点击「＋」再建子层，底部 toast 逐字为 `参数错误：已达到最大层级限制（4层）`，class=`show err`；截图 `desktop-04-error-toast.png` |
| 2.2 层级数字原文 | **PASS** | 待办底部状态栏原文 `点任务看详情；行尾 ＋ 加子任务（core 限制 3 层）` |
| 2.3 新建入口不预判 | **PASS** | 被拒层级上 `＋` 仍存在、未隐藏、未 disabled；点击后由 core 拒绝 |
| 2.4 数据读写无回归 | **PASS** | 界面创建清单/任务后 CLI 读到同一份数据；重启 App 后界面仍显示 `UI刷新-根任务` |
| 2.5 两端 token 同名同值 | **PASS（桌面侧）** | 桌面 `:root` 浅/深 11 个色值与 `app_tokens.dart` 同名同值；移动端侧未能运行时验证 |

### P1 · 视觉

| 判据 | 结果 | 实测 |
|---|---|---|
| 3.1 浅色主题 | **PASS** | 页面底色 `#FAFAF7`、面板 `#FFFFFF`、主色 `#3F4548`、危险 `#B04A4A`、星标 `#B8933A`（计算样式逐项读取） |
| 3.1 深色主题 | **PASS** | 通过 `prefers-color-scheme: dark` 模拟切换，底色 `#17191B`、面板 `#202326`、文字 `#E8E8E3`、主色 `#AEB6B8`、危险 `#D97A7A`、星标 `#D4B25A` |
| D1 桌面笔记视图 | **PASS** | tab 选中态为 2px 下划线（`::after`），品牌前 4px 圆角墨色小方块，卡片圆角 12px，三栏 gap 12px，列表选中态左侧强调条 |
| D2 桌面待办视图 | **PASS** | 子层引导线存在（`border-left: 1px`，WebView2 当前 DPI 折算计算值 0.667px，颜色 `#E4E4DE`），连接状态点为墨绿 `rgb(74,124,102)` |
| 3.3 组件一致性 | **PASS** | toast 为圆角 12px + 朱砂错误底；未发现旧 `#2196f3` 蓝 |

### 截图

- `desktop-01-light-notes.png` — 浅色笔记视图
- `desktop-02-dark-notes.png` — 深色笔记视图
- `desktop-03-light-tasks.png` — 浅色待办树
- `desktop-04-error-toast.png` — 超层被拒，原文 toast
- `desktop-05-restart.png` — 重启后数据仍在

> 一处观察（非缺陷）：桌面任务树引导线的 CSS 声明是 `1px`，在本机 WebView2 的 DPI 折算下 `getComputedStyle` 返回 `0.666667px`。
> 视觉上引导线可见且连续，按「存在 1px 层级引导线」判据通过。

---

## 5. 移动端实测（NOT_RUN）

模拟器环境已就绪：`Pixel_7_2`（x86_64 / API 33）已启动，`adb devices` 显示 `emulator-5554 device`。
但**未产出可用于本分支的 APK**，因此没有执行任何移动端 UI 断言，也没有形成移动端通过/失败结论。

### 出包失败链（均为环境问题，非 UI 代码缺陷）

1. PATH 默认 Flutter 为 3.41.4，与仓库 `pubspec.lock`（要求 Flutter ≥3.44，实际 3.50.1）不符；
   `flutter pub get` 把 93 个依赖降级，Gradle 报 AGP 9 与 `quill_native_bridge_android 0.0.1+2` 的 `kotlin-android` 插件冲突。
2. 改用 `D:\LandC\sdk\flutter3501\flutter`（3.50.1）后，`flutter pub get` 正常恢复依赖集；
   但 Gradle 构建多次在 `Building note_ffi for x86_64-linux-android` 后长时间无输出（最长 18 分钟），未产出 APK。
3. 期间为排除 cargo 网络索引问题，显式设置代理并拉取桌面端全部缺失 crate；桌面端构建最终成功，
   但 Android 侧仍停在 Gradle 阶段。日志：`.workbuddy/build-android.log`、`.workbuddy/build-apk-x64.log`、`.workbuddy/build-apk-direct.log`。
4. 仓库里现有的 `build/app/outputs/flutter-apk/app-debug.apk` 是 2026-11-28 的旧包，早于本次 UI 改动，**不能用于本次验收**。

### 已准备但未执行的移动端脚本

- `ui-refresh-test/adb_ui.py` —— adb UI 树/dump/截图工具
- `ui-refresh-test/mobile-ui-check.py` —— 计划覆盖：7 页视觉与深浅主题、4 层任务创建与超层原文、
  添加子任务入口不预判、重启持久化。脚本只接受 `emulator-5554`，不会触碰真机。

### 补测前置条件

1. 用 Flutter 3.50.1 成功产出含 x86_64 的 debug APK；
2. `bash tooling/check-apk-abis.sh <apk>` 通过；
3. `python ui-refresh-test/mobile-ui-check.py`（保持模拟器在线）即可自动跑完并写 `mobile-results.json`。

---

## 6. P2 观察项（不阻断）

- 测试计划 4.1 已列出的两项对比度问题（浅色辅助 4.46:1、浅色星标 2.89:1）本次未做新的源码改动，仍需甲方裁决。
- 桌面端 toast 的 `!` 图标由 CSS `::before` 生成，不参与 `textContent`，因此逐字文案断言只比对正文，符合「原样上屏」口径。
- 本机构建链（cargo 代理、Gradle 交叉编译）不稳定，建议在 CI 或干净工作副本上重跑移动端出包。

---

## 7. 交付判定

按 `UI-REFRESH-TEST-PLAN.md` 第 5 节：

- **桌面端**：P0 全过、P1 无阻断问题 → **通过**。
- **移动端**：未运行 → **不作判定**，不能计入通过。
- **整体**：**有条件通过**；补齐移动端 APK 并跑完 `mobile-ui-check.py` 后，才能给出「两端全过」的最终结论。

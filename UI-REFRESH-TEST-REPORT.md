# UI 刷新 · 双端测试报告

> **2026-12-14 注（D124）**：`desktop/`（Tauri 独立壳）已删除 —— **桌面端 ≡ 插件端**，
> 界面只有一份 `rust/note-plugin/webui/index.html`（宿主 webview 里跑，独立窗口三栏 / 底部面板单栏）。
> 本文以下记录的是当时的形态；凡提到 `desktop/ui/index.html` 或 `landc-note-desktop.exe` 的地方，
> 现在分别对应那份 webui 与「XiAnHost + 内嵌 note」的 ②形态产物。

> 分支 `feat/ui-refresh` · 被测代码 HEAD `b83bf68` · 依据 `UI-REFRESH-TEST-PLAN.md` **v2**（2026-12-03，含 r4 增补的「危险色出现位置」判据）
> 测试时间：v3 轮 2026-12-03 20:05–21:50；**v4 复测轮 2026-12-04 07:26–07:40**（GMT+8）· 报告版本 **v4（修复复验轮）**
>
> v3 → v4 的变化：被测代码前进到 `b83bf68`（修 D1/D3/D4），桌面端 exe 按新 `ui/index.html` 重出、移动端用新 APK 重装，逐项复验上一轮的 4 处偏差。
> 结论：**D1/D3/D4 已修复并复验通过；D2 未修复，且经本轮定位，v3 报告的「位置」与开发侧的「已证伪」都指向了错误文件 —— 真正生效的代码在 `notes_page.dart`。**
>
> **v5 补验（2026-12-04）：** `b9aab37` 修了 D2，但没有重跑本报告的实测，`evidence/mobile-results.json` 里的 `M-SEARCH-NOTE-ICON FAIL` 仍是 `b83bf68` 的旧记录。已补一轮 **widget 级**复验并做变异验证，见 **§0.3**；**像素级未重跑**，原因与待补条件也写在那一节。下面 §0–§9 的 v4 数据保持原样，不做改写。

---

## 0. 结论摘要

| 范围 | 项数 | PASS | FAIL | INFO | 判定 |
|---|---:|---:|---:|---:|---|
| 桌面端（Tauri 真实窗口 + CDP） | 72 | 72 | 0 | 0 | **通过（含 D3 复验）** |
| 移动端（Android 模拟器 + 像素取色） | 54 | 51 | 1 | 2 | 有条件通过（仅剩 D2） |
| 两端 token 同名同值（静态比对） | 22 | 22 | 0 | 0 | 通过 |
| **合计** | **148** | **145** | **1** | **2** | — |

**总体判定：P0 五项仍全部通过，无回归；上一轮 4 处 P1 偏差中 3 处已修好（含开发侧主动多修的任务编辑页），剩 D2 一处未修。**

### 0.1 上一轮 4 处偏差的复验结果

| # | 位置 | 上一轮实测 | 本轮实测 | 判定 |
|---|---|---|---|---|
| D1 | 移动端 · 删除确认对话框 | `#F44336`（Material 纯红） | **`#B04A4A`** | 已修复 |
| D2 | 移动端 · 搜索结果笔记图标 | `#73756F`（muted） | **`#73756F`（无变化）** | **未修复** |
| D3 | 桌面端 · 错误 toast 圆角 | `12px` | **`8px`** | 已修复 |
| D4 | 移动端 · 笔记编辑页删除图标 | `#24262A`（正文色） | **`#B04A4A`** | 已修复 |

### 0.2 本轮新增覆盖的 4 项（对应修复引入的新行为）

| 项 | 期望 | 实测 | 判定 |
|---|---|---|---|
| 任务编辑页 AppBar 删除图标（D4 同款页面，上一轮漏测） | `danger` | `#B04A4A`（658 像素） | PASS |
| 笔记编辑页收藏星标 · 未收藏 | 中性（不暗金） | `#24262A` | PASS |
| 笔记编辑页收藏星标 · 已收藏 | `tertiary` | `#B8933A`（907 像素） | PASS |
| 清单管理 · 行内删除图标（判据③「保持中性」） | 非 `danger` | `#737371` ×2 | PASS |

> 最后一项是本轮特意加的「反向断言」：开发侧把危险色铺到编辑页时，最容易顺手把清单管理里每行一个的删除图标也染红（五个清单五个红点）。实测两个行内图标仍为中性灰，符合文档新增的判据③。

### 0.3 v5 补验 · D2（2026-12-04 13:40 前后，widget 级）

**为什么有这一节**：v4 报告的被测点是 `b83bf68`，此后 `b9aab37` 修了 D2，但**没有再跑本报告的双端实测**。于是 `ui-refresh-test/evidence/mobile-results.json` 里那条 `M-SEARCH-NOTE-ICON FAIL` 至今仍是 `b83bf68` 的旧记录 —— 它既不能证明修复无效，也不能证明修复有效。这个空档必须补，否则合并进主干的是一份自相矛盾的证据。

**复验方式改为 widget 级，而不是重跑像素**：本机重出 APK 受阻于两个环境问题（与代码无关）——

1. `flutter pub get` 报 `Building with plugins requires symlink support. Please enable Developer Mode`，本机开发者模式未开，改注册表需要管理员权限；
2. 改走本地盘 `--no-pub` 增量构建时，C 盘仅剩 2.2 GB，装不下构建产物；在 Z 盘构建则踩 Gradle 9 的路径塌陷（`implicit dependency on ':app:compileFlutterBuildDebug'`），即 `tooling/build-apk.sh` 注释里记的那条老坑。

**新增护栏** `test/ui_refresh_search_icon_test.dart`（3 条，跑法 `flutter test --no-pub test/ui_refresh_search_icon_test.dart`）：

| 用例 | 覆盖的代码副本 | 期望 | 结果 |
|---|---|---|---|
| 浅色 · 搜索结果图标 | `notes_page._buildSearchResults` | `primary` = `#3F4548` | PASS |
| 深色 · 搜索结果图标 | 同上 | `primary` = `#AEB6B8` | PASS |
| 笔记本内搜索图标 | `notebook_detail_page._buildSearchResults` | `primary` = `#3F4548` | PASS |

这三条测的是**运行路径**而非机制：pump 的是真实路由页 `NotesPage` / `NotebookDetailPage`，经真实的点搜索图标 → `enterText` → 结果渲染，直接读 `Icon.color`。上一轮 D2 误判的教训正是「在零引用死代码里看到显式 primary 就当已修好」，所以这里刻意不复用 `search_page.dart`。

**变异验证**（绿不算证据，必须证明断言会红）：

| 变异 | 期望变红的用例 | 实测 |
|---|---|---|
| `notes_page` 搜索图标 `primary` → `onSurfaceVariant` | 浅色 / 深色两条 | 两条均红：实际 `#73756F` / `#94968F`（即 muted），正是 D2 症状 |
| `notebook_detail_page` 同处改 `onSurfaceVariant` | 仅笔记本那条 | 仅第三条红，另两条仍绿 |

第二个变异同时证明三条断言**彼此独立**，不是一条过了就带着其他过。

**未覆盖的部分（如实标注）**：像素级（`adb exec-out screencap` 取 raw RGBA 比对）**没有重跑**。widget 级能确定 `Icon.color` 的取值与代码路径，但证明不了「渲染出来的像素确实落在那 4 个码点上」（例如被父级 `IconTheme` 覆盖、或抗锯齿混色）。上一轮 D1/D4 是用像素证过的，D2 这一条目前只有 widget 级证据。待开发者模式开启、C 盘腾出空间后，按 `ui-refresh-test/mobile-ui-check.py` 重跑一轮并把 `mobile-results.json` 更新为 `b9aab37` 之后的真实记录，这条空档才算闭合。

---

## 1. 测试对象与环境

| 项 | 值 |
|---|---|
| 代码 | `feat/ui-refresh`，被测 HEAD `b83bf68`（"修掉测试报告 D1/D3/D4 三处 P1 偏差"），工作区干净 |
| 相对上一轮测试点 | `ce8aeb8` → `b83bf68`，7 个文件、+51/−8 行（5 个 dart 页面 + `desktop/ui/index.html` + 测试文档） |
| 移动包 | `build/app/outputs/flutter-apk/app-debug.apk`，12-03 23:44，135 289 671 B，sha1 `f173138f…` |
| 桌面包 | 按新 `ui/index.html` **重出**：`tooling/build-desktop.ps1`（debug，MSVC），产物 12-04 07:27:56，13.5 MB |
| 模拟器 | AVD `Pixel_7_2`，x86_64 / API 33 / 1080×2400 |
| 系统缩放 | Windows 桌面 150%（CSS px → 布局 px 折算见 §6） |

**关于「包是否含本次提交」**：这不是空口假设 —— 本轮的 D1/D4 断言**正是**该提交的改动点，二者从 `#F44336`/`#24262A` 变为 `#B04A4A` 即为包内含该提交的直接证据。这条也用于判定 D2（见 §4）。

### 1.1 方法（与上一轮一致，便于逐项对比）

- **桌面**：CDP `Runtime.evaluate` 读 `getComputedStyle`，拿 token 与元素计算值，不靠肉眼。
- **移动**：`adb exec-out screencap` 取 **raw RGBA** 直读像素（不经 PNG 解码、无压缩失真），同一帧既落 PNG 证据又取色；结构/文案用 `uiautomator dump`。
- **两端一致性**：静态解析 `index.html` 的 `:root` 与 `app_tokens.dart` 的 `static const` 逐项比对。
- **数据**：core 自己的 CLI 生成 `seed.json`（优先级 4 档 + 逾期 + 完成态 + 3 层任务 + 2 篇笔记 + 两级文件夹 + 文件夹内笔记），经 `run-as` 注入 debug 包，两端读同一份 core 数据。

本轮沿用且仍然关键的三个判据（均带反向对照，避免「怎么测都过」）：

- **完成态删除线**：算「每行非背景连续像素的最长段」，删除线 110px ≫ 笔画横画 44px（比值 2.50）；未完成对照 0/0。
- **滑动删除不真删**：`input motionevent DOWN → MOVE…` 分步按住，中途截图后 `MOVE` 回原位再 `UP`。
- **200% 字体**：`font_scale 2.0` + 重启 + logcat `overflow` + 量 chip 文字右留白（正常 ~45px，被裁 0px）。

---

## 2. P0 · 逐条结论（全部通过，无回归）

### 2.1 错误文案原样上屏 —— 通过

| 端 | 触发 | 实测原文 | 证据 |
|---|---|---|---|
| 桌面 | 第 3 层任务行尾 ＋ 建第 4 层 | `参数错误：已达到最大层级限制（4层）` | `desktop-06-error-toast.png` |
| 移动 | 同上，保存后 | `参数错误：已达到最大层级限制（4层）` | `mobile-05-error-snackbar.png` |
| 移动（附加） | 退出被拒的新建页 | 对话框正文同为上述原文 | 过程记录 |

- 桌面 toast：`class="show err"`，底 `#B04A4A`、字 `#FFFFFF`、带圆形感叹号图标。
- 移动 SnackBar：朱砂色像素 **13 082 个**、bbox `(42,1365)–(1041,1488)`、文字 `#FFFFFF`。
- 两端逐字一致（含全角括号与阿拉伯数字 `4`）；本轮该提交未触碰文案出口，实测仍逐字相等 —— 与提交信息「错误文案出口未动」相符。

### 2.2 层级数字原文 —— 通过

- 桌面待办底部状态栏逐字：`点任务看详情；行尾 ＋ 加子任务（core 限制 3 层）`。
- 实测 core 行为：可建 **3 层**，第 4 层被拒、文案报「（4层）」。
- 与简报 §2.1 一致 —— `MAX_FOLDER_DEPTH` 与 `MAX_TASK_DEPTH + 1` 本就是两个值，**文案报 4 层是设计，不是缺陷**。

### 2.3 新建入口不预判 —— 通过（两端）

- 桌面：最深一行（第 3 层）的 ＋ `存在=true / 隐藏=false / 禁用=false`，点击后由 core 拒绝。
- 移动：第 3 层任务的「显示菜单 → 添加子任务」仍可见、可点，保存时才被 core 拒绝。

### 2.4 数据读写无回归 —— 通过（两端）

- 桌面：界面写入后 CLI 立即读到；杀进程重启后界面仍显示。
- 移动：force-stop 重启后任务数据仍在（`M-RESTART-PERSIST`）。

### 2.5 两端 token 同名同值 —— 通过 22/22

本轮改动只涉及取色来源（`Colors.red` → `colorScheme.error`），未改 token 定义，静态比对仍逐字节相等：

```
bg #FAFAF7/#17191B   panel #FFFFFF/#202326   line #E4E4DE/#34383C
text #24262A/#E8E8E3 muted #73756F/#94968F   accent #3F4548/#AEB6B8
accent-soft #E8E8E3/#2A2F31   danger #B04A4A/#D97A7A
favorite #B8933A/#D4B25A      success #4A7C66/#7FB39A   warn #B07D3A/#D4A25A
```

---

## 3. P1 · 视觉实测

### 3.1 桌面端（CDP 计算样式，非目测）

| 元素 | 期望 | 实测 |
|---|---|---|
| 页面底 / 列面板 / 边框 | `#FAFAF7` / `#FFFFFF` / `#E4E4DE` | 一致 |
| 列面板圆角 / 三栏间距 | 12 / 12px | 12px / 12px |
| 品牌方块 | 16×16、r4、`accent` | 16×16、r4、`#3F4548` |
| 选中 tab | `accent` w600 + 2px 下划线 | `#3F4548` w600 + 2px `#3F4548` |
| 连接状态点 | 6px、`success` | 6×6、`#4A7C66` |
| 列头 / 分割线 | w600 / 1px `line` | 600 / 1px（DPI 折算 0.667） |
| 列表辅助文字 | `muted` 12px | `#73756F` 12px |
| 笔记项选中 | `accent-soft` 底 + 3px `accent` 竖条 + 标题 `accent` w600 | 全部一致 |
| 任务行选中 | `accent-soft` 底 + 3px `accent` 竖条 | 一致 |
| 优先级标签 紧急/高/低 | `danger` / `warn` / `muted` | `#B04A4A` / `#B07D3A` / `#73756F` |
| 逾期时间 | `danger` | `#B04A4A` |
| 主按钮 | `accent` 底、`bg` 字、r8 | `#3F4548` / `#FAFAF7` / 8px |
| 任务树引导线 | 仅子层、1px `line` | 子层有、顶层无、`#E4E4DE` |
| **错误 toast 圆角（D3 复验）** | **8px** | **`8px`**（上轮 12px） |
| 深色笔记/任务选中 | `accent-soft` 底 + 3px `accent` 竖条 + 标题 `accent` w600 | `#2A2F31` / 2.67px `#AEB6B8` / `#AEB6B8` w600 |
| 深色主按钮 | `accent` 底、`bg` 字 | `#AEB6B8` 底 / `#17191B` 字 |

### 3.2 移动端（raw 像素取色）

| 元素 | 期望（浅/深） | 实测（浅/深） |
|---|---|---|
| 页面底 | `#FAFAF7` / `#17191B` | 一致 |
| 顶栏、底栏 | `#FFFFFF` / `#202326` | 一致 |
| 「最近文档」标题 / 文档副标题 | `accent` / `muted` | `#3F4548` / `#73756F` |
| 优先级旗标 高/中/低/无 | `danger`/`tertiary`/`accent`/不显示 | `#B04A4A`/`#B8933A`/`#3F4548`/无（浅）<br>`#D97A7A`/`#D4B25A`/`#AEB6B8`/无（深） |
| 逾期文字 | `danger` | `#B04A4A` / `#D97A7A` |
| 任务树子层引导线 | 1px `outlineVariant` | `#E4E4DE`（贴屏幕左缘 x=1–3） |
| 父任务信息条底 | `primaryContainer` | `#E8E8E3` |
| 设置分区标题 / 清除数据图标 | `accent` / `danger` | `#3F4548` / `#B04A4A`（浅）<br>`#AEB6B8` / `#D97A7A`（深） |
| 完成态任务文字 | `muted` + 删除线 | `#73756F`，删除线 110px / 次长 44px（2.50）；对照 0/0 |
| 滑动删除背景 / 图标 | `danger` 底、图标白 | `#B04A4A`（45 085 像素）、白列 31 列 |
| 文件夹图标（父/子） | `tertiary` | `#B8933A` / `#B8933A` |
| 文件夹树引导线 | 仅子层、`outlineVariant` | 顶层 0 像素；子层与第三层 x=1–3 命中 `#E4E4DE` |
| **笔记编辑页删除图标（D4 复验）** | `danger` | **`#B04A4A`**（658 像素） |
| **任务编辑页删除图标（本轮新增）** | `danger` | **`#B04A4A`**（658 像素） |
| **编辑页星标 · 未收藏 / 已收藏** | 中性 / `tertiary` | **`#24262A` / `#B8933A`**（907 像素） |
| **清单管理行内删除图标** | 中性（非 `danger`） | **`#737371` ×2** |
| **删除确认按钮文字（D1 复验）** | `danger` | **`#B04A4A`** |
| 搜索结果笔记图标（D2） | `primary` | **`#73756F`（未修）** |
| 200% 系统字体 | 不崩、不溢出、可读 | 无 overflow、黄色警戒 0；标题完整；筛选 chip 被裁到「已」，横滑后留白 0→45px |

### 3.3 落空的旧配色

全项目扫描 `Colors.{red,blue,green,amber,…}`：上一轮命中的 3 处 `Colors.red` **本轮已清零**（`notes_page.dart`、`notebook_detail_page.dart` ×2 全改为 `colorScheme.error`），仅剩 `_parseColor` 解析用户数据失败时的兜底 `Colors.blue`，不属 UI token。

> 但 D4 的教训仍成立：D4 与 D2 都**不是**硬编码旧色，扫 `Colors.*` 一律扫不出来 —— 它们是「该上色却没上色」。这类只能靠元素级取色发现。

---

## 4. 缺陷清单

### D1 · 删除确认按钮 Material 纯红 —— **已修复，复验通过**

- 位置：`notebook_detail_page.dart`（删除分组 / 删除笔记）、`notes_page.dart`（删除笔记本），三处 `Colors.red` → `colorScheme.error`。
- 本轮实测：对话框「删除」按钮文字 **`#B04A4A`**（上轮 `#F44336`）。`mobile-07-delete-dialog-light.png` 已覆盖为重测后的新帧。
- 深色未单独取色（同一 `colorScheme.error` 解析到 `#D97A7A`，token 比对已确认）。

### D2 · 搜索结果笔记图标仍是 muted（P1）—— **未修复；且上一轮的定位与开发侧的反驳都错了**

**实测（本轮，新包）**：搜索「UI」→ 三条结果，笔记图标 `#73756F`，与上轮完全一致。期望 `primary` `#3F4548`。

**为什么这不是「包不对」**：开发侧 `b83bf68` 的提交信息称「widget 实测证明 `ListTile` 不会覆盖 `Icon` 的显式 `color`，判定为被测包与分支源码不一致」。这个推断不成立 —— 本轮的 D1/D4 断言恰是该提交的改动点，二者都已从错色变为 `#B04A4A`，**说明这个 APK 就是该提交构建的**。同一包里 D1/D4 生效、D2 不生效，只能说明 D2 的改动根本不在运行路径上。

**真正的原因（本轮定位）**：仓库里有**两份**搜索实现，跑的这份没有显式颜色。

| 文件 | 状态 | 图标写法 | 实际渲染 |
|---|---|---|---|
| `lib/features/search/presentation/pages/search_page.dart:126-131`（**2026-12-04 已删除**） | **死代码**：`class SearchPage` 在 `lib/`、`test/` 中零引用（`grep -rn "SearchPage" lib test` 只命中自身 4 行；`grep -rn "features/search"` 无任何 import） | `color: result.type == 'note' ? primary : tertiary` | 永远不会被渲染 |
| `lib/features/notes/presentation/pages/notes_page.dart:104` | **实际在跑**：笔记页 AppBar 的放大镜 `_toggleSearch()` → `_isSearching` 时 body 换成 `_buildSearchResults()` | `leading: const Icon(Icons.description_outlined)` —— **没有 color** | `ListTile` 的默认 `IconTheme`（`onSurfaceVariant`）= `#73756F` |

**证据链（三条独立、互相印证）**：

1. **代码**：`notes_page.dart:104` 无 `color` 参数；`SearchPage` 无任何引用点，是死代码。开发侧看到的「显式 primary」确实存在于源码里 —— 但在一个永远不会被构建到界面上的类里。
2. **UI 结构**：`mobile-08-search-light.png` 里结果行的副标题是 `默认笔记本 · 水墨丹青 正文A`，对应 `notes_page.dart` 的 `'${notebook?.name ?? ''} · ${doc.getPreview(50)}'`；`SearchPage` 的副标题只有 `preview`，且**右侧有日期 trailing**（`今天`/`N天前`）。截图里既没有日期、副标题又带笔记本名 —— 只能是 `notes_page` 那份。
3. **容器**：截图顶部是**笔记页 AppBar 原位换成输入框**（右侧仍是「新建笔记本」文件夹图标），而 `SearchPage` 是独立路由页、AppBar 标题为「搜索」。这也与测试脚本「在笔记页 AppBar 右侧 (894,210) 点放大镜」的路径一致。

**修复建议（二选一，别在死代码上改）**：

- **最小改动**：`notes_page.dart:104` → `leading: Icon(Icons.description_outlined, color: Theme.of(context).colorScheme.primary)`。
- **结构选项**：`features/search/` 整个模块目前不可达。要么把笔记页搜索接到 `SearchPage`（附带获得「任务结果也能搜」的能力，但会改变现有交互），要么直接删除该模块。**在决定之前，任何对 `search_page.dart` 的改色都验证不到。**
  **2026-12-04 处置：选「删除」** —— 页面与它的 `SearchService` 一并移除，`injection.dart` 的注册同步清掉（理由见 §5 第 2 条）。

**顺带**：同一处 `ListTile` 也让「笔记本内的笔记行图标」是 muted（§7.3），文档 §3.3 未规定该处，故只记 INFO；若确认「所有笔记行图标统一 `primary`」，可一并处理。

### D3 · 桌面错误 toast 圆角 12px —— **已修复，复验通过**

- 位置：`desktop/ui/index.html` `#toast` 由 `var(--radius-lg)`(12px) 改 `var(--radius)`(8px)。
- 本轮实测：`border-top-left-radius = 8px`（CDP 计算样式），与移动端 SnackBar 一致。
- 复验前提：exe 必须重出 —— Tauri 在 `generate_context!` 期把 `ui/` 内联进二进制，只改 HTML 不重编 exe 仍是旧界面。本轮已 `build-desktop.ps1` 重出（产物时间 07:27:56 晚于提交 23:34）。

### D4 · 编辑页删除图标是正文色 —— **已修复（并多修了同款页面）**

- 位置：`note_detail_page.dart:131` 与 `task_detail_page.dart:75` 的 `Icon(Icons.delete_outline)` → `color: colorScheme.error`。
- 本轮实测：笔记编辑页 `#B04A4A`、**任务编辑页 `#B04A4A`**（本轮新增断言，上一轮漏测）。
- 附带改动复验：笔记编辑页星标「已收藏」由恒为墨色改为 `tertiary`，实测点一下后 `#B8933A`；未收藏回落 `#24262A`（中性）。
- 反向断言：清单管理弹窗里两个行内删除图标仍为中性的 `#737371`，未因「删除就该红」而泛化 —— 符合文档新增判据③。

---

## 5. 待裁决 / 需知会

1. **D2 的归属**：本轮结论是「`notes_page.dart` 的搜索实现没上色」，与开发侧「源码是对的、包不对」的判断冲突。建议以本报告 §4 的三条证据链为准复核；若坚持原判断，需要给出「该 APK 不含 b83bf68」的反证 —— 但 D1/D4 同包生效已构成反证。
2. **`features/search/` 是死代码**（P2，非本报告判定范围）：建议明确去留。一个不可达的模块留在仓库里，会让后续所有「改搜索样式」的验证都落在空处。**2026-12-04 已删除**（`search_page.dart` + `search_service.dart` + `injection.dart` 里的注册），`flutter test` 12 条仍全绿。删掉的是不可达代码，「笔记页内联搜索」与「任务页内联搜索」两处实际实现未动；将来要恢复统一搜索，从 git 历史取回即可。
3. **层级语义**（非缺陷）：core 允许 3 层、第 4 层被拒、文案报「（4层）」。文档 §2.1「任务侧 4 层」按字面易读成「可建 4 层」，建议补一句「任务侧最多 3 层，第 4 层触发拒绝」。
4. **对比度**：文档 §4.1 的 11 组数值独立复算一致；仅建议值 `#A9822E` 实测 3.55:1（文档 3.39:1），仍 ≥3:1。浅色 `muted` 4.46:1 与星标 2.89:1 两项仍待裁决（P2，不阻断）。
5. **笔记本图标色**来自用户数据（`#2196F3`），按文档 §3.7 不作 token 判定（INFO）。

---

## 6. 一处测量口径说明

桌面 WebView2 在 150% 系统缩放下把 CSS px 折算成布局 px：`1px → 0.667`、`3px → 2.667`。判据为「非零且不超过声明值」，detail 里保留实测值 —— 源码声明仍是 1px/3px，视觉为细线，非缺陷。圆角不受影响（`8px` 原样读到），故 D3 的复验是严格相等判定。

---

## 7. 覆盖边界

### 7.1 上一轮「未覆盖 6 项」的当前状态

| 项 | 状态 |
|---|---|
| 完成态「muted + 删除线」 | 已覆盖（PASS，含反向对照） |
| 滑动删除背景 `danger` | 已覆盖（PASS，含「回弹不误删」） |
| 文件夹图标 `tertiary` + 层级线 | 已覆盖（PASS） |
| 笔记编辑页删除按钮 | 已覆盖（本轮 PASS） |
| 200% 字体 | 已覆盖（PASS，附 chip 截断提示） |
| 桌面深色选中态 | 已覆盖（PASS） |

### 7.2 仍未覆盖（2 项，均为客观受限）

| 项 | 原因 |
|---|---|
| 真机（非模拟器）行为 | 按指令限定模拟器；真机需单独窗口 |
| APK 与其构建源码的二进制一致性 | 包由甲方构建，本机 cargokit 交叉编译反复挂起、产不出包，无法自建包逐字节比对；本轮以「D1/D4 行为生效」间接证明包内容 |

### 7.3 顺带发现（未列为缺陷）

- **笔记本内的笔记行图标是 `#73756F`**，与 D2 同因（`notes_page.dart:104` 同一个 `const Icon` 被两处列表复用），但文档 §3.3 只规定「搜索结果」「文件夹图标」，只记 INFO。
- **完成态任务在「全部」筛选下也显示**，行为正常，与文档 §3.4 无冲突。
- **收藏星标未收藏态实测 `#24262A`（正文色）**，文档写的是「回退 `muted`」。因 `Icon(color: null)` 走 `AppBar` 的 `IconTheme` 而非 `onSurfaceVariant`，比文档预期深一档。不影响「未收藏不能是暗金」的判据，故判 PASS；如需严格对齐 `muted`，需显式给中性色。

---

## 8. 复跑方式

```bash
# 桌面端（改了 ui/index.html 必须先用 build-desktop.ps1 重出 exe，否则读的是旧内联资源）
powershell -NoProfile -ExecutionPolicy Bypass -File tooling/build-desktop.ps1
node ui-refresh-test/desktop-ui-check.mjs

# 移动端（需要模拟器在线）；自动装包、注入 seed、逐页取色
python ui-refresh-test/mobile-ui-check.py

# 重新生成 seed（CLI 造任务/笔记 + patch 补文件夹与完成态）
python ui-refresh-test/gen_seed.py

# 两端 token 静态比对
python ui-refresh-test/token-parity.py
```

三份脚本都会输出 `[PASS]/[FAIL]/[INFO]` 明细并写 `evidence/*-results.json`；退出码 0 = 无 FAIL。

---

## 9. 附录 · 证据清单

`ui-refresh-test/evidence/`

```
desktop-01-light-notes.png        浅色 token + 布局
desktop-02-dark-notes.png         深色 token
desktop-02b-dark-selected.png     深色笔记选中态
desktop-03-light-tasks.png        待办：优先级标签 / 逾期
desktop-04-light-selected.png     浅色选中态 + 主按钮
desktop-04b-dark-selected.png     深色任务行选中 + 主按钮
desktop-05-light-tree.png         三层树 + 引导线
desktop-06-error-toast.png        越界 toast 原文 + r8 圆角（D3 复验）
desktop-07-restart.png            重启持久化
mobile-01-notes-light.png         笔记首页（bg/panel/标题/副标题）
mobile-02-todos-light.png         待办 4 档旗标 + 逾期
mobile-03-tree-light.png          三层展开 + 引导线
mobile-04-task-detail-light.png   父任务信息条
mobile-05-error-snackbar.png      SnackBar 原文 + 朱砂底
mobile-06-settings-light.png      设置页分区标题 / 危险项
mobile-07-delete-dialog-light.png 删除对话框（D1 复验：现为 #B04A4A）
mobile-08-search-light.png        搜索结果图标（**该帧属 `b83bf68`，D2 未修状态**；修复后见 §0.3，像素图未重出）
mobile-09-settings-dark.png       深色设置页
mobile-10-todos-dark.png          深色 4 档旗标
mobile-11-restart.png             重启持久化
mobile-12-folder-light.png        文件夹图标 tertiary + 子层引导线
mobile-13-folder-tree-light.png   三层文件夹树
mobile-14-done-light.png          完成态 muted + 删除线
mobile-15-swipe-delete-light.png  滑动删除背景与白色图标
mobile-16-editor-delete-light.png 笔记编辑页删除图标（D4 复验：现为 #B04A4A）
mobile-17-fontscale200-notes.png  200% 字体 · 笔记首页
mobile-18-fontscale200-todos.png  200% 字体 · 待办页，chip 只剩「已」
mobile-19-fontscale200-filter-scrolled.png  200% 字体 · 横滑后 chip 完整
mobile-20-task-editor-delete-light.png      任务编辑页删除图标（新增）
mobile-21-list-manager-light.png           清单管理：行内删除保持中性（新增）
mobile-23-editor-star-light.png            编辑页已收藏星标（新增）
desktop-results.json / mobile-results.json / token-parity.json   逐项结果
desktop-run.log / mobile-run.log                                 运行日志
seed.json                                                        本轮同构数据
```

`ui-refresh-test/evidence-r1/` 是 v2 轮的桌面证据（5 张 PNG + `desktop-results.json`），已被本轮 `evidence/` 取代，**判定一律看 `evidence/`，不看 `evidence-r1/`**；保留它只为 git 历史可回溯，删掉会让 `adb57c5` 这一轮的记录失去落点。

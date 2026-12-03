# UI 刷新 · 双端测试报告

> 分支 `feat/ui-refresh` · HEAD `ce8aeb8` · 依据 `UI-REFRESH-TEST-PLAN.md` **v2**（2026-12-03）
> 测试时间：2026-12-03 20:05 – 21:50（GMT+8）· 报告版本 **v3（含补测轮）**
>
> v2 → v3 的变化：把 v2 报告 §7 中「未覆盖」的 6 项全部补齐（完成态删除线、滑动删除、文件夹图标与层级线、编辑页删除按钮、200% 字体、桌面深色选中态），其中**新发现 1 处缺陷 D4**。

---

## 0. 结论摘要

| 范围 | 项数 | PASS | FAIL | INFO | 判定 |
|---|---:|---:|---:|---:|---|
| 桌面端（Tauri 真实窗口 + CDP） | 72 | 71 | 1 | 0 | 通过（1 项 P1 偏差） |
| 移动端（Android 模拟器 + 像素取色） | 50 | 45 | 3 | 2 | 有条件通过（3 项 P1 偏差） |
| 两端 token 同名同值（静态比对） | 22 | 22 | 0 | 0 | 通过 |
| **合计** | **144** | **138** | **4** | **2** | — |

**总体判定：P0 五项全部通过；P1 视觉总体符合「水墨丹青」，发现 4 处非阻断偏差（均为局部元素，不涉及布局/逻辑/文案）。**

四处偏差：

| # | 位置 | 现象 | 严重程度 |
|---|---|---|---|
| D1 | 移动端 · 删除确认对话框（笔记本/分组/笔记三处） | 「删除」按钮文字 `#F44336`（Material 纯红），文档要求 `danger` | P1 |
| D2 | 移动端 · 搜索结果 | 笔记结果图标渲染为 `muted`，文档要求 `primary` | P1 |
| D3 | 桌面端 · 错误 toast | 圆角 `12px`，文档要求 `8px`；移动端 SnackBar 为 `8px`，两端不一致 | P1 |
| D4 | 移动端 · 笔记编辑页 | AppBar 删除图标 `#24262A`（正文色），文档 §3.1 要求 `danger`（**补测轮新增**） | P1 |

> D1 与 D4 是同一语义（删除入口）上的两处不同成因：D1 硬编码了 `Colors.red`，D4 压根没给颜色（走默认 `IconTheme`）。修的时候建议一起改，否则只改一处会留下「列表页朱砂、编辑页墨黑」的不一致。


---

## 1. 测试对象与环境

| 项 | 值 |
|---|---|
| 代码 | `feat/ui-refresh`，HEAD `ce8aeb8`（含 `9889d2c` 的 `onSurfaceVariant` 修复） |
| 本轮 diff | 相对上一轮测试点 `8ce6cb5` 只差 2 个文件：`app_tokens.dart`（+2 行 `onSurfaceVariant`）、测试文档 |
| 移动包 | `build/app/outputs/flutter-apk/app-debug.apk`，12-03 14:39，135 MB，sha1 `7e315bc7…`，含 `arm64-v8a` + `x86_64` |
| 桌面包 | `desktop/target/x86_64-pc-windows-msvc/debug/landc-note-desktop.exe` |
| 模拟器 | AVD `Pixel_7_2`，x86_64 / API 33 / 1080×2400 |
| 系统缩放 | Windows 桌面 150%（影响 CSS px → 布局 px，见 §6 说明） |

### 1.1 方法（与上一轮的区别）

上一轮只做结构/文案断言；本轮按 v2 文档补齐**元素级色值**，并改用可复现的判定手段：

- **桌面**：CDP `Runtime.evaluate` 读 `getComputedStyle`，直接拿到 token 与元素计算值（不靠肉眼）。
- **移动**：`adb exec-out screencap` 取 **raw RGBA** 直读像素（不经 PNG 解码、无压缩失真），同一帧内既落 PNG 证据又取色；结构/文案用 `uiautomator dump`。
- **两端一致性**：静态解析 `index.html` 的 `:root` 与 `app_tokens.dart` 的 `static const`，逐项比对（不依赖运行时）。
- **对比度**：按 WCAG 公式独立复算，核对文档 §4.1 的 11 组数值。

数据不靠手点：用 core 自己的 CLI 生成 `seed.json`（优先级 4 档 + 逾期 + 完成态 + 3 层任务 + 2 篇笔记 + 两级文件夹 + 文件夹内笔记），经 `run-as` 注入 debug 包，保证两端读的是**同一份 core 数据**。

补测轮新增的手段：

- **完成态删除线**：不靠肉眼，用「每行非背景连续像素的最长段」判定 —— 删除线是一条横跨标题的直线，长度（110px）显著大于任何笔画横画（44px，比值 2.5），并用未完成任务（0/0）做反向对照，证明判据有区分力。
- **滑动删除**：`input motionevent DOWN/MOVE` 分步按住，中途截图后 `MOVE` 回原位再 `UP`，**不松手就不触发真删**；图标白色用「整列红占比 20%~85% 且含白笔画」识别（纯红列、纯白前景列都被排除）。
- **200% 字体**：`settings put system font_scale 2.0` → 重启 → 查 logcat `overflow` + 扫黄色警戒像素 + 量 chip 文字右留白（正常 ~45px，被裁为 0px）。

---

## 2. P0 · 逐条结论（全部通过）

### 2.1 错误文案原样上屏 —— 通过

| 端 | 触发 | 实测原文 | 证据 |
|---|---|---|---|
| 桌面 | 第 3 层任务行尾 ＋ 建第 4 层 | `参数错误：已达到最大层级限制（4层）` | `desktop-06-error-toast.png` |
| 移动 | 同上，保存后 | `参数错误：已达到最大层级限制（4层）` | `mobile-05-error-snackbar.png` |
| 移动（附加） | 退出被拒的新建页 | 对话框正文同为上述原文 | 测试过程记录 |

- 桌面 toast：`class="show err"`，底 `#B04A4A`、字 `#FFFFFF`、带圆形感叹号图标。
- 移动 SnackBar：朱砂色像素 **13 082 个**、bbox `(42,1365)–(1041,1488)`、文字 `#FFFFFF`。
- 两端逐字一致，含全角括号与阿拉伯数字 `4`；未发现改写、翻译、省略数字或包成友好提示。

> **先决条件已验证**：错误确实被 core 抛出（非空），不是「没触发所以没改写」。

### 2.2 层级数字原文 —— 通过

- 桌面待办底部状态栏逐字：`点任务看详情；行尾 ＋ 加子任务（core 限制 3 层）`。
- 实测 core 行为：可建 **3 层**，第 4 层被拒、文案报「（4层）」。
- 这与简报 §2.1 的说明一致 —— `MAX_FOLDER_DEPTH` 与 `MAX_TASK_DEPTH + 1` 本来就是两个值，**文案报 4 层是设计，不是缺陷**（初测曾按文档字面理解为「可建 4 层」，已核对简报纠正）。

### 2.3 新建入口不预判 —— 通过（两端）

- 桌面：最深一行（第 3 层）的 ＋ 按钮 `存在=true / 隐藏=false / 禁用=false`，点击后由 core 拒绝。
- 移动：第 3 层任务的「显示菜单 → 添加子任务」仍可见、可点，保存时才被 core 拒绝。
- 未发现 UI 侧置灰、隐藏或本地拦截。

### 2.4 数据读写无回归 —— 通过（两端）

- 桌面：界面写入后 CLI 立即读到；杀进程重启后界面仍显示。
- 移动：force-stop 重启后任务数据仍在。
- 补测轮追加：完成态数据的**渲染**已验证（muted + 删除线），但「点勾选框 → 落盘 → 重启仍在」的交互链路仍未测（见 §7）。

### 2.5 两端 token 同名同值 —— 通过 22/22

11 个 token × 浅/深两套，两端逐字节相同（`token-parity.json`）：

```
bg #FAFAF7/#17191B   panel #FFFFFF/#202326   line #E4E4DE/#34383C
text #24262A/#E8E8E3 muted #73756F/#94968F   accent #3F4548/#AEB6B8
accent-soft #E8E8E3/#2A2F31   danger #B04A4A/#D97A7A
favorite #B8933A/#D4B25A      success #4A7C66/#7FB39A   warn #B07D3A/#D4A25A
```

> 附录 C 的 `onSurfaceVariant` 修复已生效：移动端空状态/辅助文字实测解析为 `#73756F`/`#94968F`，不再回退成正文色。

---

## 3. P1 · 视觉实测（除 §4 四处外全部命中）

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
| 深色笔记选中 | `accent-soft` 底 + 3px `accent` 竖条 + 标题 `accent` w600 | `#2A2F31` / 2.67px `#AEB6B8` / `#AEB6B8` w600 |
| 深色任务行选中 | 同上 | `#2A2F31` / 2.67px `#AEB6B8` |
| 深色主按钮 | `accent` 底、`bg` 字 | `#AEB6B8` 底 / `#17191B` 字 |

### 3.2 移动端（raw 像素取色）

| 元素 | 期望（浅/深） | 实测（浅/深） |
|---|---|---|
| 页面底 | `#FAFAF7` / `#17191B` | 一致 |
| 顶栏、底栏 | `#FFFFFF` / `#202326` | 一致 |
| 「最近文档」标题 | `accent` | `#3F4548`（浅） |
| 文档副标题 | `muted` | `#73756F`（浅） |
| 优先级旗标 高/中/低/无 | `danger`/`tertiary`/`accent`/不显示 | `#B04A4A`/`#B8933A`/`#3F4548`/无（浅）<br>`#D97A7A`/`#D4B25A`/`#AEB6B8`/无（深） |
| 逾期文字 | `danger` | `#B04A4A` / `#D97A7A` |
| 任务树子层引导线 | 1px `outlineVariant` | `#E4E4DE`（贴屏幕左缘 x=1–3） |
| 父任务信息条底 | `primaryContainer` | `#E8E8E3`（92.9% 像素占比） |
| 设置分区标题 | `accent` | `#3F4548` / `#AEB6B8` |
| 「清除所有数据」图标 | `danger` | `#B04A4A` / `#D97A7A` |

补测轮新增覆盖（v2 时列为「未覆盖」的 6 项）：

| 元素 | 期望 | 实测 |
|---|---|---|
| 完成态任务文字 | `muted` + 删除线 | `#73756F`，删除线最长横段 110px / 次长 44px（比值 2.50）；未完成对照 0/0 |
| 滑动删除背景 / 图标 | `danger` 底、图标白 | `#B04A4A`（45 085 像素）、图标白列 31 列（x=992–1022） |
| 文件夹图标（父/子） | `tertiary` | `#B8933A` / `#B8933A` |
| 文件夹树引导线 | 仅子层、`outlineVariant` | 顶层 0 像素、子层与第三层均在 x=1–3 命中 `#E4E4DE` |
| 笔记编辑页删除图标 | `danger` | **`#24262A`**（= D4） |
| 200% 系统字体 | 不崩、不溢出、文案可读 | 无 overflow 日志、黄色警戒像素 0；标题完整；筛选 chip 被裁到只剩「已」，横滑后恢复（留白 0→45px） |

### 3.3 落空的旧配色

全项目扫描 `Colors.{red,blue,green,amber,…}`，仅 4 处命中，其中 3 处即缺陷 D1，第 4 处是 `_parseColor` 解析用户数据失败时的兜底色（`Colors.blue`），不属于 UI token，不计违规。

补测轮追加的 D4 不是「旧色残留」——它压根没声明颜色（走默认 `IconTheme`），所以扫描 `Colors.*` 扫不出来。**这条说明「搜硬编码色」这种检查方式本身有盲区**：漏掉的是「该上色却没上色」的那一类，只能靠元素级取色发现。

---

## 4. 缺陷清单

### D1 · 删除确认按钮仍是 Material 纯红（P1）

- **位置**：`lib/features/notes/presentation/pages/`
  - `notebook_detail_page.dart:454`（删除分组）
  - `notebook_detail_page.dart:487`（删除笔记）
  - `notes_page.dart:282`（删除笔记本）
- **现象**：对话框「删除」按钮文字硬编码 `TextStyle(color: Colors.red)`，实测 `#F44336`；深色模式下同样不变。
- **期望**：文档 §3.3「删除按钮 `danger` `#B04A4A`/`#D97A7A`」；§3.1 明确「出现纯红 `#F44336` 即未生效」。
- **证据**：`mobile-07-delete-dialog-light.png`（实测 `#F44336`，同帧「取消」为正常 `primary`）。
- **建议**：改用 `Theme.of(context).colorScheme.error`，一行改动 ×3 处。

### D2 · 搜索结果笔记图标用了 muted（P1）

- **位置**：`lib/features/search/presentation/pages/search_page.dart:126-131`
- **现象**：源码写的是 `result.type == 'note' ? colorScheme.primary : colorScheme.tertiary`，但实测渲染为 `#73756F`（浅）/ `#94968F`（深），恰为 `onSurfaceVariant`。
- **期望**：文档 §3.3「结果图标·笔记 `primary` `#3F4548`/`#AEB6B8`；改前亮蓝 `#2196F3`」。
- **证据**：`mobile-08-search-light.png`。已排除「旧色残留」——既非 `#2196F3` 也非金色，而是 muted 本身。
- **初判**：`ListTile` 对 `leading` 合并 `IconTheme`（`ListTileThemeData.iconColor` 默认取 `onSurfaceVariant`）导致显式 `color` 未生效。建议改为 `IconTheme.merge` 包裹或直接给 `ListTile.iconColor` 赋值后复验。

### D3 · 桌面错误 toast 圆角 12px（P1）

- **位置**：`desktop/ui/index.html` `#toast { border-radius: var(--radius-lg) }`（=12px）
- **现象**：实测 `12px`。
- **期望**：文档 §3.4「错误 toast … 圆角 8」；移动端 SnackBar 同类容器为 `8`（`app_tokens.dart` `SnackBarThemeData` r8）。
- **影响**：同一语义的提示容器两端不一致，视觉上桌面偏圆。
- **建议**：`#toast` 改 `var(--radius)`；若有意做成「卡片级」圆角，则需同步改移动端与文档。

### D4 · 笔记编辑页删除按钮是正文色（P1，补测轮新增）

- **位置**：`lib/features/notes/presentation/pages/note_detail_page.dart:131`
  ```dart
  IconButton(icon: const Icon(Icons.delete_outline), onPressed: _deleteDocument)
  ```
- **现象**：图标没有 `color`，走 `AppBar` 默认 `IconTheme`，实测 `#24262A`（浅色正文色）/ 深色下同样是正文色。与「删除是危险动作」的语义不符，也与同页「删除确认对话框里那个朱砂按钮」（D1）视觉断裂。
- **期望**：文档 §3.1「`error` … 删除按钮 `#B04A4A`/`#D97A7A`」。
- **证据**：`mobile-16-editor-delete-light.png`（命中 658 像素，主色 `#24262A`）。
- **建议**：`Icon(Icons.delete_outline, color: Theme.of(context).colorScheme.error)`。**与 D1 同批修**，否则同一动作在「列表页 / 对话框 / 编辑页」会出现三种红（朱砂 / 纯红 / 墨黑）。

---

## 5. 待裁决 / 需知会

1. **层级语义**（非缺陷）：core 允许 3 层、第 4 层被拒、文案报「（4层）」，与简报 §2.1 的 `MAX_TASK_DEPTH + 1` 设计一致。文档 §2.1 的「任务侧 4 层」按字面易被读成「可建 4 层」，建议文档补一句「任务侧最多 3 层，第 4 层触发拒绝」以免误解。
2. **对比度**：文档 §4.1 的 11 组数值经独立复算全部一致。仅建议值 `#A9822E` 实测 **3.55:1**（文档写 3.39:1），仍 ≥3:1，结论不变。
3. **浅色 `muted` 4.46:1 与星标 2.89:1** 两项仍待甲方裁决（属 P2，不阻断）。
4. **笔记本图标色**：来自用户数据（`#2196F3`），按文档 §3.7 不作 token 判定。

---

## 6. 一处测量口径说明

桌面 WebView2 在 150% 系统缩放下会把 CSS px 折算成布局 px：`1px → 0.667`、`3px → 2.667`。
本轮判据为「非零且不超过声明值」，并在 detail 里保留实测值 —— 源码声明仍是 1px/3px，视觉为一条细线，非缺陷。若后续要求像素级严格相等，需在 100% 缩放下复测。

---

## 7. 覆盖边界（v3 已补齐 6 项，剩余 2 项）

### 7.1 本轮补测的 6 项 —— 结果

| 项 | 判定 | 依据 |
|---|---|---|
| 移动端完成态「muted + 删除线」 | PASS | 文字 `#73756F`；删除线横段 110px / 次长 44px（比值 2.50 ≥ 1.7）；未完成对照 0/0 |
| 移动端滑动删除背景 `danger` | PASS | 底 `#B04A4A` 45 085 像素；图标白列 31 列（x=992–1022）；回弹后数据未丢 |
| 移动端文件夹图标 `tertiary` + 层级线 | PASS | 父/子图标均 `#B8933A`；顶层无引导线；子层与第三层在 x=1–3 命中 `#E4E4DE` |
| 移动端笔记编辑页删除按钮 | **FAIL → D4** | 实测 `#24262A`（正文色），文档要求 `danger` |
| 移动端 200% 字体 | PASS（附提示） | 无 overflow、无黄色警戒；标题完整；「已完成」chip 被裁到只剩「已」，横滑后恢复（留白 0→45px，属可用性提示） |
| 桌面深色下选中态 | PASS | 笔记行/任务行底 `#2A2F31`、竖条 `#AEB6B8`、标题 `#AEB6B8` w600；主按钮 `#AEB6B8` 底 `#17191B` 字 |

> 其中「200% 字体下筛选 chip 被裁」不算缺陷：筛选栏是 `SingleChildScrollView`，横滑可完整访问；但首次进入时用户只看到「已」，需要意识到可以横滑。若在意，可把 4 个 chip 改成等分布局或缩短文案。

### 7.2 仍未覆盖（2 项）

| 项 | 原因 |
|---|---|
| 真机（非模拟器）行为 | 本轮按指令限定模拟器；真机需单独窗口 |
| APK 与 HEAD 的二进制一致性 | 包由甲方提供，本机 cargokit 交叉编译反复挂起、产不出包，无法自建包比对 |

### 7.3 顺带发现、但未列为缺陷的两处

- **笔记本内的笔记行图标是 `#73756F`（muted）**，与 D2 同源（`ListTile` 覆盖 `leading` 图标色），但文档 §3.3 只规定了「搜索结果」和「文件夹图标」，笔记本内笔记图标没有写死要求，故只记 INFO。若期望与搜索结果一致，D2 一起修即可。
- **完成态任务在「全部」筛选下也显示**（不只是「已完成」页签），行为正常，与文档 §3.4 无冲突。

---

## 8. 复跑方式

```bash
# 桌面端（需要已构建的 exe）；自动备份/恢复 core 数据
node ui-refresh-test/desktop-ui-check.mjs

# 移动端（需要模拟器在线）；自动装包、注入 seed、逐页取色
export PATH="/d/java/android/sdk/platform-tools:$PATH"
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
desktop-02b-dark-selected.png     深色笔记选中态（补测）
desktop-03-light-tasks.png        待办：优先级标签 / 逾期
desktop-04-light-selected.png     浅色选中态 + 主按钮
desktop-04b-dark-selected.png     深色任务行选中 + 主按钮（补测）
desktop-05-light-tree.png         三层树 + 引导线
desktop-06-error-toast.png        越界 toast 原文（D3 证据）
desktop-07-restart.png            重启持久化
mobile-01-notes-light.png         笔记首页（bg/panel/标题/副标题）
mobile-02-todos-light.png         待办 4 档旗标 + 逾期
mobile-03-tree-light.png          三层展开 + 引导线
mobile-04-task-detail-light.png   父任务信息条
mobile-05-error-snackbar.png      SnackBar 原文 + 朱砂底
mobile-06-settings-light.png      设置页分区标题 / 危险项
mobile-07-delete-dialog-light.png 删除对话框（D1 证据，实测 #F44336）
mobile-08-search-light.png        搜索结果图标（D2 证据，实测 muted）
mobile-09-settings-dark.png       深色设置页
mobile-10-todos-dark.png          深色 4 档旗标
mobile-11-restart.png             重启持久化
mobile-12-folder-light.png        文件夹图标 tertiary + 子层引导线（补测）
mobile-13-folder-tree-light.png   三层文件夹树（补测）
mobile-14-done-light.png          完成态 muted + 删除线（补测）
mobile-15-swipe-delete-light.png  滑动删除背景与白色图标（补测）
mobile-16-editor-delete-light.png 编辑页删除图标（D4 证据，实测 #24262A）
mobile-17-fontscale200-notes.png  200% 字体 · 笔记首页（补测）
mobile-18-fontscale200-todos.png  200% 字体 · 待办页，chip 只剩「已」（补测）
mobile-19-fontscale200-filter-scrolled.png  200% 字体 · 横滑后 chip 完整（补测）
desktop-results.json / mobile-results.json / token-parity.json   逐项结果
desktop-run.log / mobile-run.log                                 运行日志
seed.json                                                        本轮同构数据（含完成态 + 两级文件夹）
```

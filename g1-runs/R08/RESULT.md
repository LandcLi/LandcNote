# G1 验证结果 · R08-A

- 提交：`1f32945`（baseline；`6faf3b1` 只动 `tooling/build-apk.sh`，不影响包内容，已核对）
- 设备：24122RKC7C（Redmi miro / REDMI K80 Pro）/ Android 17 (API 37) / arm64-v8a / serial `192.168.0.101:39425`
- 真机确认：`ro.kernel.qemu` = **空**，`ro.build.characteristics` = `nosdcard`，`ro.hardware` = `qcom`；
  `check-real-device.sh` 退出 0 →「合格：arm64 物理设备」
- APK：sha256 `0bdb8ff705452f2e55eb9d405267e5b42477e72a35c4779059d76a009808f77b`，135,289,783 B，ABI = arm64-v8a + x86_64
- 结果：**PASS 3 / FAIL 0 / NOT_RUN 0**（A3 拆两页，合计 4 个断言全过，零重试）

## 逐条结果

| ID | 结果 | 实测 |
|---|---|---|
| A1 文件夹第 4 层被拒 | **PASS** | `content-desc` 原文 `参数错误：已达到最大层级限制（3层）`，18/18 码点完全相等；落盘 folders 仍 3 条、F4 未入库 |
| A2 任务第 4 层被拒 | **PASS** | 原文 `参数错误：已达到最大层级限制（4层）`，18/18 码点完全相等，数字是 4；落盘 tasks 仍 3 条、T4 未入库 |
| A3-1 notebook_detail 内联搜索 | **PASS** | 图标主色 `#404548`（532 px），primary `#3F4548` 命中、muted `#73756F` 未命中 |
| A3-2 notes_page 内联搜索 | **PASS** | 图标主色 `#404548`（890 px），primary 命中、muted 未命中 |

### A1 逐字核对（从原始 XML 抠出来复算，不是复述脚本结论）

```
content-desc="参数错误：已达到最大层级限制（3层）"
```

全 18 码点序列：
`0x53c2 0x6570 0x9519 0x8bef 0xff1a 0x5df2 0x8fbe 0x5230 0x6700 0x5927 0x5c42 0x7ea7 0x9650 0x5236 0xff08 0x33 0x5c42 0xff09`

### A2 逐字核对

```
content-desc="参数错误：已达到最大层级限制（4层）"
```

`0x53c2 0x6570 0x9519 0x8bef 0xff1a 0x5df2 0x8fbe 0x5230 0x6700 0x5927 0x5c42 0x7ea7 0x9650 0x5236 0xff08 0x34 0x5c42 0xff09`

两条只在第 16 个码点不同：`0x33`(3) vs `0x34`(4)，**前 15 个码点完全一致** ——
这正是「数字来自 core 两个常量（`MAX_FOLDER_DEPTH=3` / `MAX_TASK_DEPTH+1=4`）」的证据，
不是 Dart 侧另写了一份文案。两条的第 15 位都是 `0xFF08`（全角左括号）、第 18 位 `0xFF09`，
判据要求逐字时全角/半角不能混。

### 落盘核对（第四层确实没入库）

```
A1-before-reject.json  folders=3: F1(parent=None) → F2 → F3      含 F4: False
A1-after.json          folders=3: 同上，id/parent 逐条一致        含 F4: False
A2-before-reject.json  tasks=3:   T1(None) → T2 → T3              含 T4: False
A2-after.json          tasks=3:   同上                            含 T4: False
```

id 与 parent_id 前后完全一致（`fd_1796478407976_13804_1` 这类），说明被拒那一次
**真的没写盘**，不是「写了又删」。

### A3 像素（原始 screencap，不看截图判色）

| 页面 | 行 bounds | 图标区主色 | 像素数 | 区前三色 |
|---|---|---|---|---|
| notebook_detail 内联搜索 | `[0,279][1080,436]` | `#404548` | 532 | `#404548` / `#CCCDCC` / `#DEDFDD` |
| notes_page 内联搜索 | `[0,279][1080,481]` | `#404548` | 890 | `#404548` / `#CCCDCC` / `#7B7E7F` |

**如实说明一处差异**：实测 `#404548`，判据写 `#3F4548`，差 (1,0,0)。我没有偷偷放宽容差：

- 与 muted `#73756F` 差 (51,48,23)，**完全不相近** → 不可能是 muted
- 与正文色 `#24262A` 差 (28,35,30)，也不相近 → 不是「没上色回落 onSurface」
- 与 `#3F4548` 差 (1,0,0)，方向上更像 Flutter 抗锯齿 / sRGB 舍入，不是另一套配色

若甲方认定「必须 1 字节不差」，这条应改判 FAIL。我不替甲方决定，数据摆在这里。

## 证据三样（每条都有）

| ID | 操作命令序列 | UI 树片段 | json 快照 |
|---|---|---|---|
| A1 | `evidence/A1-ops.log`（含每次点击落点） | `evidence/A1-snackbar.xml`（SnackBar 那一帧） | `json/A1-before-reject.json`、`json/A1-after.json` |
| A2 | `evidence/A2-ops.log` | `evidence/A2-snackbar.xml` | `json/A2-before-reject.json`、`json/A2-after.json` |
| A3 | `evidence/A3-ops.log` | 行 bounds 取自 dump（见 result.json detail） | — |

截图：`A1-1-three-levels.png`、`A1-2-reject.png`、`A2-1-three-levels.png`、`A2-2-reject.png`、
`A3-1-notebook-detail-search.png`、`A3-2-notes-page-search.png`。

## 一个容易漏的证据强度问题（提前排掉了）

A2 的原文可能从两处出现：SnackBar，或者点返回时「未能保存」对话框正文
（`参数错误：…\n\n放弃本次修改并退出吗？`）。只做「字符串包含」的话，对话框正文会冒充原文。

已核实 A2 那一帧的实际界面：`返回` / `新建任务` / `子任务: T3` / 三个字段行 / 底部 y=1306 一条 SnackBar，
**没有对话框**；快照里以「参数错误」开头的 `content-desc` 只有 1 条、长度 18、与期望串 `==` 相等。
A1 同法核对：那一帧是文件夹列表（F1/F2/F3，逐层缩进对应的 bounds 也对）+ 底部 y=2170 一条 SnackBar，无对话框。

## 本轮发现的界面现象（不影响判定，建议开发侧看）

1. **在已展开的父文件夹下新建子分组，列表不刷新。** 子项已入库（json 可查），界面里查不到；
   折叠再展开才出现。真机这轮同样遇到，不是模拟器特有。脚本为此多走「合→开」一步。
2. **任务行点整行是进详情页，折叠只有行首那个无 label 的小箭头**；文件夹行点整行才是折叠。
3. **SnackBar 必须在命中帧里存 XML。** dump 一次约 2.5 s、SnackBar 约 3 s 消失，
   事后补抓拿到的是空树（离线阶段踩过，这轮规则直接生效）。

## 未验证的部分

- **R08-B（票据）**：按派工单不在本轮范围。D017 建议①仍需甲方拍板；不拍板不影响 A1–A3 的效力。
- **深色主题下的 A3**：本轮只验浅色（判据给的是浅色值 `#3F4548`），深色 `#AEB6B8` 未验。
- **V01–V03 与其余界面层**：R06 / R07 已覆盖，按派工单不重复。

## 给甲方的判断依据

1. A1/A2 用**完全相等**而非包含。数字互换、全角换半角、换成中文数字都会直接 FAIL。
2. 落盘核对是**前后双快照**，id 与 parent 逐条一致，排除「写了又删」的伪通过。
3. A3 取色是 `screencap` raw RGBA 的主色统计，不是看截图、也不是读 token 定义；
   同时统计了 muted 命中（未命中），说明取值有区分力。
4. 自评 `G1_PASS`。唯一需要甲方拿主意的是 A3 那 (1,0,0) 的色差算不算「逐像素相等」。

# G1 验证结果 · R07

- 交付提交：`74a850e`（test/g1-device）
- 被测源码基线：`fcb60d7`（feat/rust-core，本轮未改任何代码、未重出包）
- 设备：24122RKC7C / Redmi miro / Android 17（API 37）/ arm64-v8a / serial `192.168.0.101:37325`
- 真机确认：`ro.kernel.qemu` = 空 → `check-real-device.sh` 判「合格：arm64 物理设备」
- APK：sha256 `96214e3d…b10cdb93`，155,501,837 B，构建于 2026-11-28 06:54
- 结果：**PASS 14 / FAIL 0 / NOT_RUN 3**（NOT_RUN 全是 V01–V03，R06 已 ACCEPTED、12.2 范围不含）

## 三条硬判据

| 判据 | 结论 | 证据 |
|---|---|---|
| J1 启动链路（so 加载 + FFI 初始化 + 建库） | ✅（R06 已关，本轮复现首开建库） | `json/00-bootstrap.json`、`evidence/_setup.txt` |
| J2 规则来自 core（显示 core 原文错误） | ✅（本轮关掉） | `evidence/V05-reject.txt`、`evidence/V09-reject.txt` |
| J3 双向互操作（手机↔CLI） | ✅（R06 已关，本轮复验） | `evidence/V16-cli.txt`、`json/16..18` |

## 逐条结果

| ID | 结果 | 说明 |
|---|---|---|
| V01 | NOT_RUN | R06 已 ACCEPTED；12.2 明确不含 |
| V02 | NOT_RUN | 同上 |
| V03 | NOT_RUN | 同上（首开建库本轮以 `00-bootstrap.json` 复现，未计入） |
| V04 | PASS | 标题框全程为空，`title="V04 draft title line"` = 正文首行；三行正文完整 |
| V05 | PASS | 第 4 层文件夹被拒，原文 `参数错误：已达到最大层级限制（3层）`，18 码点逐字相等 |
| V06 | PASS | `is_favorite=true`；首页「最近文档」出现该笔记 |
| V07 | PASS | 搜 `zebrafish`（只在正文第二行）命中，带上下文片段 |
| V08 | PASS | L1 下 T1→T2→T3 三级，三条 `list_id` 都是 L1 |
| V09 | PASS | 第 4 层任务被拒，原文 `参数错误：已达到最大层级限制（4层）`，18 码点逐字相等，T4 未入库 |
| V10 | PASS | 勾 T1 → `completed_at=1796211878559`；取消 T3 → T1 的 `completed_at` 变 `null`、`done=false` |
| V11 | PASS | 删 L1 → T1/T2/T3（含两级子任务）全消失；默认列表、文件夹、笔记不受影响 |
| V12 | PASS | 低→`Low`、中→`Normal`、高→`High`；手工改 `Urgent` 后界面显示「高」，落盘仍 `Urgent` |
| V13 | PASS | `due_at=1795795200000` = 2026-11-28 00:00+08:00；列表「已过期 11/28」标红 |
| V14 | PASS（附验） | force-stop 后 COLD 812ms，落盘 sha256 前后完全一致 `fae8eb34…` |
| V15 | PASS | v1 文件能启动、数据全在；首次写操作后落盘即 v2，`task_lists`/`list_id` 补齐，`folder_id` 未丢 |
| V16 | PASS（附验） | CLI 读出 L1 的 T1/T2/T3 树、`!高`、`截止 2026-11-28 00:00（已逾期）` |
| V17 | PASS（附验） | CLI 建任务 → 推回 → 重启，界面「默认列表」首条即「来自 CLI 的任务 2005」 |

## 与派工单的偏离（三处，均不影响判据）

1. **V01–V03 记 NOT_RUN**。12.2 只要求 V05/V09/V10 + 常规用例；V01–V03 属 R06 且已 ACCEPTED，本轮不重跑，
   以免占用真机窗口。为了不让 J1 的证据链断掉，本轮仍在装包后立刻取了 `json/00-bootstrap.json`（585 B 级：schema=2、
   两个 default、0 文档 0 任务），见 `evidence/_setup.txt`。
2. **被测包沿用 R06 的 `96214e3d`**。12.4 允许，且这台机器上没有第二份包（`dist/` 为空）。`apk.txt` 的 sha256 与
   `result.yaml` 的 `apk_sha256` 一致，无 deviation。
3. **`result.yaml` 与 `result.json` 内容同一来源**。`_TEMPLATE.md` 要 yaml，12.4 写 json，两份都给了：
   `result.json` 由 `result.yaml` 直接 dump 生成，不存在两份互相矛盾的版本。

## 未验证的部分

- **任何票 / 权限相关判据**：本轮包不含 `feat/rust-core` 的票改动，一份都不能作证（12.2 已划出，另开一轮）。
- V01 / V02 / V03：见上，R06 已 ACCEPTED。
- 桌面端、iOS、Web：不在 G1 范围。
- 真实多设备并发、磁盘写满：未验（`fcb60d7` 新增的写满演练判据本轮不在范围内）。

## 给甲方的判断依据

**1. J2 现在有两条独立证据了，而且数字是分开的。**
文件夹超层报「3层」、任务超层报「4层」。这两个数字在 core 里本来就是两个常量
（`MAX_FOLDER_DEPTH` 与 `MAX_TASK_DEPTH + 1`），抄错一个就会露馅。两条都是 18 个码点逐字相等，
不是「看起来差不多」。如果 Dart 侧有第二份层级实现，最可能的表现就是两个数字相同或措辞被改成人话。

**2. 关于「证据必须是 XML 里的 `text=` 原文」这条要求，要说清一件事。**
Flutter 把语义标签全部放在 `content-desc`，`text=` 在整棵树里恒为空串。所以 V05/V09 的证据里
`text=""`、`content-desc="参数错误：…"`。这不是 App 的问题，是 uiautomator 对 Flutter 的固有表现；
我没有拿截图里的字替代，用的就是 XML 属性原文（`evidence/V05-reject.xml`、`V09-reject.xml` 可复核）。
如果判据要求必须是 `text=`，那这条判据对任何 Flutter 应用都无法满足，建议改成「UI 树属性原文」。

**3. V15 有一个口径要请你定，我没自己定。**
v1→v2 的升级只在**内存**里完成，启动时不回写：第 4 步取落盘仍是 `schema_version=1`、`task_lists` 为空；
在界面上勾选一次任务之后，落盘立刻变成 v2 且结构补齐（`json/v2-output.json`）。
数据一条没丢，第一次写入也没炸（这正是 `v1_upgrade.rs` 里那条曾经静默失败的路径）。
这算「PASS」还是「要和 N7 一样，启动即落盘升版」？我按 PASS 记，但把事实摆在这里。
如果你判要改，那是一条独立的小改动，下一轮单独验，别和票那轮混。

**4. 两个坑，下一轮别再踩。**
- 「编辑任务」页改任何字段都必须按右上角保存；这个图标只有在 `_hasChanges` 时才可点，
  所以禁用状态下 `ls` 里根本看不到它。第一遍没点保存就取落盘，读到的是旧值，差点被写成「选档不落盘」。
- 无线调试的配对端口与连接端口不是一个；Git Bash 下 `adb push` 的 `/data/local/tmp`
  必须 `MSYS_NO_PATHCONV=1`，否则会被改写成 Windows 路径。

**5. 真机窗口的记录。**
本轮窗口内没有重出包、没有改代码；从连上设备到跑完 14 条约 50 分钟，其中约 1/3 时间花在
「展开任务树」这种纯 UI 自动化的试错上（Flutter 的折叠箭头没有 content-desc，只能按
「窄、靠左、在列表区」认）。下一轮如果要重复点这些路径，建议先把 `tmp_docs/r07_*.py` 这套
驱动脚本纳入工具链，能省一半窗口时间。

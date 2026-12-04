# R08 派工简报（2026-12-04 · 甲方）

> 读完这一页就能开工。**先读第 0 节**——R08 不是原来设想的那一轮了，拆成了 A / B 两块：
> A 现在就能做；B 在现有代码上做不到，需要甲方先拍板。不要把 B 当成 A 的附带项顺手做掉。

## 0. 为什么拆：带票 APK 在当前代码上不存在

原计划写的是「R08 —— 带票 APK 的真机验证（票读取 / `note:write` 拒因与 `request_id` / 撤销即失效）」。
派工前核代码，发现这个前提不成立：

| 事实 | 证据 |
|---|---|
| Flutter 侧的身份是 `AuthContext::local()`，无票、全权 | `rust/src/api/note.rs:294`，32 个业务方法全是 `read_as(&self.ctx)` / `write_as(&self.ctx)` |
| Dart 桥接层没有任何票据入口 | `lib/src/rust/api/note.dart` 全文无 `ticket` / `subject` / `auth` |
| `from_ticket` 的调用者只有 CLI 与测试 | `grep -rn from_ticket rust/` —— `note-cli/src/main.rs:1044` + core 内部测试 |
| 这是**已生效的产品决策**，不是漏做 | 蓝图 D017：本地宿主（桌面端、不带 `--ticket` 的 CLI）用 system 身份全权；只有跨进程 agent（MCP、带票 CLI）才带票 |

移动端 APK 就是本地宿主。按 D017，它本来就不该带票——「把本地宿主伪装成带票用户反而更糟：
那会造出一张谁都能签的假票」。所以票据部分不能靠「在真机上多点几下」验，
**先要有人决定移动端要不要推翻 D017**（见第 3 节）。

## 1. R08-A：真机界面层复验（现在就能做）

### 1.1 为什么必须做，而不是沿用 R07

R07 的 ACCEPTED 有两个限定：限界面层 11 条、基线 `ff31445`。它验的包构建于 11-28，
而此后 core 有 6 个改行为的提交（并发落盘 / fsync / id / 排序 / 残留 `.tmp` / 票化），
UI 又整个换了一遍（`f802a5d`）。**旧包证明不了新代码**。

### 1.2 硬性环境

- 真机：arm64-v8a、非模拟器。`bash tooling/check-real-device.sh <serial>` 必须退出 0。
  三个来源任一命中即判模拟器：`ro.kernel.qemu=1` / `ro.build.characteristics` 含 emulator /
  `ro.hardware` 是 ranchu\|goldfish。模拟器不算数，R01/R02 已经吃过这个亏。
- APK：**必须重新构建**，基线 `f802a5d`（UI 美化合并后的头）。
  `apk.txt` 里的 sha256 必须与 `state.yaml` 的 `dispatched_sha256` 一致。
- 禁止沿用 R06 / R07 的包。若复用，必须在 `deviation` 里写清效力范围；本轮的目的是验新代码，复用即失去意义。

### 1.3 判据（逐条，不许合并成一句「界面正常」）

| 编号 | 操作 | 通过条件 | 证据 |
|---|---|---|---|
| **A1（D050 判据③）** | 笔记本内建文件夹，逐层到第 3 层，再建第 4 层 | 被拒；UI 树属性原文**逐字**等于 `参数错误：已达到最大层级限制（3层）`（18 码点）；落盘核对 F4 未入库 | `evidence/V05-reject.txt` + `V05.png` + `json/after-V05.json` |
| **A2（D050 判据③）** | 第 3 层任务下再加一层子任务 | 被拒；原文**逐字**等于 `参数错误：已达到最大层级限制（4层）`（18 码点）；落盘核对 T4 未入库 | `evidence/V09-reject.txt` + `V09.png` + `json/after-V09.json` |
| **A3（补 D2 像素空档）** | 点搜索图标 → 输入能命中的词 → 看结果行的图标 | 图标为 `primary`：浅色 `#3F4548`、深色 `#AEB6B8`；**不得**是 muted（`#73756F` / `#94968F`） | `evidence/V07-search.png` + 取色值写进 `detail`；两页各一张：`notes_page` 与 `notebook_detail` 的内联搜索 |

**A1 / A2 的取字规则**：取 UI 树属性原文（`content-desc` 或 `text`，以实际承载者为准），
不是截图里的字，也不是你自己复述的话。Flutter 把语义标签放在 `content-desc`、`text=` 恒空，
这是 uiautomator 的固有表现，不是 App 缺陷（R07 已确认并改过判据）。

**A1 / A2 的数字不同不是笔误**：core 里 `MAX_FOLDER_DEPTH` 与 `MAX_TASK_DEPTH + 1` 是两个值。
若两个数字一样、或措辞变成「最多支持三层」之类的人话，说明 Dart 侧冒出了第二份实现——
立刻 `BLOCKED` 上报，**不要顺手改代码**。

**A3 取色方法**：`adb exec-out screencap -p` 抓图，用脚本读**固定坐标的原始像素**，不要靠肉眼看截图，
也不要把「主题 token 定义是这个值」当成「屏幕上就是这个值」。
`ui-refresh-test/mobile-ui-check.py` 里的取色写法可参考，但它头部限定了「只允许模拟器 serial」，
**本轮是真机，不要直接跑那个脚本**，照它的取色方式自己做即可。

**A3 为什么要补**：widget 级测试（`test/ui_refresh_search_icon_test.dart`，3 条 + 两次变异见红）
钉住了取值和代码路径，但钉不住 `IconTheme` 覆盖与抗锯齿后的实际像素。本机出不了包
（开发者模式未开、C 盘空间不足），乙方这台能出包的机器正好补上这个空档。

### 1.4 证据与交付

- 每条至少三样：**操作命令序列** + **UI 树片段** + **对应 json 快照**。
- 数据必须**通过 UI 真实创建**，禁止手写 JSON 塞固定测试数据。
- `apk.txt` / `device.txt` / `env.txt` 照 `g1-runs/_TEMPLATE.md` 格式；`result.json` 一条不少。
- 做完 push `test/g1-device`，提交信息前缀 `test(g1): R08 <摘要>`，停手等甲方裁决。
  自评写 `self_verdict`，裁决权在甲方。

**本轮范围只有 A1–A3**。V01–V03 由 R06 覆盖、其余界面层由 R07 覆盖，不重复跑。

## 2. R08-B：票据真机验证（阻塞，等甲方决策）

**不要开工。** 下面三条在现有 APK 上无法成立，原因见第 0 节：

| 原判据 | 为什么做不到 |
|---|---|
| 票读取 | Flutter 没有票入口，APK 里没有任何地方能放票 |
| `note:write` 拒因 + `request_id` | 本地 system 身份恒全权，不存在因 `note:write` 被拒的路径 |
| 撤销即失效 | 撤销检查在 `AuthContext::from_ticket` 里；APK 不走这条路 |

票据链路本身**已经在 CLI / MCP 层端到端验过**：`LandcPermission/tooling/e2e-ticket.sh` 53 项全绿
（假 SSO → 真 Permission 签票 → 审计查询 → 撤销表文件 → 真 `note-cli` 验签/撤销/主体/约束，
同一张真票再经 `note-mcp` 走一遍）。所以这不是「票没做」，是「票不在移动端这条路上」。

### 2.1 甲方要拍的板

| 选项 | 含义 | 代价 |
|---|---|---|
| **① 接受 D017（推荐）** | 移动端保持本地全权；票据验证维持 CLI/MCP 层，真机只跑 R08-A | 不需要改代码；G1 的票据证据仍来自 CLI/MCP，不来自 APK |
| ② 推翻 D017 | 给 Flutter 适配层加票通道：从文件/配置读票 → `verify_ticket` → `from_ticket`（当场查撤销）→ 32 处调用点换 ctx；再加 UI 入口与错误回执 | 新开发，不是验证轮；要回答「移动端要隔离哪几个本地主体」，且离线可用性会退化 |
| ③ 让 APK 当跨进程 agent | APK 内嵌 MCP 客户端，票据经 MCP 传到远端 Permission，数据平面仍在 CLI/MCP 进程 | 链路最长；真机验的其实是远端进程，不是 App 本身 |

**我建议①**：D017 是深思熟虑的边界选择，为了一轮验证去推翻产品语义不划算。
选①的话，R08 就等同于 R08-A，本简报第 0 节与第 2 节留作决策记录，不必再答。

## 3. 红线

- 不许改产品代码。验证轮发现 bug 就 `BLOCKED` + 逐字证据上报，不就地修。
- 不许手写 JSON 固定测试数据；不许用模拟器充数；不许沿用旧包不声明。
- 不许把「没测」写成「通过」：`NOT_RUN` 与 `PASS` 在报告里必须是两回事。
- 不许把「写了」说成「做完了」：命令跑了、截图存了、证据对上了，才叫验过。

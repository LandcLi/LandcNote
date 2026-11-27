# R04 第一段结果（Q4 / Q5 / Q6 + V08 / V09 / V11 重验）

- 基线：`feat/rust-core @ af07246`，测试分支 `test/g1-device @ 23cb736`
- 设备：`emulator-5554`（sdk_gphone64_x86_64 / Android 13 / x86_64 / `ro.kernel.qemu=1`）—— **模拟器**
- APK：`52373171d1857b145cce2a4b88a5e18f77dbf11eb9b51370c98636831b159f75`，155,501,837 B
- 结论：**PASS 13 / FAIL 0 / NOT_RUN 1（Q1）**，自评 **G1_NOT_CLOSED**（G1 不关闭只因缺真机）

## 0. 出包与环境

```
bash tooling/build-apk.sh        # 退出码 0
```

三步都正常：清 `armeabi-v7a` 残留 → `flutter build apk --debug --target-platform android-arm64,android-x64` → ABI 校验通过（`arm64-v8a` / `x86_64` 各有 `libflutter.so` + `libnote_ffi.so`，无 `armeabi-v7a`）。没有手动拼过 `flutter build` 参数。

装包前 `adb shell pm clear forever.landc.landcnote`，所以本轮所有数据都是**在这个包上从空库开始、用 UI 造出来的**。

## 1. Q4 · N4 回归（4/4 PASS）

前置：待办页 T1 → T2 → T3，全部用 UI 建（`json/prep-3layer.json`，三条都在默认清单）。

### Q4a 点保存被拒 → SnackBar 原文

在 T3 行内菜单点「添加子任务」→ 输入 T4 → **点右上角保存**：

- 页面**停留在「新建任务」**，没有退出
- SnackBar 原文：`参数错误：已达到最大层级限制（4层）`，**18 码点逐字相等**
- T4 未落盘（同流程走到 Q4c 后读 `after-Q4c.json`，`tasks` 只有 T1/T2/T3）

全文与码点分解见 `evidence/Q4a-snackbar.txt`。

### Q4b 按返回键 → 对话框

同一页面按系统返回键：

```
'未能保存'
'参数错误：已达到最大层级限制（4层）\n\n放弃本次修改并退出吗？'
'继续编辑'   '放弃退出'
```

点「继续编辑」后：仍停在「新建任务」，标题框 content-desc 仍是 `T4`（输入内容没丢）。

> 附带说明：点「继续编辑」之后输入法会重新抢焦点，因此下一次按返回键先收软键盘、第二次才进 PopScope。三处都复现，属 Android 默认行为，记为观察项 O1，不算缺陷。

### Q4c 点「放弃退出」→ 页面真的退出（核心判据）

再按返回 → 对话框 → 点「放弃退出」：

```
(42, 173, 221, 246)   '待办'
(135, 304, 294, 399)  '全部'
(0, 420, 1080, 567)   'T1'
(0, 567, 1080, 714)   'T2'
(0, 713, 1080, 860)   'T3'
```

**页面真的退回到待办列表**，没有「新建任务」节点；落盘无 T4。R03 那个「连按两次仍停在原页」的死锁已消失。

### Q4d 标题空、只填描述 → 返回也弹对话框

新建任务、标题一个字不填、描述填 `only_description`，按返回：

```
'未能保存'
'请先填写任务标题\n\n放弃本次修改并退出吗？'
```

点「放弃退出」→ 退出列表；落盘仍只有 T1/T2/T3，**没有多出一条空标题任务**（`after-Q4d.json`，空标题任务数 0）。

这一条是甲方在裁决里补的第二个入口（不需要 core 拒绝就能踩到），确实按 BASELINE 2.2 修好了。

## 2. Q5 · N5 回归（2/2 PASS）

### Q5a 清单序号

| 阶段 | 落盘 `task_lists`（id 省略前缀） | sort_order 序列 |
|---|---|---|
| 建完 A/B/C | 默认列表 / A / B / C | `0, 1, 2, 3` |
| 删 B 后建 D | 默认列表 / A / C / D | `0, 1, 3, 4` |

互不相同；D=4 > C=3。**注意 D 拿到的是 4，不是「剩余数量 3」**——这正是 `max(sort_order)+1` 的效果；旧实现 `len()` 在这个位置会给出 3 和 C 撞号。

### Q5b 文件夹序号（同层）

建 F1/F2/F3（`0,1,2`）→ 删 F2 → 建 F4：

```
F1 sort_order=0
F3 sort_order=2
F4 sort_order=3
```

互不相同，F4 > F3。这是甲方在裁决里顺带指出的同品类问题（`create_folder`），本轮一并验到。

## 3. Q6 · N6 回归 + 两条老用例（4 + 2 条，全部 PASS）

### Q6a / Q6b 任务真的落进「当前清单」

| 步骤 | 结果 |
|---|---|
| 清单管理新建 B → **点 B 那一行** | 面板关闭，AppBar 标题由「待办」变 **`B`** |
| 新建任务 T4 | `T4.list_id = tl_1795762951018_12`（= B 的 id），**不是 `default`** |
| T4 下加子任务 T4b | `T4b.parent_id = T4.id`，`T4b.list_id` **同样 = B 的 id** |

子任务跟父任务走，没有出现「另起一棵树」。

### Q6c 视图范围

| 视图 | 语义树里的任务行 |
|---|---|
| 所有清单 | `T4` + `T1`（T2/T3 是其子层，折叠中） |
| 清单 B | `T4` → `T4b`，**没有** T1/T2/T3 |

### Q6d 删掉当前正在看的清单

在 B 视图里直接删 B：标题回到「待办」（= 所有清单），列表回到全量（T1/T2/T3 可见），**不是空白页**。

### V08 重跑（这次按文档字面走通）

清单 V8 → 任务 V1 → 子任务 V2，全部 UI：

```
清单 V8：id=tl_1795763172976_15  sort_order=5
V1：parent_id=None  list_id=V8.id
V2：parent_id=V1.id  list_id=V8.id
```

列表缩进一级正确（`evidence/V08-tree.png`）。上一轮这条走不通的原因就是 N6——新建任务永远落默认清单，清单建出来装不了任务。

### V11 重跑（数据全部 UI 造）

清单 B、任务 T4、子任务 T4b 都是 UI 建的，再 UI 删 B。确认框原文：

```
确定删除清单「B」吗？
该清单下的 2 个任务（含子任务）会一并删除，无法恢复。
```

**计数 2 = T4 + T4b，子任务被算进去**。删后 T4/T4b 消失，默认清单的 T1/T2/T3 与 A/C/D 均不受影响。

与 R03 的区别：R03 那条的数据是写进落盘 JSON 的，只能证明 core 会级联；这一轮证明的是「用户能从 UI 一路走到级联删除」。

## 4. V09 复验（必做项）

甲方改了错误展示路径（`_showCoreError(Object)` → `_showMessage(String)`），所以**重新取了实测证据，没有沿用 R03 结果**。

SnackBar 原文（点保存按钮那处，判据只认这一处）：

```
参数错误：已达到最大层级限制（4层）
```

- 长度：18 码点（期望 18 / 实际 18）
- 全角冒号 `U+FF1A`、全角括号 `U+FF08` `U+FF09`、半角数字 `U+0034`
- 逐位与期望相同，**完全相等**（不是「基本一致」）

码点分解见 `evidence/Q4a-snackbar.txt`。对话框那处（Q4b）正文里也含这句，但前后包着「放弃本次修改并退出吗？」，按 BASELINE 第 6 节只作流程验证，不作逐字判据。

## 5. 附验（BASELINE 未要求）

N4 的修法把返回键拆成「存上了直接退 / 存不上弹对话框」两条路径，Q4a–Q4d 覆盖的全是失败那条。**成功分支顺手走了一次**：编辑 V1 → 改成 `V1_x` → 按返回 → 页面退出，且落盘 `title = V1_x`（真的存了，不是只退出）。见 `evidence/extra-pop-save.txt`。

## 6. 观察项（不影响任何判据，供参考）

- **O1（P3）** 保存失败对话框点「继续编辑」后，输入法重新抢焦点，下次按返回先收键盘。三处复现，属 Android 默认行为；若要更顺，可在对话框关闭后主动 unfocus。
- **O2（P3）** 返回键保存成功时会先弹「已保存」再立刻 pop，SnackBar 挂在即将销毁的页面上，用户基本看不见。行为无害，只是提示被吞了。

## 7. Q1

`g1-runs/R04/DEVICE-READY.md` 不存在；`bash tooling/check-real-device.sh` 退出码 **1**（`ro.kernel.qemu=1` / `characteristics=emulator` / `hardware=ranchu`），完整输出见 `device.txt`。

按 BASELINE 第 5 节：没有自己找设备，没有用模拟器顶，Q1 记 `NOT_RUN`。

## 8. 本轮未做的事（按 BASELINE 4.5）

- 没有重跑 Q2a–Q2d、Q3a–Q3d
- 没有用落盘 JSON 造任务树（`prep-3layer.json` 只是读取记录，任务是 UI 建的）
- 没有动 Q1 的判据

## 9. 自评

**G1_NOT_CLOSED**。13 条判据全部 PASS，0 FAIL；未闭环的唯一原因是 Q1 缺 arm64 真机。按 BASELINE 第 8 节，不写 G1_FAIL —— 失败的是设备到位情况，不是被测代码。

---

# R04 第二段：Q1 真机全量（V01–V17）

- 设备：**REDMI K80 Pro**（`24122RKC7C` / `miro` / Android 17 / API 37 / **arm64-v8a** / `ro.kernel.qemu` **空**）
- 接入方式：**无线调试**（`adb pair` + mDNS 自动连接），serial = `adb-91f3b85f-wo5M55._adb-tls-connect._tcp`
- 放行记录：`g1-runs/R04/DEVICE-READY.md`
- 结果：**16 PASS / 1 FAIL**，唯一 FAIL 是 **V03**

## 1. 先解决两个真机才有的问题

**① 装不上包。** 第一次 `adb install` 报 `INSTALL_FAILED_USER_RESTRICTED: Install canceled by user` —— 这不是 USB 的问题，是 HyperOS 的限制：无线调试下 `adb install` 一样被拦，要在开发者选项里打开 **「USB 安装」**。打开后一次装上。

**② 没有 root 怎么取落盘文件。** 模拟器上我用的是 `adb root` + `su 0 cat`，真机是 `user` 版，这条路不存在。改用 **`run-as`**（debug 包 debuggable）：`adb exec-out run-as forever.landc.landcnote cat files/landc_note.json`。已在模拟器上预演过，真机沿用。V15/V17 的夹具推入同理：`adb push` 到 `/data/local/tmp` 再 `run-as cp`（实测 `run-as sh -c 'cat > file'` 在 HyperOS 上静默失败，不落盘）。

## 2. V01–V03 · 启动链路

- **V01 PASS**：`Success`；`primaryCpuAbi=arm64-v8a`（系统挑的就是 arm64 那一份 .so）。
- **V02 PASS**：冷启动 `COLD / TotalTime 1207ms`；logcat 3500 行里 `UnsatisfiedLinkError`、`Failed to load native library`、`cannot locate symbol`、`panicked at`、frb 异常 **全部 0 命中**。
- **V03 FAIL** —— 这是本轮唯一的失败，也是需要甲方裁决的点。

### J1 的正面证据：so 真的加载了

不靠日志、不靠猜。本 APK 的 native 库是**不压缩、直接从 APK 里 mmap** 的（`extractNativeLibs=false`），所以 `/proc/<pid>/maps` 里没有 `/data/app/.../lib/arm64/libnote_ffi.so`，而是若干条指向 `base.apk`、offset 落在该 .so 字节区间内的映射。

做法：从 zip 本地文件头算出 `.so` 数据在 APK 里的真实起点（`0x5cfc000`，注意本地 extra 有 0x3016 字节对齐填充，用中央目录的 extra 长度会算错 0x3000），再把 4 个 `PT_LOAD` 段换算成 APK 内页对齐偏移，逐条去 maps 里找：

```
p_offset=0x0        r-- 0x5cfc000   796c2d7000-796c3c7000 r--p  OK
p_offset=0xef50c    r-x 0x5deb000   796c3ca000-796c5c5000 r-xp  OK
p_offset=0x2e9b20   rw- 0x5fe5000   796c5c8000-796c5d9000 r--p  OK(RELRO)
p_offset=0x2f9568   rw- 0x5ff5000   796c5dc000-796c5de000 rw-p  OK
```

四段全中（第三段是数据段，加载后被 mprotect 把 RELRO 区域改成只读，所以显示 `r--p` 而不是 `rw-p`，属正常加固）。`libflutter.so` 同样四段齐全，作为对照组。见 `evidence/q1/J1-native-load.txt`。

### V03 FAIL 的细节

冷启动后：

```
files/
  profileInstalled    24 B
find . -name '*.json'  → 空
```

**`landc_note.json` 不存在。** 原因在 core：

```rust
// rust/core-note/src/persist.rs:35
pub fn load_or_bootstrap(path: &Path) -> CoreResult<NoteStore> {
    if !path.exists() {
        ...
        return Ok(NoteStore::bootstrap());   // 只返回内存态，不落盘
    }
```

第一次写操作之后同一个目录里就出现了 `landc_note.json`（1206 B，带 `.bak`），说明落盘链路本身没问题，缺的只是「启动即建库」。这不是真机特有：R01 在模拟器上就已观察到同一现象。

**对 J1 的影响**：前两条（动态库加载、frb 初始化）成立；第三条（core 在私有目录建出数据文件）在冷启动时不成立。已记为 **N7（P1）**，修法很轻（bootstrap 分支里 save 一次，或首帧后 flush 一次）。

## 3. V04–V07 · 笔记域

| 用例 | 结果 | 关键事实 |
|---|---|---|
| V04 | PASS | 只输正文三行 → `title = Note_alpha_line_one`（自动取首行），三行完整 |
| V05 | PASS | G1→G2→G3 建成功；第 4 层被拒，`参数错误：已达到最大层级限制（3层）` **18 码点逐字相等**，G4 未落盘 |
| V06 | PASS | 收藏后 `is_favorite=true`，首页出现「最近文档」并列出该笔记 |
| V07 | PASS | 搜 `beta_line_two`（只在正文第二行）命中，结果行含带关键词的片段 |

V05 的片段是现场重跑的（第一次跑在 `NB1` 里，后来 V15 用 v1 夹具换掉了整个库，为了证据自包含又在新库的默认笔记本里重跑了一遍 G1/G2/G3），因此 `V05-reject.txt` 里的码点分解是当次实测，不是复述。

## 4. V08–V13 · 任务域

| 用例 | 结果 | 关键事实 |
|---|---|---|
| V08 | PASS | UI 建清单 L8 → 任务 T8 → 子任务 T8a；`T8.list_id=L8`、`T8a.parent_id=T8` 且同清单 |
| V09 | PASS | T8→T8a→T8b 后建第 4 层被拒，`（4层）` **18 码点逐字相等**；随后按返回弹「未能保存」、点「放弃退出」页面真的退出（真机上复验了 N4） |
| V10 | PASS | 勾子任务不会把父任务标完成（core 的联动是**单向**的）；把父也勾上再取消子任务 → 父被一并拉回、`completed_at` 清空 |
| V11 | PASS | 确认框「该清单下的 **3 个任务（含子任务）**会一并删除」，删后任务清零、其余清单不受影响 |
| V12 | PASS | 低/中/高 = 蓝/橙/红三色旗（逐像素：`(73,148,236)` / `(241,157,56)` / `(225,82,65)`）；JSON 写 `Urgent` 推回后与「高」同色，CLI 显示 `!!紧急` |
| V13 | PASS | 过去时间显示「已过期 11/20」且文字为红色；跨日时区测试 `2026-11-20T23:30Z` 显示为 **11/21**（+8 正确），CLI 显示 `07:30` |

**V10 有个容易误判的点**：文档写「完成时：祖先链按 core 规则联动」。实测勾选子任务后父任务**不会**变成完成 —— 这不是 bug。`store.rs:648` 的 `set_task_done` 只改自己；只有 `if !done` 分支（`:657` 起）才沿祖先链把父任务拉回未完成。所以「完成」不向上传、「取消完成」向上回滚，是设计如此。

## 5. V14–V15 · 持久化与迁移

- **V14 PASS**：force-stop 再启动（`TotalTime 834ms`），笔记、分组 F1/F2/F3、清单与三条任务（含优先级、截止时间）全部还在。
- **V15 PASS**：推入顶层无 `task_lists` 的 v1 样本后能启动、无 `invalid type: null`；做一次写操作后落盘变 `schema_version=2`、补出 `task_lists`、旧任务补 `list_id=default`，旧笔记与旧任务内容不丢。
  - 补充：**读入时就升级、写回时才落盘** —— 推入 v1 后立刻读文件仍是 `schema_version=1`，写一次才变 2。

## 6. V16–V17 · J2 形态 B / J3 双向互操作

`run-as` 取出手机上的库，用 **`note-cli`（独立进程，直接 `use core_note`，完全不经过 Flutter）** 读：

```
* 默认列表（顶层 3 项）

默认列表（默认）
  未完成 3 项
  [ ] P_med  !!紧急
  [ ] P_high  !高  截止 2026-11-21 07:30（已逾期）
  [ ] P_low  ·低  截止 2026-11-20 10:00（已逾期）
```

与手机 UI 完全一致 —— **J2 形态 B 成立**。

反向：CLI 写「来自 CLI 的任务」→ 推回 → 冷启动后待办页出现该任务 —— **J3 成立**。

## 7. 本轮新增观察（都不影响判据）

- **N7（P1）** 冷启动不建库（V03 FAIL 的根因，见上）
- **O3（P3）** 搜索片段是从正文开头截的预览（`getPreview(40)`），不是以命中位置为中心；搜正文靠后的词时片段里看不到关键词
- **O4（P3）** 截止时间在 UI 上只显示到日（`12/5` / `2026/11/20`），core 存的是毫秒、CLI 能显示 `07:30`

## 8. 自评

`self_verdict: G1_NOT_CLOSED`（按 BASELINE 第 8 节，不写 G1_FAIL）。

- R04 第一段 13 条（Q4/Q5/Q6 + V08/V09/V11，模拟器）全 PASS
- Q1 真机 V01–V17：**16 PASS / 1 FAIL**
- **J2（形态 A + 形态 B）、J3 均成立；J1 只有「启动即建库」这一条不成立**

是否接受「首写落盘」代替「启动即建库」作为 J1 的等价满足，请甲方裁决。未裁决前不写 G1_PASS。

## 9. 真机窗口约束（下一轮必须先读）

真机每天只有 **30 分钟 ~ 2 小时** 的可用窗口，今天的已经用完（22:00–23:00）。
规则写在 `DEVICE-WINDOW.md`：进窗口前把出包、夹具、自动化全部就绪，窗口内一次性跑完，
不得中途重出包、不得分多次补验。

因此下一轮如果判定 V03 要修，正确做法是：**先在本地改完并出包，进窗口只重跑 V03 这一条**（约 30 秒），
其余 16 条不重跑。

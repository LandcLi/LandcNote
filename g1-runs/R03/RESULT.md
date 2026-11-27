# R03 第一段结果（Q2 / Q3）

- 基线：`feat/rust-core @ d11111c`，测试分支 `test/g1-device @ 53186d6`
- 设备：`emulator-5554`（sdk_gphone64_x86_64 / Android 13 / x86_64 / `ro.kernel.qemu=1`）—— **模拟器**，仅用于 Q2/Q3
- APK：`d185f024afca07a94e63b7adec718845206f90d24d85b8ebfebd95a1657f250f`，130,895,295 B
- 结论：**PASS 9 / FAIL 0 / NOT_RUN 1（Q1）**，自评 **G1_NOT_CLOSED**（G1 不关闭只因缺真机）

## 0. 出包

```
bash tooling/build-apk.sh        # 退出码 0
```

脚本三步都正常：清 `armeabi-v7a` 残留 → `flutter build apk --debug --target-platform android-arm64,android-x64` → ABI 校验通过（`arm64-v8a` / `x86_64` 各有 `libflutter.so` + `libnote_ffi.so`，无 `armeabi-v7a`）。

装包前做了 `adb shell pm clear forever.landc.landcnote`，所以 Q2/Q3 是在**干净数据**上跑的（不是 R02 接着跑）。

> 构建过程中遇到一次与本轮代码无关的阻塞：D 盘可用空间为 0（`fsutil` 显示负值），第一次构建 Gradle 报 `java.io.IOException: 磁盘空间不足`。清理`build/`后并没有释放，原因是删除的产物进了回收站；经甲方确认清空回收站后可用 27.6GB，重新构建一次通过。**代码、参数都没有改动。**

## 1. Q2 · N2 回归（全部 PASS）

### Q2a 原文档步骤（标题一个字不填，只输三行正文）

打开新建页时保存按钮：

```
<node index="3" class="android.widget.Button" ... clickable="false" enabled="false" ... bounds="[954,147][1080,273]" />
```

只在正文输入 `Alpha_line_one / Beta_line_two / Gamma_line_three`（标题仍空）后，同一节点变成：

```
<node NAF="true" index="3" class="android.widget.Button" ... clickable="true" enabled="true" ... bounds="[954,147][1080,273]" />
```

完整原始行见 `evidence/Q2a-savebtn.txt`（两段是同页连续两次 dump 的原样输出）。

保存后：`title = "Alpha_line_one"`（core 的 auto_title 生效）、`content = [{"insert":"Alpha_line_one\nBeta_line_two\nGamma_line_three\n"}]`。

**没有使用「标题框输一个字符再删掉」的绕法**——那一手法本轮完全没用。

### Q2b 返回自动保存

只输 `OnlyBody`、不点保存直接返回 → 列表首位出现 `OnlyBody`，再点进去内容完整；返回时 SnackBar 是 **`已保存`**，不是「保存失败」。

### Q2c 反例：点一下编辑器不算改

打开已有笔记，在正文区点了两下（只移动光标），保存按钮**始终** `clickable="false" enabled="false"`。返回后：

- 语义树里**没有**「已保存」节点
- `json/after-Q2c.json` 与 `json/after-Q2b.json` **深比较完全相等**（不是"差不多"）
- 文档数 2 → 2，`updated_at` 未变

也就是说置脏确实是靠内容快照比对，没有退化成"收到通知就置脏"。

### Q2d 编辑已有笔记

改一个字保存：`updated_at` 1795752594613 → 1795752754021，内容变成 `Alpha_line_oneZ`，落盘生效。

## 2. Q3 · N3 回归（全部 PASS）

> 夹具说明：UI 上「新建任务」只会落进**默认清单**（`todos_page._createTask` 用 `defaultTaskList`），没有切换清单的入口，所以「清单B 里放一条 T4」在 UI 上造不出来。两层任务树是写进落盘 JSON 的，**删除动作本身全部走 UI**。

### Q3a 删除整个清单

确认框原文（`content-desc` 原样）：

```
确定删除清单「清单A」吗？
该清单下的 3 个任务（含子任务）会一并删除，无法恢复。
```

计数是 3 = T1+T2+T3（**含子任务**，不是只数顶层）。确认后：

- 待办页只剩 `T4`（截图 `Q3a-after.png`）
- 落盘：`task_lists = [(default,默认列表,True), (lb,清单B,False)]`、`tasks = [(tk_b1,T4,lb)]`

T1/T2/T3 全部消失，清单B 与 T4 不受影响。

### Q3b 删默认清单

删掉 `默认列表` 后，面板上 `B_renamed` 直接带上「默认清单」标记，落盘 `is_default=true`，T4 仍在。

### Q3c 删到空

一直删到只剩 `C_renamed`（它已自动变默认），再删掉它 → 面板出现新的 `默认列表\n默认清单`，落盘 `task_lists = [(default,默认列表,True)]`、`tasks = []`。**不是空列表**，core 的 `normalize` 正常兜底。

### Q3d 新建 / 改名

新建 `C_tmp` → 改名 `C_renamed`；再把 `清单B` 改名 `B_renamed`，验证任务归属：T4 的 `list_id` 仍是 `lb`，**名称变了、归属没变**。

顺带一个 P3 观察：新建清单的 `sort_order` 与既有清单重复（都是 2），排序可能不稳定，不影响功能。

## 3. Q3e · 两句 core 原文逐字比对（PASS）

本轮没动错误路径，但按要求实测，不是推断。两条都是 **18 码点完全相等**，未做任何归一化/trim/全角半角转换：

| 场景 | UI 显示原文 | 码点 |
|---|---|---|
| 第 4 层分组（F3 → 新建子分组 → F4b） | `参数错误：已达到最大层级限制（3层）` | `U+53C2 U+6570 U+9519 U+8BEF U+FF1A U+5DF2 U+8FBE U+5230 U+6700 U+5927 U+5C42 U+7EA7 U+9650 U+5236 U+FF08 U+0033 U+5C42 U+FF09` |
| 第 4 层任务（T3 → 添加子任务 → T4） | `参数错误：已达到最大层级限制（4层）` | 同上，第 16 个码点由 `U+0033` 换为 `U+0034` |

括号是全角 `U+FF08/U+FF09`、数字是半角 `U+0033/U+0034`、冒号是全角 `U+FF1A`——与 core 原文一致。

被拒后的落盘（`json/after-Q3e.json`）：`tasks = [T1, T2, T3]`、`folders = [F1, F2, F3]`，**T4 与 F4b 都没落盘**，拒绝是整条不写。

## 4. 新发现

### N4（P1）任务详情页在 core 拒绝保存后无法退出

`task_detail_page.dart:67` `canPop: !_hasChanges`，`onPopInvokedWithResult` 里 `await _saveTask()`；而 `_saveTask()`（`:308`）的失败分支 `catch (e) { _showCoreError(e); return; }` 只弹 SnackBar 就返回，**不复位 `_hasChanges`**。

于是「有未保存改动 + core 持续拒绝」时，返回键每次都重试同一个失败请求，页面永远退不出去：

```
第 1 次按系统返回键后仍在：新建任务 | 参数错误：已达到最大层级限制（4层）
第 2 次按系统返回键后仍在：新建任务 | 参数错误：已达到最大层级限制（4层）
```

实测只能强杀 App（我用 `force-stop` 出来的）。这和 notes 页本轮修的「失败不能退」是同一类问题，但那边留了「新建且空白直接退」的出口，任务页没有「放弃修改并退出」的入口。见 `evidence/Q3e-deadend.txt`。

注意：**这不影响 Q3e 的判据**（判据只看文案逐字一致），但用户一旦踩到超层就没有正常出口。

### N5（P3）新建清单 sort_order 与既有清单重复

见上。

## 5. Q1 · NOT_RUN

```
bash tooling/check-real-device.sh     # 退出码 1

== emulator-5554  (sdk_gphone64_x86_64)
   ro.kernel.qemu           = 1
   ro.product.cpu.abi       = x86_64
   ro.build.characteristics = emulator
   ro.hardware              = ranchu
   => 模拟器。不能用于 Q1 —— 请如实记 NOT_RUN，不要用它冒充真机。
```

按 BASELINE 4.3 直接停，没继续跑、也没记 PASS。完整输出在 `device.txt`。等 `g1-runs/R03/DEVICE-READY.md`。

## 6. 没做的事

- 其余 14 条已 PASS 的用例**没有重跑**（按 BASELINE「这轮工作量很小」）。
- 没改任何产品代码；仓库内只新增 `g1-runs/R03/`。

## 7. 交付清单

```
g1-runs/R03/
  state.yaml      ← DONE（第一段）
  RESULT.md       ← 本文件
  result.yaml     ← Q2a-Q2d / Q3a-Q3d / Q3e = PASS，Q1 = NOT_RUN
  device.txt      ← 设备属性 + check-real-device.sh 完整输出
  apk.txt         ← 出包命令、APK 指纹、ABI 校验
  env.txt         ← Flutter / Dart / rustc / NDK
  evidence/       ← 23 个：Q2a-savebtn 原始属性、Q3e 两句原文逐码点、N4 死锁、各步截图
  json/           ← 10 个落盘快照（Q2a→Q3e 逐步，含一次 Q2a 复采）
```

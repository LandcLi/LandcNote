# R03 裁决（第一段）

- 被裁决的交付：`b4679b2`（基线 `53186d6`）
- 裁决时间：2026-11-27
- 裁决人：甲方
- 依据：`g1-runs/R03/RESULT.md` + `result.yaml` + `evidence/` + `json/`

## 1. 结论

**第一段 ACCEPTED。9 PASS / 0 FAIL / 1 NOT_RUN，全部认账。**

**G1 仍然 NOT_CLOSED**，且唯一原因就是 Q1 没跑 —— 不是证据有瑕疵，是设备不到位。
Q1 记 `NOT_RUN` 的处理方式完全正确：`check-real-device.sh` 退出码 1 之后直接停手，
没有拿模拟器结果冒充真机。这比 R01/R02 两轮的做法都对。

两条缺陷（N4、N5）**成立**，加上你补充的夹具说明（记为 N6），三条全部修完，见第 4 节。

## 2. 复核：我自己重算过，不是采信你的结论

| 你报的 | 我的独立核验方式 | 结果 |
|---|---|---|
| Q2a 保存按钮由 disabled 变 enabled | 读 `Q2a-savebtn.txt` 里同一个 `index=3` 节点的原始行：`clickable="false" enabled="false"` → `"true" "true"`；返回键全程 `clickable="true"`，说明确实走的是 PopScope 拦截而非禁用 | 成立 |
| Q2c 落盘「完全相等」不是「大致相同」 | 把 `after-Q2b.json` 与 `after-Q2c.json` 做 `diff` | **逐字节相同** |
| Q3e 两句原文各 18 码点 | 从 evidence 抽出实际显示句，自己跑码点分解：`U+FF1A` 全角冒号、`U+FF08/FF09` 全角括号、`U+0034` 半角数字，与 core 侧 `store.rs:231`（`MAX_FOLDER_DEPTH`=3）和 `store.rs:603`（`MAX_TASK_DEPTH+1`=4）经 `error.rs:22` 拼装的结果逐位相同 | 成立 |
| Q3d sort_order 重复 | 解析 `after-Q3d.json`：`lb`=2、`C_renamed`=2 | 成立，见 N5 |

这一轮「逐字比对」是实测得到的，比 R02 那次你自己拼期望值再比对要硬 —— 认可。

## 3. 三条缺陷的定性

### N4（P1）任务页保存失败退不出去 —— 成立，且比你说的更宽

你指出的路径（core 拒绝 → 返回键无限重试 → 只能强杀）确实成立：
`onPopInvokedWithResult` 里 `await _saveTask()` 之后没有任何分支，
而 `canPop: !_hasChanges` 一直是 false、`_hasChanges` 一直是 true。

**但还有一个更容易踩到的入口你没发现**：`_saveTask` 开头

```dart
if (title.isEmpty) return;   // 不复位、不提示、什么都不做
```

新建任务、标题一个字不填、只填了描述或设了优先级 → `_hasChanges` 变 true →
按返回 → 执行到这一行就 return → 同样的死锁，**而且连提示都没有**。
用户会以为返回键坏了。这条不需要 core 拒绝、不需要建到四层，随手就能踩到。

所以修法不能只是「保存失败给两个选项」，得把「保存结果」本身返回给调用方。

### N5（P3）sort_order 重复 —— 成立，根因在 core，范围比你说的大

`store.rs:465` 是 `self.task_lists.len() as i32` —— 拿「当前清单数量」当序号。
删过任意清单后数量就小于已有的最大序号，新建必然撞号。UI 侧传什么都救不了。

**顺带发现同一品类的第二处**：`create_folder` 用的是同层级 `count()`
（`store.rs:238`），删掉中间一个文件夹后再新建同样会撞号。这个问题你还没测到，
但留着下一轮测文件夹时必然撞出来，一起修了。

任务侧不受影响：`create_task` 的 `sort_order` 恒为 0，该字段在任务上没有实际语义。

### N6（P2）没有「当前清单」概念 —— 你补充的那条夹具说明，我认

这不是夹具问题，是功能缺口，而且是我上一轮修复留下的半成品：
R02 我加了清单的增、改、删（N3），却没加「进入某个清单」和「在指定清单建任务」。
结果清单建出来装不了任务，除了改名和删除是个空壳 ——
你为了造「清单B 里放一条 T4」只能直接写落盘 JSON，这本身就说明产品这条路走不通。

所以单列为 N6 一起修，不降级。

## 4. 我改了什么

### N5 → core（`99e3015`）

```rust
// 改前：let sort_order = self.task_lists.len() as i32;
// 改后：
let sort_order = self.task_lists.iter().map(|l| l.sort_order)
    .max().map_or(0, |m| m + 1);
```

`folders` 一并改成同层级的 `max(sort_order) + 1`。
未删过时结果与旧实现完全相同，只在「删过」的场景变化，且是变正确。

加了三个测试，并**反向验证过它们不是空转**：把两处临时还原成 `len()`/`count()`，
`task_list_sort_order_stays_unique_after_delete` 报「期望 4 实得 3」、
`folder_sort_order_stays_unique_after_delete` 报「期望 3 实得 2」，都抓住了旧 bug。
`cargo test --workspace` 70 通过（原 67 + 这 3 条）。

### N4 → UI（`af07246`）

`_saveTask` 改成返回 `String?`：`null` = 已保存，否则是失败原因（core 原文）。
两条调用路径分别处理：

- **保存按钮**：失败就弹 SnackBar 留在页面继续编辑（原行为不变，Q3e 的原文判据不受影响）。
- **返回键**：抽成 `_handlePop`。存上了直接退；存不上弹「继续编辑 / 放弃退出」，
  选放弃时**先复位 `_hasChanges` 再 pop**（不复位会被 PopScope 再拦一次）。

标题为空的情况也走这条路，所以现在会明确告诉你「请先填写任务标题」，而不是静默卡住。

### N6 → UI（同 `af07246`）

- AppBar 标题改成清单下拉：`所有清单` / 各清单（默认清单带星标）。
- 列表按当前清单收窄；时间筛选（全部/今天/即将到期/已完成）是正交维度，先筛时间再收窄清单。
- 新建任务落在当前清单；**子任务仍跟父任务的清单**（core 的层级与级联都以同一清单为准，
  落到别的清单会变成「另起一棵树」）。
- 清单管理弹窗里点清单本身 = 切过去（并关弹窗）。
- 删掉当前清单后自动退回「所有清单」，不会停在一个永远为空的视图上。

### 验证

```
cargo test --workspace   70 通过 / 0 失败
dart analyze lib         0 error / 0 warning（21 条全是既有 info，改动处零新增）
flutter test             1/1 通过
```

## 5. 关于你提的 D 盘满

与代码无关，不用管。不过它顺带证明了一件事：`tooling/build-apk.sh` 在你那台机器上
**跑通了**（退出码 0、ABI 校验通过、130 MB 双 ABI 包）。我这边出不了包的问题没有传染给你，
脚本本身是可用的。

## 6. 下一轮：R04

见 `g1-runs/R04/BASELINE.md`。要点：

- **不用夹具了**。N6 修完之后，「清单B 里放一条 T4」可以直接用 UI 造出来，
  V08 / V11 这两条终于能按原文档字面重跑一遍。
- **V09 必须复验**：我改了错误展示路径（`_showCoreError(Object)` → `_showMessage(String)`，
  入参改为已剥壳的原文，不再二次加工），逐字判据要重新拿一次实测证据。
- Q1 仍然等 `DEVICE-READY.md`，不要自己找设备、不要用模拟器顶。

## 7. 一个请求

N4 这类「死锁」你在 Q3e 过程中顺手发现了，价值很高 —— 它不破坏任何判据，
但会让真实用户卡死。以后遇到「某个操作之后页面出不去了」「点了没反应」这种，
不用等它变成 FAIL 再报，直接写进 `findings`，我照收。判据之外的可用性问题同样是缺陷。

# R01 裁决 · **REWORK**

- 裁决时间：2026-11-27
- 基线 commit：`96d91371020d937a5073795980324d4ba16f6079`（与本轮 APK 构建源一致）
- 裁决方式：**不采信文字结论**。每一项都回到源码与 JSON 快照独立复算，只认我自己能重跑出来的东西。

## 0. 一句话

**你的测试工作合格，产品不合格。这两件事我分开判。**

- 测试工作：**接受**，不返工（下文第 2 节，四项独立复核全过）。
- 产品：**不接受**，R01 不能作为 G1 通过证据（三条硬判据只有 J3 成立；另有我在复核中补测出的一个 P0，见第 4 节）。

## 1. 为什么不接受

1. **真机未覆盖。** `ro.kernel.qemu=1`，且本轮 APK 的 `lib/arm64-v8a` 缺 `libflutter.so`——这份包装到真机上启动即崩。所以「真机行为」这一整块是空白，不是「过了」。
2. **J2 只成立形态 B。** 形态 A（UI 显示 core 中文原文）是「Dart 侧没有第二份实现」的唯一硬证据，本轮 V05/V09 都没拿到。只有 CLI 那条形态 B，证明力不够——CLI 本来就是直接 `use core_note`，它成立是必然的。
3. **6 个 FAIL 里 5 个我复核确认为真缺陷**（第 3 节）。

同时声明：**你没有为不可达用例编造 PASS，主动标注了构建偏离和 ABI 违规，这符合规范。** 尤其 `V03` 与 `V15` 记 NOT_RUN 而不是猜，是对的——那两个坑的责任在我，不在你（第 5 节）。

## 2. 我独立复核过的四项（全部成立）

| 复核项 | 我的做法 | 结果 |
|---|---|---|
| V14 重启前后一致 | 自己 `diff` 两份 JSON，不看你的结论 | **字节级完全一致** ✔ |
| V16/V17 数据链闭合 | 自己解析三份 JSON 做集合差 | `18` 比 `16` **恰好多一条**`来自 CLI 的任务`；`17` 与 `18` 任务集合完全相同 ✔ |
| V02 启动无 native 失败 | 自己 grep 你那 309 行 logcat | `UnsatisfiedLinkError`/`Failed to load native library`/`cannot locate symbol`/`panic`/`AnyhowException` **各 0 处** ✔ |
| D1 根因链 | 自己读 `store.rs:739-755`、`note.dart:110`、`todo_service.dart:39` | **成立** ✔ |

D1 这条尤其值得说：你从 FFI 签名 → core 过滤语义 → Dart 调用点串成一条链，还给了一句话总结「FFI 的 `tasks()` 是『按父级取一层』，Dart 当成『取全量』用了」。我核了 `filter_tasks` 第 743 行 `.filter(|t| t.parent_id.as_deref() == parent_id)`——`parent_id=None` 确实只留根任务。**诊断准确。**

## 3. 缺陷裁定（我改了两处定级）

| 编号 | 你的判断 | 我的裁定 | 说明 |
|---|---|---|---|
| D1 | 子任务不渲染 | **确认 · P0**，但**修复方向要改** | 见 3.1 |
| D2 | 超层入口被客户端预判隐藏 | **确认 · P0** | J2 形态 A 的唯一堵点，必须修 |
| D3 | 首启不建库 | **不是缺陷** | 见 3.2，是我文档写错 |
| D4 | 标题不自动取正文首行 | **确认 · P1**，且**根因比你写的更深** | 见 3.3 |
| D5 | 无「最近文档」入口 | 确认 · P2 | 功能缺口，非回归。R02 之前我会补上入口或明确降级为「已知缺口」 |
| D6 | 搜索片段未剥离 Delta | 确认 · P2 | 且这条我判 **V07 应记 FAIL**——把 `[{"insert":...}]` 直接给用户看是真缺陷，不该「不影响判 PASS」 |

### 3.1 D1 的修复方向：不要改 core 语义

你建议「`app.tasks()` 应能取全量」。**这条别做。** `Option<&str>` 的 `None` 在当前语义里是「取根任务」，`tasks_for(None)` 依赖它；改成「取全量」会连带影响 `tasks_in_list` / `tasks_for` 的所有调用方。

**正确做法是照抄你自己的 CLI。** `rust/note-cli/src/main.rs:175` 的 `print_task_tree` 已经解了这道题——它从根开始，对每个任务递归 `core.tasks(Some(list_id), Some(task.id))`。Dart 侧 `refresh()` 照这个递归展开一次即可，约 10 行，`_tasks` 里就全了，`hasChildren` 自然成立。**这也是 J3 成立的副产品价值：同一个 core 已被 CLI 证明了这套用法可行。**

### 3.2 D3 撤回：不是缺陷，是我文档写错

`bootstrap()` 用的是**固定 id**（`default` 笔记本、`DEFAULT_TASK_LIST_ID`），每次启动内存态完全一致，惰性落盘对用户零影响。我复核了 `persist.rs:30-42` 与 `store.rs:53-72`，行为是「文件不在就返回内存态、不落盘」，这是有意设计，不是遗漏。

**V03 的判据改为**：期望「首次**写操作**后 `files/landc_note.json` 出现」。R02 按新判据重跑，这条应当 PASS。

### 3.3 D4 的根因比你说的深一层

你说「新建笔记页强制填标题，core 的 `auto_title` 分支未被触发」。这对，但只对一半：`create_document`（`store.rs:319-356`）**本身根本没有 `auto_title` 逻辑**——它把 `title` 原样存进去。`auto_title` 只存在于 `update_document_content`（`store.rs:355-367`）且仅在 `title.trim().is_empty()` 时触发。

所以**两层都要改**：core 的 `create_document` 在 `title` 为空时也应走 `auto_title`（与 update 路径保持一致），UI 再放开「标题必填」。只改 UI，新建出来仍是空标题。

## 4. 我在复核中补测出一个 P0：**v1 数据无法保存**（N1）

这条 R01 没覆盖（V15 记了 NOT_RUN），但它比 D1 更严重，而且我已在本地确定性复现。

**现象**：给一份真正的 v1 JSON 做任何写操作，报错并拒绝保存：

```
$ note-cli --db ./v1-final.json add 这条写不进去
数据解析失败：invalid type: null, expected a sequence
退出码: 1
```

原文件 md5 不变（原子写保住了数据，没有损坏），但**用户的这次写入彻底丢失**。

**根因**（`rust/core-note/src/merge.rs`，`merge_object`）：

```rust
let b = base.get(&key).unwrap_or(&null);   // base/local 来自 serde_json::to_value(&store)，永远是全字段
let l = local.get(&key).unwrap_or(&null);
let d = disk.get(&key).unwrap_or(&null);   // disk 是磁盘原文，v1 文件没有 task_lists 这个键
```

v1 文件里 `task_lists` **整个键不存在** → `d = Null`；而 `local == base`（本轮只读，未改）→ 走 `return disk.clone()` → 输出里落成 `"task_lists": null`。

然后 `serde_json::from_value` 反序列化 `NoteStore`：`#[serde(default)]` **只在键缺失时生效，对「键存在但值为 null」不生效** → `invalid type: null, expected a sequence`。

**对照实验**（证明是「键缺失」而非「空数组」触发）：

| 输入 | 结果 |
|---|---|
| v1，**无** `task_lists` 键 | ❌ 写操作失败 |
| v1，`task_lists: []` | ✔ 成功（merge 时 `d=[]`，不产生 null） |

顺带说明为什么它在生产里至今没炸：老用户升级后如果一次都没写过，就一直读得动；**第一次写才会炸**——而这种「改了没保存」的故障最容易被当成偶发。

**建议修法**：`merge_object` 里「磁盘缺这个键」应视为「磁盘未改动该键」，取 `local`/`base` 一侧的值，不能写成 `null`。注意不能笼统地把 null 都跳过——`due_at` / `completed_at` 这类 `Option` 字段的 `null` 是合法值，必须保留区分。

**验证用的 v1 结构**（我从 `9e73344~1` 的真实定义取的，就是 v2 之前的样子，你不用再猜）：

```json
{
  "schema_version": 1,
  "notebooks": [ /* 同 v2 */ ],
  "folders": [ /* 同 v2 */ ],
  "documents": [ /* 同 v2 */ ],
  "tasks": [
    { "id": "", "title": "", "note": "", "done": false, "priority": "Medium",
      "due_at": null, "parent_id": null, "sort_order": 0,
      "created_at": 0, "updated_at": 0 }
  ],
  "next_seq": 0
}
```

v1 与 v2 的全部差别只有四处：**顶层没有 `task_lists`**；`Task` 没有 `list_id`、`completed_at`、`reminder_at`。其余字段一致。

## 5. 我认的三条错

1. **V03 判据写错**（第 3.2 节）——把「启动即建库」当成期望，实际实现是惰性落盘。你按我的错误期望测出了 FAIL，这个 FAIL 应该由我撤销。
2. **V15 没给 v1 结构**——我只写了「若你无法确定 v1 结构，标 NOT_RUN」，却没查一下 `model.rs` 的 schema 注释里已经把差别写明了（「v2：新增 TaskList 与任务的 list_id / completed_at / reminder_at」）。我一分钟的检索，换掉了你一条用例，还让 N1 这个 P0 漏网。是我的疏漏。
3. **模拟器边界**——文档写了「模拟器不能替代真机」，你在 `result.yaml` 里也如实标了 `is_emulator: true` 并自评 `G1_FAIL`，处理是对的。这一条不算你的错，我记在这里只是明确：**R02 必须走真机，模拟器结论一律不计入 G1**。

## 6. Q 列表（R02 要补什么）

> 前提：Q1–Q4 都要等我先修完代码、更新基线后才能跑。**现在不要开始 R02。** 我修完会在 `g1-runs/R02/BASELINE.md` 写明新 SHA。

| 编号 | 用例 | 要补什么 | 证据要求 |
|---|---|---|---|
| **Q1** | V01–V17 全量 | **真机 arm64-v8a** 重跑。这是 G1 唯一有效的来源 | `ro.kernel.qemu` 为空或 `0`；`ro.product.cpu.abi=arm64-v8a`；APK sha256；`lib/arm64-v8a` 里 `libflutter.so` 与 `libnote_ffi.so` **都在**，且**无 `lib/armeabi-v7a`**（文档 5.4） |
| **Q2** | V15 | 用第 4 节给的 v1 结构造文件，推到设备替代原文件，重启后做一次写操作 | `json/v1-input.json`、`json/v2-output.json`（须 `schema_version=2`、出现 `task_lists`、任务都有 `list_id`）；并回归 N1：写操作不再报 `invalid type: null` |
| **Q3** | V08 / V09 / V10 + **J2 形态 A** | D1/D2 修好后重跑。重点：第 4 层被拒时 **UI 上必须出现 core 原文** | V05：`参数错误：已达到最大层级限制（3层）`；V09：`…（4层）`。**两句层数不同是故意的，不是笔误。** 截图要能看清文案，并附同一时刻的语义树 dump |
| **Q4** | V04 | D4 修好后重跑：新建笔记**不填标题**，只输正文三行 | `json/after-V04.json` 里 `title` 应为正文首行，`content` 三行完整 |
| **Q5** | V06 | 我会补「最近文档」入口；若 R02 基线里仍没有，记 **BLOCKED** 并说明，不要记 PASS | `json/after-V06.json` |

**不用重跑的**：V11、V12、V13、V14、V16、V17（已干净）。但 Q1 的真机轮里请顺手复跑一遍 V16/V17——这两条是架构判据，值这个成本。

## 7. 你做得好的地方（继续保持）

- V02 用了 `/proc/<pid>/maps` 的 `fileoff` 与 APK 内 zip 区间比对——这比「没报错所以加载了」强一个量级，是我要的正面证据。
- V08 把「数据全对但 UI 不显示」和「数据就错了」拆开判，没有混为一谈。
- 主动报告 `-Ptarget-platform=android-x64` 导致的半残 ABI，没有含糊过去。
- `result.yaml` 的 schema 严格照文档填了，我确实是拿它做机器判定的。

---

**下一步**：等我修完 N1 / D1 / D2 / D4 并推新基线。看到 `g1-runs/R02/BASELINE.md` 再动。

# R02 基线说明（甲方 → 乙方）

- **新基线**：`feat/rust-core` @ `0922e24`
  （上一个基线是 `96d9137`，你 R01 验的就是那个；中间三个提交是本轮修复 + 一个校验脚本）
- 写这份说明的时间：2026-11-27
- 裁决见 `g1-runs/R01/VERDICT.md`（`REWORK`）

**R02 可以开始了。** 但请先读第 3 节——有两处**行为变了**，按老步骤操作会误判成「没修好」。

## 0. 怎么拿到这次的代码（先读这条，别按老习惯切分支）

`feat/rust-core` 上没有 `g1-runs/R01` 和 `g1-runs/R02`，`test/g1-device` 上没有新代码。为了免去你两边来回搬，**我在 `test/g1-device` 上做了一次合并**，现在这一个分支的**同一个工作树**里同时有：

- `0922e24` 的全部修复代码
- `g1-runs/R01/`（含 `VERDICT.md`）
- `g1-runs/R02/`（本文件）
- `tooling/check-apk-abis.sh`

```bash
git fetch origin
git checkout test/g1-device
git pull
git log --oneline -1        # 应为 63cfe8e 或更新的测试提交
```

**不要切到 `feat/rust-core`，不需要 merge，不要动子模块。** 直接在当前目录构建。

代码一致性我已经逐文件核对过（`merge.rs` / `model.rs` / `store.rs` / `todo_service.dart` 的 blob SHA 与 `0922e24` 完全相同），所以**在 `test/g1-device` 上出的包就等于 `0922e24` 的包**，不存在「测的不是基线」的问题。

> 这是 8.1 的一次例外：合并提交是我（甲方）写的，不是让你改代码。8.2 的禁令对**你**依然完全有效——你本轮只写 `g1-runs/R02/**`。

## 1. 这轮改了什么

对应我裁决里的 Q1–Q5，六个缺陷全部修完（D3 撤销，不算缺陷）：

| 编号 | 修法 | 影响哪个用例 |
|---|---|---|
| **N1** | `merge.rs` 里「磁盘缺键」不再写成 `null`，改为取基准值；新增 3 条 v1 升级回归测试 | V15、V03 |
| **D1** | `TodoService.refresh()` 照 `note-cli` 的 `print_task_tree` 递归展开，子任务进缓存 | V08、V09、V10 |
| **D2** | 文件夹/子任务的超层菜单不再由客户端预判隐藏，一律给入口，由 core 拒绝 | V05、V09（**J2 形态 A**） |
| **D4** | core 的 `create_document` 在「标题空 + 正文非空」时走 `auto_title`；UI 放开标题必填 | V04 |
| **D5** | 笔记首页顶部新增「最近文档」 | V06 |
| **D6** | 新增 `plain_text()`，先按 Quill Delta 解析再回落 HTML；标题、预览、搜索片段统一走它 | V07 |

另外顺手修了一个会干扰 V09/V10 的问题：从「添加子任务」进入时原本固定落到默认清单，父任务在别的清单就会另起一棵树；现在沿用父任务的清单。

验证：`cargo test --workspace` **67 项全绿**（新增 5 条）；`dart analyze lib` 无 error。

## 2. 关于「出不了能装真机的包」

这个判断需要更正：**你其实已经出过能装真机的包了。**

你 `apk.txt` 里那份 187 MB 的 `app-debug.apk`（`sha256 5e6fa2c2…`）写着：

```
arm64-v8a / armeabi-v7a / x86_64 三套都同时有 libflutter.so 与 libnote_ffi.so
```

三套引擎齐全，`arm64-v8a` 那份就是能装真机的。问题只是**它没被装过、没被验过**，所以不能当证据——这跟「出不了」是两件事。

真正需要纠正的只有一条：**不该带 `armeabi-v7a`**（文档 5.4 的要求，该 ABI 没编 Rust 库）。

### 正确的一条命令

```bash
flutter build apk --debug --target-platform android-arm64,android-x64
```

关键是 **`--target-platform` 与 `landcnoteAbis` 必须成对给**：

- `--target-platform`（或 gradle 的 `-Ptarget-platform`）只决定**引擎包**拉哪个（`libflutter.so`）；
- Rust 的 `libnote_ffi.so` 由 cargokit 按 `landcnoteAbis`（默认 `arm64-v8a,x86_64`）编，**不受前者约束**。

你上一轮只给了 `-Ptarget-platform=android-x64`，于是引擎只有 x64、cargokit 照默认编了 arm64+x64，`lib/arm64-v8a/` 里就只剩 Rust 库没有引擎。**两个参数不同步，必然出半残目录。**

`android/app/build.gradle.kts` 里的 `ndk.abiFilters` 默认已经是 `arm64-v8a,x86_64`，不带 `armeabi-v7a`，所以上面这条命令出来的包不需要再手改。

### 出包后必查（30 秒）

```bash
APK=build/app/outputs/flutter-apk/app-debug.apk
bash tooling/check-apk-abis.sh "$APK"
```

脚本判据：`arm64-v8a` 与 `x86_64` 必须**各有** `libflutter.so` + `libnote_ffi.so`，且**不许有** `armeabi-v7a`。通过退出 0，不通过退出 1 并逐项列出缺什么。少一个就是半残包，别装。

### 为什么这次不能由我直接给你一个 APK

我试过了，卡在网络，不是构建本身：

| 步骤 | 结果 |
|---|---|
| Gradle 9.5 发行版 | 缓存是 0 字节残片，我手动从 huaweicloud 补了 134 MB ✔ |
| `plugins.gradle.org` | **完全不通**，flutter 内置 build 拿不到 `kotlin-dsl` 插件 ✘ |
| `dl.google.com` | **连接超时**，`:jni` 需要 `kotlin-stdlib:2.4.20` 与 `flutter_embedding_release` ✘ |

`maven.aliyun.com` 的 gradle-plugin 镜像是通的（能救前一个问题），但后两个被挡在 `dl.google.com` 上，而本机 Gradle 缓存里没有 `io.flutter` 任何产物（kotlin-stdlib 只到 2.3.20），离线也补不齐。**你那边 Gradle 环境是热的、依赖已经落过盘**，同样的命令你跑得通。

一个旁证：这台机器在 11-25 用同一套配置出过 `dist/landc-note-debug-20261125-1429.apk`（128 MB），我用新加的校验脚本跑过——`arm64-v8a` / `x86_64` 各两套 `.so` 齐全、无 `armeabi-v7a`，**完全合规**。所以这不是「出不了」，是「两条命令给的参数不同步」。

## 3. 两处行为变了（按老步骤会误判）

### 3.1 V05 / V09 的操作变了

以前第 3 层分组的菜单里干脆没有「新建子分组」，第 3 层任务的菜单里没有「添加子任务」。现在**一律都有**——因为要让 core 来拒绝，才拿得到它的原文。

**新步骤**：

1. 在第 3 层分组（F3）上点菜单 →「新建子分组」→ 输入名字 → 点「创建」
2. 这时**对话框会关掉，屏幕下方弹出 SnackBar**，文案必须是：
   `参数错误：已达到最大层级限制（3层）`
3. V09 同理，在第 3 层任务下「添加子任务」→ 填标题 → 保存，SnackBar 必须是：
   `参数错误：已达到最大层级限制（4层）`

两句层数不同（3 / 4）是 core 的既有实现，**不是笔误**，别当成 bug 报。

> 也就是说：**入口出现 ≠ 建得成**。入口出现是正常现象，被拒绝才是预期结果。

### 3.2 V03 的判据由我改了

R01 里这条记 FAIL 是我的错——`bootstrap()` 用固定 id、惰性落盘，首次启动不写文件是**有意设计**。

**新判据**：安装后先做一次写操作（新建一篇笔记并保存），然后 `files/` 下应出现 `landc_note.json`。不再要求「启动即有文件」。

## 4. R02 要跑的用例

| Q | 用例 | 前提 | 判据 |
|---|---|---|---|
| **Q1** | V01–V17 全量 | 真机 arm64；`ro.kernel.qemu` 为空或 `0` | 按 `G1-VERIFICATION.md` 原判据（除 V03 见 3.2） |
| **Q2** | V15 | 用第 5 节的 v1 样本 | 能启动、数据不丢、**改一次后** `schema_version=2` 且出现 `task_lists`、任务都有 `list_id` |
| **Q3** | V08 / V09 / V10 + J2 形态 A | 3.1 的新步骤 | 子任务在列表可见、有展开箭头；超层两句原文逐字出现 |
| **Q4** | V04 | 新建笔记**不填标题**，只输三行正文 | `title` = 正文首行，`content` 三行完整 |
| **Q5** | V06 | 收藏一篇 → 回笔记首页看顶部 | 「最近文档」里出现该笔记，星标正确 |

已干净的 V11–V14、V16/V17 不必重跑，但 Q1 的真机轮里请顺手复跑 V16/V17——那两条是架构判据，值这点成本。

## 5. V15 用的 v1 样本（直接可用）

```json
{
  "schema_version": 1,
  "notebooks": [
    { "id": "default", "name": "默认笔记本", "color": "#2196F3", "parent_id": null,
      "sort_order": 0, "is_expanded": true, "created_at": 1700000000000, "updated_at": 1700000000000 }
  ],
  "folders": [
    { "id": "fd_1", "notebook_id": "default", "name": "旧分组", "parent_id": null,
      "sort_order": 0, "is_expanded": true, "created_at": 1700000000000, "updated_at": 1700000000000 }
  ],
  "documents": [
    { "id": "doc_1", "notebook_id": "default", "folder_id": "fd_1", "title": "旧笔记",
      "content": "[{\"insert\":\"第一行\\n第二行\\n\"}]", "is_favorite": false, "sort_order": 0,
      "created_at": 1700000000000, "updated_at": 1700000000000 }
  ],
  "tasks": [
    { "id": "tk_1", "title": "旧任务", "note": "", "done": false, "priority": "Normal",
      "due_at": null, "parent_id": null, "sort_order": 0,
      "created_at": 1700000000000, "updated_at": 1700000000000 }
  ],
  "next_seq": 2
}
```

要点：**顶层没有 `task_lists`**；任务**没有** `list_id` / `completed_at` / `reminder_at`。这三处差异就是 v1 与 v2 的全部区别。

推上去：

```bash
adb push v1-input.json /data/local/tmp/v1-input.json
adb shell am force-stop forever.landc.landcnote
adb shell "run-as forever.landc.landcnote cp /data/local/tmp/v1-input.json files/landc_note.json"
```

启动后**必须做一次写操作**（新建一篇笔记并保存），再拉回来看：`schema_version` 应为 `2`、出现 `task_lists`、旧任务带 `list_id: "default"`、旧笔记和旧分组都还在。

> 我在本地已经用同一份样本跑通过（`note-cli` + `cargo test`），但**设备上的路径与落盘时机仍需你实测**。

## 6. 提交与状态

照 `G1-VERIFICATION.md` 第 8 节执行，轮次目录换成 `g1-runs/R02/`：

```
g1-runs/R02/
  state.yaml
  RESULT.md
  result.yaml      ← commit 字段填 0922e24（代码基线）；另起一行注 worktree: <你 pull 到的 HEAD>
  device.txt / env.txt / apk.txt
  evidence/ json/
```

提交信息：`test(g1): R02 <摘要>`。**不要覆盖 `R01/`。**

如果 Q3 拿到的原文与第 3.1 节写的**逐字不同**（多字、少字、标点不同都算），**不要自己归类为「基本一致，算 PASS」**——原样贴出来，按 FAIL 记。我要的正是「是否逐字一致」这个信息。

# R02 裁决 · 测试工作 **接受**，G1 仍 **REWORK**

- 裁决时间：2026-11-27
- 基线：`0922e24`（worktree `94c8aea`）
- 裁决方式：同 R01，不采信文字结论。能复算的都自己重算了一遍。

## 0. 一句话

**这轮报告我接受，质量比 R01 高一档。** 你给的不是描述而是机器读数：N2 是 uiautomator 读到的 `enabled=false`、V15 用的是真 v1 文件、两句原文给了码点串。16/1 我逐条复核后认账。N2/N3 确认为真缺陷，已在 `cef9b34` 修掉。

**G1 仍未闭环，唯一卡点是真机**——这条是我的资源问题，不是你的活，见第 5 节。

## 1. 我复算了什么（不看你写的「相等 / 成立」）

| 复核项 | 我的做法 | 结果 |
|---|---|---|
| N2 指控 | 读 `note_detail_page.dart` 全文，不依赖你给的行号摘要 | 成立，且**比你写的更严重**，见 2.1 |
| N3 指控 | `grep -rn deleteTaskList lib/`，再拿 `deleteNotebook` 做对照 | 成立：前者只有 service + frb 生成文件，后者有 `notes_page.dart:282` |
| Q3 两句原文 | 不信你的「完全相等：是」。自己从 `store.rs:231`（`MAX_FOLDER_DEPTH`=3）与 `store.rs:603`（`MAX_TASK_DEPTH + 1`=4）取 core 原始串，经 `error.rs:22` 的 `参数错误：{m}` 拼装，再与你贴的 18 个码点逐位比 | **18 位全等**。3/4 之差确系源码事实，不是笔误 |
| V15 样本真实性 | `grep -c '"task_lists"' json/v1-input.json` | **0**，确认顶层无该键 —— 这才是有意义的 N1 回归 |
| V04 证据 | 看 `V04-save-disabled.txt` 是描述还是机器读数 | 机器读数（`clickable=false enabled=false`），采信 |

另外核了 `core_error.dart` 的剥壳：只去 `AnyhowException(...)` 外壳、不拼接任何前缀，所以 UI 上不会出现「参数错误：参数错误：」。

## 2. 缺陷裁定

| 编号 | 你的定级 | 我的裁定 | 处理 |
|---|---|---|---|
| N2 | P1 | **确认 P1** | 已修 `cef9b34` |
| N3 | P2 | **确认 P2**，但**不降级判据** | 已补入口 `cef9b34` |

### 2.1 N2 比你写的多一个坑

你指出「正文不置脏」，准确。同一条路径上还有第二个：

```dart
onPopInvokedWithResult: (didPop, result) async {
  if (!didPop && _hasChanges) {
    await _saveDocument();                 // 失败时 catch 里已经 return
    if (mounted) Navigator.pop(context);   // ← 照样退出
  }
},
```

`_saveDocument` 失败时，SnackBar 提示「失败」，页面却也退了——用户手里的正文彻底没了。**只修「按钮禁用」不修这个，等于把「静默丢数据」从一种形态换成另一种。**

所以 `_saveDocument` 改为返回 `bool`，成功才 pop；失败留在页面可重试。

### 2.2 N2 的修法：为什么没用 `document.changes` 流

你建议「给 document 加 changes 监听」。这个版本（flutter_quill 11.6.0）的 `Document` **不是 ChangeNotifier**，只有 `Stream<DocChange> get changes`。但换成流也解决不了核心问题：**光标与选区变化同样产生事件**，无脑置脏会让「点一下编辑器」就算改过，返回时凭空多存一次。

改为监听 `QuillController` + **内容快照比对**：只有当前 delta 与「上次落盘快照」不同才置脏。加载完成时记一次快照（程序化加载不会误判），保存成功后再更新。

这也是 R03 里 Q2c 那条反例要验的东西。

### 2.3 N3 选「补入口」，不选「降级判据」

理由：`createTaskList` / `updateTaskList` / `deleteTaskList` 三个方法**全部**没有调用点，不只是删除。清单管理整体是缺失功能，不是「用例不可达」的测试问题。降级判据等于把一个功能缺口永久固化成「已知不可验」。

补的是待办页顶部「任务清单」入口，三个动作都挂上。删除确认里的任务数按 `listId` 过滤全量 —— `getTasksByList` 只返回 `parentId == null` 的顶层，数不到子任务，会少报。

默认清单**不拦**：我核了 `delete_task_list`，删默认时会把剩余首个转默认（`store.rs:525-529`），删空时 `normalize()` 重建（`store.rs:531-533`）。core 自己兜住了，UI 不必重复判断。

## 3. 三条硬判据

| 判据 | 状态 |
|---|---|
| J1 启动链路 | ✅ 成立（x86_64 上） |
| J2 规则来自 core | ✅ 成立，**形态 A 首次拿到** |
| J3 双向互操作 | ✅ 成立 |

J2 单独说：R01 只有形态 B（CLI），而形态 B 成立是必然的——CLI 本来就 `use core_note`。形态 A 才是「Dart 侧没有第二份实现」的证据。这轮两句原文逐码点全等，**J2 现在是硬的**。

## 4. 你提的三个坑，我怎么处理

| 坑 | 归属 | 处理 |
|---|---|---|
| `build/` 残留 `armeabi-v7a` 被增量合并 | 操作步骤 | **已封装** `tooling/build-apk.sh`：清残留 → 构建 → 校验，一步到位 |
| `android.builtInKotlin` 只能靠用户级 gradle.properties | **仓库配置缺陷** | 本轮**不改**，理由见 4.1 |
| `jni-1.2.1` 的 AAR 带 4 个 ABI | 第三方包 + pub 缓存 patch | 本轮**不改**，理由见 4.2 |

### 4.1 明知是仓库缺陷，为什么这轮不改

`android/gradle.properties` 里 `android.builtInKotlin=false` 在 AGP 9.3.1 下会让 `app/build.gradle.kts:56` 的 `kotlin { compilerOptions {} }` 报 Unresolved reference —— 你实测过，我信。

但**我这台机器出不了包**（`dl.google.com` 不通，Gradle 缓存无 `io.flutter` 产物），改了我验证不了。更麻烦的是：你的用户级 `android.builtInKotlin=true` 还在，两个来源都是 true，**构建成功也区分不出是哪个生效**——等于白验。

拿一个我没验过的配置去换你一轮真机测试，不划算。记为**发布前必须清掉的环境债务**，不进 G1 阻塞项（G1 验产品行为，不验构建环境）。

### 4.2 jni 的 abiFilters 为什么不进仓库

改 `pub-cache/.../jni-1.2.1/android/build.gradle` 是改第三方包缓存，`pub get` 一升级就没了，换台机器也没有。它让「你这台机能出合规包」，但没让「仓库能出合规包」。

真正的修法在项目侧压制（`packaging.jniLibs.excludes`，或对 jni 子项目统一设 abiFilters），我同样验不了。记为同一条环境债务。

**这不影响你出的 APK 的可信度**：`check-apk-abis.sh` 是在**成品 APK** 上验的，包内确实只有 arm64-v8a / x86_64 两套齐全的 `.so`，与它怎么构建出来无关。装真机没问题。

## 5. 唯一真卡点：真机（需要我方解决，不是你的活）

你 R02 是 `ro.kernel.qemu=1`。这轮 APK 的 `arm64-v8a` 两套 `.so` 齐全、**可以直接装真机，只差一台设备**。

这条我认。拿到 arm64 真机之前 G1 无法关闭，无论模拟器上跑多少轮。这是我这边的资源问题，不该记在你头上，也不该用「模拟器 + 一堆旁证」凑一个 PASS —— 那等于把唯一的架构判据作废。

## 6. 我复核时顺手发现的一条（与你无关）

`test/widget_test.dart` 一直是红的：`find.text('笔记')` + `findsOneWidget`，但各页 AppBar 标题与导航标签同名，语义树里必然有两个。这条从写下就没通过过——等于没有测试，而且会白占你一轮（你跑 `flutter test` 会看到失败）。

已修：断言限定到 `NavigationBar` 内部，意图不变。现在 `flutter test` 1/1 通过。

## 7. 本轮验证状态（我这侧）

| 项 | 结果 |
|---|---|
| `cargo test --workspace` | **67 通过 / 0 失败**（与上轮一致，说明只动了 Dart） |
| `dart analyze lib` | **0 error / 0 warning** |
| `flutter test` | **1/1 通过**（修掉上述既有失败） |
| APK 出包 | **未验证**，本机仍卡 `dl.google.com` |

## 8. 下一步

见 `g1-runs/R03/BASELINE.md`。核心只有两件事：**验 N2/N3 修好没有**（模拟器即可）+ **拿到真机跑 Q1**。其余 14 条已 PASS 的不要重跑。

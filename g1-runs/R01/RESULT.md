# G1 验证结果 · R01

- 提交：`96d91371020d937a5073795980324d4ba16f6079`（`feat/rust-core` 的 HEAD，未改任何代码）
- 设备：`sdk_gphone64_x86_64`（AVD Pixel_7_2）/ Android 13（SDK 33）/ x86_64 / serial `emulator-5554`
- 真机确认：**`ro.kernel.qemu` = `1` → 是模拟器，不是真机**。本轮是「无真机时的替代方案」，
  按用户明确选择「用模拟器先跑全量」执行，`result.yaml` 里 `is_emulator: true`
- APK：sha256 `550bad6b5682b650…`，80,130,405 B（76.4 MiB），已从设备回读校验，与本机产物一致
- 结果：**PASS 9 / FAIL 6 / NOT_RUN 2**（V01–V17 全列，一条没省）

## 三条硬判据

| 判据 | 结论 | 证据 |
|---|---|---|
| J1 启动链路（so 加载 + FFI 初始化 + 建库） | ⚠️ **部分成立**：so 加载 ✔、frb 初始化 ✔、**首启建库 ✘** | `evidence/V02-native-load.txt`（`/proc/<pid>/maps` 里 `libnote_ffi.so` 有可执行映射）、`evidence/V03-files.txt` |
| J2 规则来自 core（显示 core 原文错误） | ⚠️ **只成立形态 B**：形态 A 两次都没拿到 | 形态 B：`evidence/V16-cli.txt`；形态 A 缺失：`evidence/V05-reject.txt`、`evidence/V09.txt` |
| J3 双向互操作（手机↔CLI） | ✅ 成立 | `evidence/V16-cli.txt`、`evidence/V17-cliwrite.txt`、`json/16..18` |

J1 的「建库」这一环：首启后 `files/` 下只有 `profileInstalled`，没有 `landc_note.json`。
不是权限问题，是 core 的 `load_or_bootstrap` 在文件缺失时只返回内存态、不落盘（`rust/core-note/src/persist.rs`），
真正写文件发生在第一次写操作之后。所以「core 启动即在私有目录建出数据文件」这个表述与实现不符，
要么改文档措辞成「首次写入时建库」，要么 core 改成启动即落盘。

J2 的形态 A（让 UI 显示 core 的中文错误原文）本轮**两次尝试都没成功**，原因见缺陷 D1、D2：
超层入口在客户端就被藏掉了，core 根本没被调用，所以拿不到「参数错误：已达到最大层级限制（3层）/（4层）」。

## 逐条结果

| ID | 结果 | 说明 |
|---|---|---|
| V01 | PASS | `Success` + `package:forever.landc.landcnote` |
| V02 | PASS | 冷启动约 5 秒出首屏；logcat 309 行里 5 类失败关键字 0 处；另用进程 maps 正面证明 `libnote_ffi.so` 已加载 |
| V03 | **FAIL** | 期望 `files/landc_note.json` 存在；实际首启只有 `profileInstalled`。core 懒落盘（见上） |
| V04 | **FAIL** | 期望 标题自动取正文首行 + 正文完整；实际 正文三行完整落盘 ✔，但标题是手工输入的 `Alpha_Note`，core 的 `auto_title` 分支未被触发（新建笔记页强制填标题） |
| V05 | **FAIL** | 期望 第 4 层被拒 + UI 显示 core 原文（3层）；实际 F1→F2→F3 三层建成 ✔，但第 3 层菜单里「新建子分组」直接不出现，客户端预判拦下，core 原文未出现 |
| V06 | **FAIL** | 期望 收藏生效 + 最近文档出现；实际 `is_favorite` true ✔，但 UI 无「最近文档」入口（`recentDocuments` 在 Dart 层无调用点） |
| V07 | PASS | 搜 `Gamma` 命中 `Alpha_Note` 并显示片段 ✔。缺陷：片段是未剥离的 Quill Delta 原始 JSON |
| V08 | **FAIL** | 期望 清单/任务/子任务建成 **且树显示层级**；实际数据全对（`C_Sub.parent_id = P_Task` 已落盘）✔，但列表只显示根任务、无展开箭头（缺陷 D1） |
| V09 | **NOT_RUN** | 无法构造第 4 层：子任务行不渲染 → 点不到「添加子任务」→ 连第 3 层都建不出。core 的超层拒绝分支本轮完全没被触达 |
| V10 | **FAIL** | 期望 勾选子任务→取消→父任务被拉回；实际只能动根任务：勾选 `done=true/completed_at=1795714301623`、取消 `completed_at=null` ✔，但子任务复选框不可达，祖先链联动未在 UI 观察到（core 侧规则存在于 `store.rs:634-651`） |
| V11 | PASS | 删除清单后父任务与子任务级联消失，CLI 写入的任务不受影响 |
| V12 | PASS | JSON 里改成 `Urgent` 推回重启 → 详情页显示「优先级 高」、列表红旗，回写归一化为 `High`；core 5 档 → Dart 4 档映射成立 |
| V13 | PASS | `due_at=1793491200000` → 列表「已过期 11/1」标红；CLI 同值读作「截止 2026-11-01 08:00（已逾期）」，东八区正确 |
| V14 | PASS | force-stop 重启前后 JSON 深比较完全一致（notebooks 1 / folders 3 / documents 1 / task_lists 1 / tasks 3） |
| V15 | **NOT_RUN** | 无法在不改仓库文件的前提下确定 v1 schema 的完整字段集，不猜，标 NOT_RUN |
| V16 | PASS | `note-cli`（独立进程，直接 `use core_note`）读出「Task_A !!紧急 截止 2026-11-01 08:00（已逾期）/ [ ] Task_B」「📓 默认笔记本 📁 F1 📄 Alpha_Note」「笔记本 1｜文件夹 3｜文档 1｜任务 2」→ J2 形态 B 成立 |
| V17 | PASS | CLI 写「来自 CLI 的任务」→ 推回 → force-stop 重启 → App 列表出现该任务，回读一致 → J3 成立 |

## 缺陷清单（只报告，未修）

| # | 缺陷 | 位置（只读定位） | 影响用例 |
|---|---|---|---|
| D1 | **子任务在列表里不渲染，含子任务的行没有展开箭头** | `lib/core/data/services/todo_service.dart:39` 调 `app.tasks()` 两个可选参数都没传；FFI 是 `tasks({listId, parentId})`，core 侧 `filter_tasks` 按 `parent_id == None` 过滤 ⇒ 不传就等于「只要根任务」，子任务永远进不了 Dart 缓存，`todos_page.dart:231` 的 `hasChildren` 恒为 false | V08、V09、V10 |
| D2 | **分组/任务超层时客户端预判隐藏入口，core 的拒绝原文永不出现** | `notebook_detail_page.dart` 的 `_canCreateFolder`、`todoService.canCreateSubTask` | V05、V09（J2 形态 A 缺失） |
| D3 | **首次启动不建库，懒落盘** | `rust/core-note/src/persist.rs` 的 `load_or_bootstrap` | V03、J1 |
| D4 | **笔记标题不会自动取正文首行** | 新建笔记页强制要求填标题，core 的 `create_document` 只在 `title.trim().is_empty()` 时 `auto_title` | V04 |
| D5 | **「最近文档」入口不存在** | Dart 层 `recentDocuments` 无调用点 | V06 |
| D6 | **搜索片段未剥离富文本** | 直接把 `[{"insert":"…"}]` 显示给用户 | V07（不影响判 PASS） |

## 未验证的部分

1. **真机（arm64-v8a）全部用例**——本轮只有 x86_64 模拟器，`ro.kernel.qemu=1`。按文档要求，模拟器结论不能替代真机。
2. **本轮的 APK 装不到真机上**：这份包 `lib/arm64-v8a/libflutter.so` 缺失（详见下节构建偏离），装真机会启动即崩。
3. **V09 / J2 形态 A**：没拿到 core 的超层原文（原因 D1+D2）。
4. **V15**：v1→v2 迁移未构造。
5. **fat 双 ABI 包**：本轮实际跑的是单平台包；构建目录里另有一份 187 MB 三 ABI 完整包（sha256 `5e6fa2c2…`），但没装、没验。

## 构建偏离（重要，影响你对结论的采信范围）

文档 5.3 的 `flutter build apk --debug` 在本机走不通，三条链全断：
`storage.googleapis.com` 不可达（引擎 jar 下不来）、Maven Central ~4 KB/s、`AGP 9.3.1` 下 `android.builtInKotlin` 与插件的 `kotlinOptions` 冲突。
实际出包命令：

```bash
./gradlew assembleDebug \
   -Pandroid.builtInKotlin=true \
   -Ptarget-platform=android-x64 \
   -PlandcnoteAbis=x86_64
```

后果：`-Ptarget-platform=android-x64` 让 Flutter 插件只拷 x86_64 的引擎 so，于是
`lib/arm64-v8a/`、`lib/armeabi-v7a/` 里只有 `libnote_ffi.so` + `libdartjni.so`、**没有 `libflutter.so`**。
这正是文档 5.3 警告的「引擎有、Rust 库没有」的反向版本。
另外为编译通过，本机对 `D:/LandC/pub-cache` 下三个第三方插件的 `android/build.gradle` 做了临时 patch
（`quill_native_bridge_android-0.0.1+2`、`jni-1.2.1`、`jni_flutter-1.1.0`：注释 `apply plugin: "kotlin-android"`、`compileSdk` 改 `compileSdkVersion`、删 `kotlinOptions`），
原件已备份 `.orig`。**仓库文件一个都没改**（`git status` 只有 `g1-runs/`）。

基线检查做了：`cargo test --workspace --locked` **62 项全绿**。

## 给甲方的判断依据

- **能采信的**：J3 是干净的跨进程证据（`note-cli` 完全不经过 Flutter）；V12/V13/V14/V11 的 JSON 快照都能逐字段复核；D1 的根因是从 FFI 签名 → core 过滤语义 → Dart 调用点一条链对上的，不是猜的。
- **不能采信的**：任何关于「真机行为」的结论。包括「没崩」——本包在 arm64 上连引擎都缺。
- **自评 `G1_FAIL` 的两个理由**：① 真机硬判据完全未覆盖，且本轮 APK 上不了真机；② J2 形态 A 未取得（V05/V09）+ J1 首启建库不成立。
- **建议的下一轮顺序**：先修 D1（一行参数的事：`app.tasks()` 应能取全量，或 Dart 侧按 `listId` 逐层取，跟文件夹的 `child_folders` 对齐），D1 修好 V08/V09/V10 才有意义；D2 决定 J2 形态 A 到底能不能拿到，可能需要 core 侧提供「绕过预判直接调用」的调试入口，或干脆把超层判断从 UI 挪走；然后出 arm64 真机包重跑全量。

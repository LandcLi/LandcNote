# G1 验证结果 · R02

- 代码基线：**`0922e24`**（BASELINE.md 指定；本轮把该基线的修复内容合并到了测试分支）
- worktree HEAD：`94c8aeafe375f13cc0789e22cd332b5946b98128`（`test/g1-device`，甲方合并提交）
- 设备：`sdk_gphone64_x86_64`（AVD Pixel_7_2）/ Android 13 / x86_64 / `emulator-5554`
- 真机确认：**`ro.kernel.qemu` = `1` → 仍是模拟器**，`result.yaml` 里 `is_emulator: true`
- APK：`b5938ffb3557abe2…`，130,956,095 B（124.9 MiB）
- ABI 校验：`bash tooling/check-apk-abis.sh` **退出码 0**（arm64-v8a / x86_64 各有 `libflutter.so` + `libnote_ffi.so`，无 `armeabi-v7a`）
- 结果：**PASS 16 / FAIL 1 / NOT_RUN 0**

## 三条硬判据

| 判据 | 结论 | 证据 |
|---|---|---|
| J1 启动链路（so 加载 + FFI 初始化 + 建库） | ✅ **成立** | `evidence/V02-native-load.txt`（maps fileoff 命中 `libnote_ffi.so`）、`evidence/V03-files.txt`（首次写操作后落盘） |
| J2 规则来自 core（显示 core 原文） | ✅ **成立**（形态 A + 形态 B 都有） | 形态 A：`evidence/V05-reject.txt`（3层）、`evidence/V09-reject.txt`（4层）；形态 B：`evidence/V16-cli.txt` |
| J3 双向互操作 | ✅ 成立 | `evidence/V16-cli.txt`、`evidence/V17-cliwrite.txt`、`json/16..18` |

**两句 core 原文逐字符都一致**，不是「基本一致」：

| 用例 | UI 显示（语义树 content-desc 原文） | core 源码里的期望 | 逐字符相等 |
|---|---|---|---|
| V05 | `参数错误：已达到最大层级限制（3层）` | `参数错误：已达到最大层级限制（3层）` | ✔（码点逐位相同） |
| V09 | `参数错误：已达到最大层级限制（4层）` | `参数错误：已达到最大层级限制（4层）` | ✔（码点逐位相同） |

两句确实差一个数字（3 / 4），对应 `MAX_FOLDER_DEPTH` 与 `MAX_TASK_DEPTH + 1`，**不是 bug**，按你说的没有报成缺陷。
码点串见两份 `*-reject.txt`，可以用脚本直接比。

## 逐条结果

| ID | 结果 | 说明 |
|---|---|---|
| V01 | PASS | 安装 Success；`package:forever.landc.landcnote` |
| V02 | PASS | COLD 启动 5606 ms；6 类失败关键字 0 处；maps 证明 `libnote_ffi.so` 已映射 |
| V03 | PASS | 按新判据：首启只有 `profileInstalled`，首次写操作后出现 `landc_note.json` + `.bak` |
| V04 | **FAIL** | core 的 auto_title 已生效（标题被补成 `Alpha_line_one`），但 UI 的保存按钮在「只输正文」时是禁用的，按文档步骤无法完成保存（详见下面「新发现」） |
| V05 | PASS | 三层建成 + 第 4 层被 core 拒绝，原文逐字符一致 → **J2 形态 A 拿下** |
| V06 | PASS | 收藏生效；「最近文档」出现该笔记并显示实心星标 |
| V07 | PASS | 命中 + 片段为纯文本（不再是 Quill Delta 原始串） |
| V08 | PASS | 三层树正确渲染、展开箭头可用、重启后仍在（D1 修复生效） |
| V09 | PASS | 第 4 层任务被 core 拒绝，原文逐字符一致；T4 未落盘 |
| V10 | PASS | 取消勾选 T3 → T1/T2 的 `completed_at` 一并清空（祖先链联动可见） |
| V11 | PASS | 删除 T1 → T2/T3 级联消失（清单级删除无 UI 入口，见「未验证」） |
| V12 | PASS | `Urgent` 显示为「高」+ 红旗；低/中/高显示正常 |
| V13 | PASS | 「已过期 11/1」标红；`due_at=1793491200000` = 2026-11-01 08:00 +08:00 |
| V14 | PASS | 重启前后 JSON 深比较相等 |
| V15 | PASS | v1→v2 迁移成功：`schema_version=2`、出现 `task_lists`、旧任务补 `list_id=default`、旧数据不丢、**null 报错不再出现**（N1 回归通过） |
| V16 | PASS | CLI 跨进程读出手机数据 |
| V17 | PASS | CLI 写入 → 推回 → 重启后 App 显示 |

## 这轮确认修好的（对照 R01）

| 编号 | R01 表现 | R02 观察 |
|---|---|---|
| N1 | v1 文件一次写操作就 `invalid type: null, expected a sequence` | 同一份 v1 样本，写操作成功，迁移到 v2（V15） |
| D1 | 列表不渲染子任务、无展开箭头 | 三层树带缩进与箭头，重启后仍在（V08）、祖先链联动可见（V10） |
| D2 | 超层入口被客户端隐藏，core 原文永不出现 | 入口一律出现，core 拒绝并原样显示（V05/V09） |
| D4 | 标题不会自动取正文首行 | **core 已修好**：空标题保存后标题变成正文首行；UI 侧另有阻断（见下） |
| D5 | 无「最近文档」入口 | 首页顶部有「最近文档」，收藏后带星标（V06） |
| D6 | 搜索片段是 Quill JSON | 片段纯文本（V07） |

## 新发现的问题（只报告，未修）

### N2 · P1 · 只输入正文时「保存」按钮禁用、返回也不保存，正文会丢

- 位置：`lib/features/notes/presentation/pages/note_detail_page.dart`
  - 第 30 行 `bool _hasChanges = false;`
  - 第 123 行 `onChanged: (_) => setState(() => _hasChanges = true)` —— **只有标题输入框**会置位
  - 第 103 行 `onPressed: _hasChanges ? _saveDocument : null` —— 保存按钮随之禁用
  - 第 77 行 `canPop: !_hasChanges` —— 返回时也不触发保存
- 观察：只在正文输入 `OnlyBody`、标题留空时，语义树读到保存按钮 `clickable=false enabled=false`
  （`evidence/V04-save-disabled.txt`）。
- 后果：用户「只写正文不写标题」然后返回/点保存，这次输入**完全丢失**，且没有任何提示。
  这正好是 Q4 想验的路径，所以 V04 记 FAIL —— core 修好了，UI 的改动追踪没跟上。
- 修法建议（供参考）：给 Quill 的 document 加 changes 监听置位 `_hasChanges`，
  或在 `QuillEditorConfig` 里挂 `onContentChanged`；保存按钮不要只看标题。

### N3 · P2 · 「删除整个清单」没有 UI 入口

`todo_service.deleteTaskList()` 在 lib/ 下没有任何调用点（grep 只命中 service 与 frb 生成文件），
所以文档 V11 的清单级删除动作在这个 build 里点不出来。V11 记 PASS 是因为**父→子级联删除可观察**，
但「清单连同其下所有任务一并消失」这层没验到。

## 未验证的部分

1. **真机（arm64-v8a）全量**：本轮仍是 x86_64 模拟器（`ro.kernel.qemu=1`）。
   Q1 的硬要求「真机」**未满足**，这是自评 `G1_FAIL` 的主要原因。
   不过这次 APK 的 `lib/arm64-v8a` 里 `libflutter.so` 与 `libnote_ffi.so` **都在**、且无 `armeabi-v7a`
   （`tooling/check-apk-abis.sh` 退出码 0），也就是说**这次真的可以直接装真机**，只差一台设备。
2. **清单级删除**（N3）：无 UI 路径。
3. **V15 的设备侧迁移路径**只覆盖了「v1 文件 + 一次新建笔记」；重命名/删除等写操作未逐条覆盖。

## 关于构建（这次按你给的那一条命令）

```bash
flutter build apk --debug --target-platform android-arm64,android-x64
```

`--target-platform` 与 `landcnoteAbis` 这次是成对的，`check-apk-abis.sh` 退出码 0。

但第一次出包**没通过校验**，原因不是参数：`build/` 里还留着 R01 那轮全 ABI 构建的
`rust_lib_landc_note/jniLibs/.../armeabi-v7a/libnote_ffi.so`，被增量合并进了包里
（`[多余] lib/armeabi-v7a/ 存在`）。清掉 build 里所有 `armeabi-v7a` 目录重出后通过。

另外，为了让这条命令原样跑通，本机有 4 处**仓库之外**的改动（都不影响你核对代码）：

1. `~/.gradle/gradle.properties` 追加 `android.builtInKotlin=true`
   —— 仓库 `android/gradle.properties` 写死 `false`，AGP 9.3.1 下 `app/build.gradle.kts:56` 的
   `kotlin { compilerOptions {} }` 会 Unresolved reference。`-P` 传不进 `flutter build`；
   `ORG_GRADLE_PROJECT_*` 实测优先级低于项目 gradle.properties；init 脚本设 extraProperty 只改到
   `findProperty`、AGP 读不到。用户级 gradle.properties 是唯一不改仓库又生效的位置（原件已备份）。
2. `D:\LandC\pub-cache\...\jni-1.2.1\android\build.gradle` 加 `ndk.abiFilters 'arm64-v8a','x86_64'`
   —— 该插件 CMake 默认编 4 个 ABI，`armeabi-v7a/libdartjni.so` 会进包，违反 5.4。
3. `~/.gradle/init.d/zz-landcnote-mirror.gradle`（R01 起就有）：腾讯云 maven 镜像。
4. R01 起就有的 3 个 pub 缓存插件 patch（`quill_native_bridge_android` / `jni` / `jni_flutter`）。

仓库文件零改动：`git status` 只有 `g1-runs/R02/` 未跟踪，**没有覆盖 `R01/`**。

## 给甲方的判断依据

- **可以采信的**：两句 core 原文是逐码点比对过的（不是肉眼「看着一样」）；V15 的迁移结果是
  「同一份 v1 文件在设备上写完再拉回来」得出的，不是本地 CLI 模拟；V10 的祖先链是逐层勾选后
  取消最底层得到的，`completed_at` 三个值都贴了。
- **不要采信的**：任何「真机行为」结论。J1/J2/J3 在 x86_64 上都成立了，但真机未覆盖这一条
  仍然足以让 G1 不通过 —— 所以自评 `G1_FAIL`。
- **建议的下一步**：① 修 N2（改动追踪），这挡着 Q4 的真实用户路径；
  ② N3 要么补清单管理入口，要么把 V11 的判据改成「父→子级联」；
  ③ 找一台 arm64 真机装本轮这个 APK 重跑一遍 —— 包已经是合规的，只差设备。

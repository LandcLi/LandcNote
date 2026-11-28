# R06 真机执行结果（只跑六步自动化）

- 执行时间：2026-11-28 22:18–22:21
- 设备：`192.168.0.101:41605` / REDMI K80 Pro（`24122RKC7C` / `miro` / Android 17 / arm64-v8a）
- 退出码：**2**（14 PASS / 0 FAIL / 1 项待人看；脚本三态里 2 = 有脚本无法断言的项，不是失败）
- 证据目录：`g1-runs/R06/`（`result.json` 未手改，原样由脚本产出）

**本文件只记录实测，不做 G1 裁决。** 六步之外的东西见第 5 节「没验到的」。

---

## 1. 被测物与被执行命令

| 项 | 值 |
|---|---|
| 实际被测包 | `96214e3d7b19947500c36cc6db8571b83c2d6b1fb54c4b3908481546b10cdb93` / 155,501,837 B / 06:54:46 |
| 派工单指定包 | `1a9f5ea2…d02ca8` / 134,865,963 B / 09:47 |
| 设备校验 | `tooling/check-real-device.sh` 退出码 0：`ro.kernel.qemu` 空、`arm64-v8a`、`ro.hardware=qcom` |
| ABI 校验 | arm64-v8a / x86_64 均带 `libnote_ffi.so`，无 armeabi-v7a |

```bash
ADB=<adb> bash tooling/g1.sh \
  --expect 96214e3d7b19947500c36cc6db8571b83c2d6b1fb54c4b3908481546b10cdb93 \
  --allow-stale-apk \
  --serial 192.168.0.101:41605 \
  --out g1-runs/R06
```

### 1.1 四处与派工单字面不一致，逐条交代

**① 待测包不同 —— 派工单那份不在这台机器上。**
`build/app/outputs/flutter-apk/` 与 `build/app/outputs/apk/debug/` 下是同一个文件，都是 06:54 那份
（`96214e3d…`，155.5 MB）；`dist/` 为空；`D:\LandC` 与 Downloads 下都没有第三份 APK。
派工单要的 `1a9f5ea2…`（134.8 MB，09:47）没有落到本机。

处理：用磁盘上这份跑，**并把 `--expect` 设成它的真实 sha256**（而不是留空绕过闸门），
这样「装进去的就是我核对过的那一份」这条断言仍然生效。
两份是同源代码族的两个构建产物（都含 N7 的 `persist.rs` save 修复），差别是构建机/路径不同 ——
但与 BASELINE §8 记的指纹**不等**，所以本轮的「被测物」以本表第一行为准。

**② `tooling/g1.sh` 不在 `test/g1-device` 上。**
它只存在于 `feat/rust-core`（`7c0bf9c`），本地磁盘无副本；`test/g1-device @ c097998` 的
`tooling/` 里没有它（派工单要求的「先 checkout feat/rust-core 再 checkout test/g1-device」
切回来时会把它一起切走）。

处理：`git checkout feat/rust-core -- tooling/g1.sh` **只取这一个文件**，未合并 `feat/rust-core`
的任何 rust 代码；跑完已从工作区移除，本目录不含该脚本。

**③ 两台设备同时在线**（`emulator-5554` + 真机），所以必须 `--serial`；
不带会按「有 2 台设备」`exit 2`。未关闭模拟器。

**④ `--allow-stale-apk` 生效**，脚本列出 8 个比包新的文件：
`note_service.dart`、`todo_service.dart`、`injection.dart`、`document.dart`、`task.dart`、
`core_error.dart`、`notebook_detail_page.dart`、`notes_page.dart`。
**包里是这些文件的旧版本**，所以本轮结果不代表它们的新实现（见第 5 节）。

---

## 2. 六步逐条

| 步骤 | 断言 | 结果 | 证据 |
|---|---|---|---|
| 0/6 环境闸门 | 设备 / 指纹 / ABI | 通过 | `device.txt`、`apk.txt`、`run.log` |
| 1/6 卸载 | V00-卸载：`pm path` 为空、私有目录随包删除（`run-as: unknown package`） | **PASS** | `run.log` |
| 1/6 安装 | V01-安装：`adb install` 返回 `Success`；V01-包已注册：`package:...base.apk` | **PASS** | `evidence-V01-install.txt` |
| 2/6 冷启动 | `LaunchState: COLD`、`TotalTime: 1672ms`、`WaitTime: 1675ms` | 记录 | `evidence-V02-amstart.txt` |
| 2/6 存活 | V02-进程存活：`pid=13277`，15s 后仍在 | **PASS** | `run.log` |
| 2/6 崩溃扫描 | V02-加载与崩溃：logcat 184 行，无 `UnsatisfiedLinkError` / `Failed to load native library` / `cannot locate symbol` / `dlopen failed` / `panicked at` / `FATAL EXCEPTION` | **PASS** | `logcat-boot.txt` |
| 3/6 首开建库 | V03-库文件存在：`-rw------- 585 2026-11-28 22:19 landc_note.json` | **PASS** | `evidence-V03-files.txt` |
| 3/6 可读 | V03-库可读：585 bytes → `json/00-before.json` | **PASS** | `json/00-before.json` |
| 3/6 结构 | V03-v2 结构：`schema_version=2`、`notebooks=[default:默认笔记本]`、`task_lists=[default:默认列表]`、documents 0、tasks 0 | **PASS** | `json/00-before.json` |
| 4/6 重启 | V14-进程已杀：`force-stop` 后 `pidof` 为空 | **PASS** | `run.log` |
| 4/6 落盘 | V14-重启后库还在：两次字节一致，`sha256 6eddf386…` | **PASS** | `json/00-before.json` / `json/after-restart.json` |
| 5/6 CLI 读 | V16-CLI 读手机库：笔记本 1｜文件夹 0｜文档 0｜任务 0 | **PASS** | `evidence-V16-lists.txt` |
| 5/6 CLI 写 | V17-CLI 写入：`已创建任务：tk_1795875602471_1  来自 CLI 的任务 222002` | **PASS** | `evidence-V17-cliwrite.txt` |
| 5/6 未写坏 | V17-原有数据未被写坏：原有条目全在，任务 +1 | **PASS** | `json/18-pushed-back.json` |
| 5/6 重启后 | V17-重启后库里有 CLI 那条：`来自 CLI 的任务 222002` 在 `18-pushed-back.json` | **PASS** | `json/18-pushed-back.json` |
| 5/6 渲染 | V17-界面可见（脚本只能验库） | **待人看 → 已确认** | 见第 3 节 |

合计：**14 PASS / 0 FAIL / 1 待人看（已确认）/ 0 aborted**。

---

## 3. 脚本证不了、人眼看的三件

**① 冷启动 15 秒内首屏是否出来** —— 出来了，没有白屏。
`evidence-V17-now.png`（22:20 截）：笔记页显示「默认笔记本 / 0 篇笔记」，
底部三个标签「笔记 / 待办 / 设置」全部渲染完成。配合 `TotalTime 1672ms`。

**② V17 推回重启后待办页是否真有那条** —— 有。
`evidence-V17-todo.png`（22:21 截，点了底部「待办」）：列表首条为「来自 CLI 的任务
222002」（标题折成两行），未勾选，带旗标与行内菜单。与 `18-pushed-back.json` 里的
`tk_1795875602471_1` 对得上。

**③ V14 是否需要 diff 两份 json** —— 不需要。
`V14-字节一致性` 不是 `MANUAL`，脚本判的是 `V14-重启后库还在 两次字节一致`；
我另核了一次：`00-before.json` 与 `after-restart.json` 的 sha256 都是
`6eddf386b92d16989cb902be5a332e5e70c21755e7129c57b8ce00926fc6d835`，字节完全相同，无差异可 diff。

**另记一条（派工单要求观察）**：`files/` 下**没有** `landc_note.json.bak`，
只有 `landc_note.json`（585 B）与 Flutter 自己的 `profileInstalled`（24 B）。
说明冷启动这条路径只写了一次，没有变成「每次启动都写一次」。

---

## 4. 数据保护（卸载是有损步骤）

手机上原有库已先备份到 `json/00-phone-backup.json`（**2605 B，含实际笔记与清单**，
非空壳）。`1/6` 的 `adb uninstall` 把它从设备上清掉了 —— 这是派工单明确允许的步骤，
备份件留在证据目录里。

---

## 5. 本轮明确没验到的（不要当成 PASS）

1. **V04–V13、V15**：未跑。派工单要求只跑六步自动化，这些不在范围内。
2. **权限 / 票相关判据：一份都不能作证。** 本包不含 `feat/rust-core` 今晚的改动
   （`7c0bf9c` 票落地、`058133b` 业务方法降 `pub(crate)`），包里的 core 是旧语义。
3. **第 1.1 ④ 列的 8 个 dart 文件对应的行为**：包里是旧版本，实测结论不覆盖新实现。
4. ~~**L1 / L2（`tooling/verify.sh`、`flutter test`）**：本轮没跑。~~
   → 真机六步跑完后补跑了，见第 7 节。已跑的不是 `flutter test`，`verify.sh` 走的是 `flutter analyze`。
5. **`test/g1-device` 上的 `tooling/g1.sh` 缺失**：不是本轮的验证结果，但会挡住下一轮复跑，
   需要一次正式提交把工具脚本并进测试分支。

---

## 6. 复现

```bash
# 设备
adb connect 192.168.0.101:41605
ADB=<adb> bash tooling/check-real-device.sh 192.168.0.101:41605

# 六步（g1.sh 需先存在于 tooling/ 下）
ADB=<adb> bash tooling/g1.sh \
  --expect 96214e3d7b19947500c36cc6db8571b83c2d6b1fb54c4b3908481546b10cdb93 \
  --allow-stale-apk --serial 192.168.0.101:41605 --out g1-runs/R06
echo "exit=$?"    # 2 = 有待人看项，不是失败
```

---

## 7. 补跑：L1 / L2（真机六步之后）

真机做完接着跑的，`bash tooling/verify.sh` → **exit 0**，通过 2 项 / 跳过 1 项。

| 项 | 结果 | 证据 |
|---|---|---|
| Rust 全量测试 | `cargo test --workspace --locked`：**72 passed / 0 failed** | `evidence-L1-rust-full.txt` |
| Flutter 静态检查 | `flutter analyze`：**10 issues，全为 `info`**，无 error / warning | `evidence-L1L2-verify.txt` |
| APK ABI 校验 | **跳过** —— `dist/` 下没有 APK | 同上 |

两条要说明的：

**① `verify.sh` 屏幕上只打 Rust 结果的尾部**，看着像只跑了 7 条 ffi 用例。实际执行的是
`cargo test --workspace --locked`（见脚本第 50 行），72 条的完整明细我另存了一份
`evidence-L1-rust-full.txt`，免得下次拿这个尾部当全量。`--locked` 能过，说明 `Cargo.lock` 与源码一致。

**② `flutter analyze` 的 10 条 `info` 分布**：`use_build_context_synchronously` 6 条
（`note_detail_page:122`、`notebook_detail_page:349/353/406`、`notes_page:250` 等）、
`prefer_const_constructors` / `prefer_const_literals_to_create_immutables` 4 条
（`app.dart:18`、`notebook_detail_page:161/162/164`、`settings_page:53`）。
都是既有代码的风格提示，不是本轮引入的，也不影响判据。

**③ ABI 校验被跳过，不要在结论里写「ABI 已验」**：`verify.sh` 只认 `dist/` 下的归档，
而本轮 `dist/` 是空的。ABI 唯一的实测是 `build-apk.sh` 第 3 步对
`build/app/outputs/flutter-apk/app-debug.apk` 的校验（arm64-v8a + x86_64 各有
`libnote_ffi.so`，无 armeabi-v7a），那份输出记在 `g1-runs/R05/apk.txt`。

**④ L1/L2 覆盖的是哪份代码**：跑在 `test/g1-device @ c097998` 上，其 `rust/`、`lib/`
与 06:54 那份 APK 同源；`feat/rust-core` 今晚的票改动（`7c0bf9c`、`058133b`）
**不在覆盖范围内** —— 它没合并进测试分支。


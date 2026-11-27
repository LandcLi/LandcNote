# R05 窗口内执行清单（进窗口即可照抄，约 1 分钟）

- 状态：**WAITING_WINDOW** —— 窗口外能做的都做完了，等甲方宣布窗口。
- 窗口内**只有这一件事**：验 V03。其余 16 条不重跑（判据见 `BASELINE.md` 第 1 节）。
- 窗口内**不出包、不改代码**（`g1-runs/R04/DEVICE-WINDOW.md` 第 4 条）。

前置已就绪（无需在窗口里再做）：

| 项 | 值 |
|---|---|
| APK | `build/app/outputs/flutter-apk/app-debug.apk` |
| sha256 | `96214e3d7b19947500c36cc6db8571b83c2d6b1fb54c4b3908481546b10cdb93` |
| 大小 | 155,501,837 B |
| ABI 校验 | 通过（arm64-v8a + x86_64，无 v7a） |
| 单元测试 | `cargo test --workspace` 72 passed（`evidence/precheck-cargo-test.txt`） |
| CLI 端到端 | 首开建 585 B v2 库；二开 mtime/sha 不变、无 `.bak`（`evidence/precheck-cli-e2e.txt`） |

---

## 0. 接设备（窗口内第一步）

```bash
ADB=/d/java/android/sdk/platform-tools/adb.exe
"$ADB" pair <IP:PORT> <6位码>      # 仅在需要配对时
"$ADB" devices -l
SER=adb-<设备id>-<后缀>._adb-tls-connect._tcp   # 以实际输出为准
```

模拟器 `emulator-5554` 通常会同时在线，**后续每条命令都必须带 `-s "$SER"`**，
否则 `install` 会装到模拟器上（R03 踩过）。
顺手确认手机上「USB 安装」是开的，否则 `INSTALL_FAILED_USER_RESTRICTED`。

## 1. 卸载（硬步骤，不可省）

```bash
"$ADB" -s "$SER" uninstall forever.landc.landcnote
```

真机上此时还留着 R04 的 `files/landc_note.json`（1206 B）。只 `install -r` 的话它在原地，
冷启动后 `ls` 当然看得到 —— 那是**假 PASS**，恰好掩盖本轮唯一要验的东西。

## 2. 卸载后确认目录真的空了（这一条是证据，不是检查）

```bash
"$ADB" -s "$SER" exec-out run-as forever.landc.landcnote ls -l files/ 2>&1
```

预期 `run-as` 直接失败（包不在了 / `No such file or directory`）。
**把这个报错原样存成 `evidence/V03-uninstalled-empty.txt`** —— 没有它就无法排除
「文件是装包前就在的」。若这里还能看到 `landc_note.json`，停下来重来。

## 3. 装包

```bash
"$ADB" -s "$SER" install -r build/app/outputs/flutter-apk/app-debug.apk
"$ADB" -s "$SER" shell dumpsys package forever.landc.landcnote | grep -E "versionName|primaryCpuAbi"
```

输出存 `evidence/V01-install.txt`（含 `Success`）。

## 4. 冷启动（进程没起过才算冷）

```bash
"$ADB" -s "$SER" shell am start -W -n forever.landc.landcnote/.MainActivity
```

确认输出里 `LaunchState: COLD`，记下 `TotalTime`（与 R04 的 1207ms 对比）。
等首屏出现（截图 `evidence/V03-home.png`），**全程不做任何操作** ——
不新建笔记、不建清单、不改设置。

## 5. 取三样证据（缺一不可）

```bash
"$ADB" -s "$SER" exec-out run-as forever.landc.landcnote ls -l files/            # ①
"$ADB" -s "$SER" exec-out run-as forever.landc.landcnote find . -name '*.json'   # ②
"$ADB" -s "$SER" exec-out run-as forever.landc.landcnote cat files/landc_note.json > json/cold-start.json   # ③
```

判据（**四条同时满足**）：

1. `files/` 下有 `landc_note.json`；
2. `find . -name '*.json'` 也找得到（两路都要，不只信 `ls`）；
3. 内容是 v2 库：`schema_version: 2`、`notebooks` 有 `default`、`task_lists` 有 `default`，
   大小 500–700 B 量级；
4. 全程没做过写操作。

顺手记录（不影响 PASS/FAIL，但要写）：

- 有没有 `landc_note.json.bak` —— 有就说明启动路径写了不止一次，要查是不是 open 被调两次；
- `TotalTime` 与 1207ms 的对比，明显变慢说明落盘拖了启动。

## 6. 对偶（可选，几秒，能防「每次启动都写一次」）

```bash
"$ADB" -s "$SER" shell am force-stop forever.landc.landcnote
"$ADB" -s "$SER" shell am start -W -n forever.landc.landcnote/.MainActivity
"$ADB" -s "$SER" exec-out run-as forever.landc.landcnote ls -l files/
```

预期：文件还在、大小不变、**没有新的 `.bak`**、mtime 不变。
存 `evidence/V03b-second-start.txt`。

## 7. 如果还是 FAIL

不在窗口里改代码、不重出包。当场抓：

```bash
"$ADB" -s "$SER" logcat -d | grep -iE "landc|core_note|panick|frb|Permission denied|ENOENT" | tail -50
```

存 `evidence/V03-fail-logcat.txt`，`state.yaml` 记 `status: FAIL`，下个窗口再验。

---

## 8. 收尾（窗口内不做，出来再做）

`result.yaml` 写 `j1_composition: "Q1 = R04 的 V01/V02/V04–V17（16 条 PASS）+ 本轮 V03 = 17/17"`，
然后 commit + push。`self_verdict` 按实测填 `G1_PASS` 或 `G1_NOT_CLOSED`。

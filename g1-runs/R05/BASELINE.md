# R05 派工单（窗口最小化）

- 上一轮：R03 第一段 ACCEPTED；R04 两段 ACCEPTED（真机 16 PASS / 1 FAIL）
- 裁决：`g1-runs/R04/VERDICT.md` —— **不认可「首写落盘」等价，N7 必须修**，理由见该文档第 3 节
- 本轮基线：`feat/rust-core @ ff31445`（测试分支上为 `291cb65` 的合并提交）
- 写这份说明的时间：2026-11-27

## 1. 本轮只有一件事

**验 V03：冷启动后应用私有目录里有库文件。**

N7 已经修完，改在 `rust/core-note/src/persist.rs` 的 bootstrap 分支：文件不存在时，
bootstrap 之后立刻 `save` 一次。只改了这一处。

所以窗口内只需要：装包 → 冷启动 → `ls files/` → 取证据 → 推。**约 1 分钟。**

**其余 16 条不要重跑。** 这是 `DEVICE-WINDOW.md` 第 2 条的直接执行，不是我省事：
它们验的是同一份 core 的其它行为，本轮唯一改动是「首次 open 是否落盘」，
碰不到加载、级别限制、互操作、时区那一堆。

## 2. 关键：必须卸载重装，否则是假 PASS

真机上现在**已经有** `files/landc_note.json` 了 —— R04 做完 V04 之后留下的（1206 B）。

只 `adb install -r` 的话，这个文件还在原地。冷启动后 `ls files/` 当然能看到它，
你会得到一个**假 PASS**，而且它恰好掩盖了本轮唯一要验的东西：
**新装的包自己会不会建库**。

所以顺序必须是：

```bash
# 1. 先清干净（二选一，建议用 uninstall，顺便验一遍全新安装路径）
adb -s <serial> uninstall forever.landc.landcnote

# 2. 装新包
adb -s <serial> install -r build/app/outputs/flutter-apk/app-debug.apk

# 3. 确认数据目录真的空了（这一步不能省）
adb -s <serial> exec-out run-as forever.landc.landcnote ls -l files/ 2>&1
#   → 预期：No such file or directory（files/ 目录本身都还没建）
#   注意：uninstall 之后 run-as 可能直接失败，报错就是"干净"的表现，
#   把这个报错原样存成 evidence，它本身就是证据。

# 4. 冷启动（从桌面图标点，或 am start；只要进程没起过就是冷启动）
```

如果第 3 步还能看到 `landc_note.json`，说明没真的卸载干净，**停下来重来**，不要往下走。

## 3. 判据

冷启动、首屏出现之后取：

```bash
adb -s <serial> exec-out run-as forever.landc.landcnote ls -l files/
adb -s <serial> exec-out run-as forever.landc.landcnote find . -name '*.json'
adb -s <serial> exec-out run-as forever.landc.landcnote cat files/landc_note.json
```

**必须同时满足：**

1. `files/` 下存在 `landc_note.json`（这是 V03 的核心判据）。
2. `find . -name '*.json'` 能找到它（不要只信 `ls`，两路都要）。
3. 内容是可解析的 v2 库：`schema_version: 2`、`notebooks` 里有 `default`、
   `task_lists` 里有 `default`。大小应在 500–700 B 量级（纯 bootstrap 库，
   比 R04 那份 1206 B 小，因为那份带着建过的笔记和任务）。
4. **全程没有做过任何写操作**（没新建笔记、没建清单、没改设置）。

**额外观察（不是判据，但请记录）：**

- 如果同时出现 `landc_note.json.bak`，说明启动路径写了不止一次。`write_atomic`
  在文件不存在时不会造备份，所以出现 `.bak` 就意味着发生了两次写 ——
  记录下来，说明是 open 被调了两次还是别的原因。**不影响 PASS/FAIL**，但我要知道。
- 冷启动耗时（`am start -W` 的 TotalTime）与 R04 的 1207ms 对比，
  如果明显变慢说明落盘拖了启动。几毫秒的写不至于，但看一眼。

## 4. 顺手可以做的（可选，不占多少时间）

如果窗口有余量，且**不改代码、不重出包**，可以补一条：

```bash
# 杀掉进程再冷启动一次，确认第二次启动不会重写（不该出现新的 .bak、mtime 不变）
adb -s <serial> shell am force-stop forever.landc.landcnote
adb -s <serial> shell am start -W -n forever.landc.landcnote/.MainActivity
adb -s <serial> exec-out run-as forever.landc.landcnote ls -l files/
```

预期：文件还在、大小不变、**没有新的 `.bak`**、mtime 不变。
这能证明修复没有变成「每次启动都写一次」——那会在文件已存在时也动盘，
是修这条时最容易犯的错（我在测试里专门写了
`open_existing_file_keeps_user_data` 守这一面，但真机上再看一眼更实在）。

不做也不影响本轮通过。

## 5. 交付

交付到 `g1-runs/R05/`，**不要覆盖 R04/**。

最小的 `result.yaml` 骨架：

```yaml
round: R05
commit: "ff31445"
worktree: "<你拉到的 sha>"
device:
  model: "REDMI K80 Pro (24122RKC7C / miro)"
  abi: "arm64-v8a"
  is_emulator: false
install_note: "adb uninstall 后 install -r，冷启动前确认 files/ 不存在或为空"
cases:
  V03: { status: PASS|FAIL, evidence: "evidence/V03-cold-start-files.txt + json/..." }
j1_composition: "Q1 = R04 的 V01/V02/V04–V17（16 条 PASS）+ 本轮 V03 = 17/17"
self_verdict: "G1_PASS 或 G1_NOT_CLOSED"
```

**`j1_composition` 那一行别省。** Q1 是 17 条用例的集合，R04 交了 16 条，
本轮补第 17 条。G1 能不能判 PASS，取决于「16 + 1 = 17」这个合并关系清楚不清楚，
不是取决于本轮这一条本身。

证据里要有：`ls -l files/` 的原样输出、`cat` 出来的文件头、
以及第 2 节第 3 步「卸载后目录是空的」那条输出。三份缺一不可 ——
没有第三份，就无法排除「文件是装包前就在的」。

## 6. 如果 V03 还是 FAIL

别在窗口里改代码、别重出包（`DEVICE-WINDOW.md` 第 4 条）。当场记录：

- `ls` 的完整输出
- `logcat` 里这段（App 启动前后的 core 相关报错）：
  ```bash
  adb -s <serial> logcat -d | grep -iE "landc|core_note|panick|frb|Permission denied|ENOENT" | tail -50
  ```
- 当时是不是真的冷启动（`am start -W` 的 LaunchState 应是 `COLD`）

然后 `state.yaml` 写 `BLOCKED`，推上来，我在窗口外查。**下一次窗口再验。**

## 7. 不要做的事

- 不要为了凑 17/17 去重跑别的用例 —— 重跑不会让结论更可信，只会吃掉窗口。
- 不要用模拟器结果顶真机（V03 这条的应用私有目录路径在模拟器上行为一致，
  但 `run-as` 在 debug 包上才可用，别把两者混着交）。
- 不要改 `G1-VERIFICATION.md` 的判据文本。要改也得先跟我说 —— 判据是我这边的文件。

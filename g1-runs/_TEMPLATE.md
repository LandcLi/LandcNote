# 三个文件的填空模板

复制到 `g1-runs/R<NN>/` 下再填。格式不要改——`result.yaml` 是甲方机器解析的。

---

## 1. `state.yaml`

```yaml
state: RUNNING          # WAITING_FOR_TASK | RUNNING | BLOCKED | DONE
updated: "2026-11-27T10:00:00+08:00"
progress: "开始"
```

---

## 2. `result.yaml`

`status` 只能是 `PASS` / `FAIL` / `NOT_RUN` / `BLOCKED`。
一条都不能省，V01–V17 全列出来。`FAIL` 写期望 vs 实际，`NOT_RUN` 写原因。

```yaml
round: R01
commit: "0000000000000000000000000000000000000000"
apk_sha256: "0000000000000000000000000000000000000000000000000000000000000000"
built_at: "2026-11-27T10:00:00+08:00"

device:
  model: ""
  android: ""
  abi: "arm64-v8a"
  serial: ""
  fingerprint: ""
  is_emulator: false

env:
  flutter: ""
  dart: ""
  rustc: ""
  ndk: ""

cases:
  V01: { status: NOT_RUN, evidence: "", note: "" }
  V02: { status: NOT_RUN, evidence: "", note: "" }
  V03: { status: NOT_RUN, evidence: "", note: "" }
  V04: { status: NOT_RUN, evidence: "", note: "" }
  V05: { status: NOT_RUN, evidence: "", note: "" }
  V06: { status: NOT_RUN, evidence: "", note: "" }
  V07: { status: NOT_RUN, evidence: "", note: "" }
  V08: { status: NOT_RUN, evidence: "", note: "" }
  V09: { status: NOT_RUN, evidence: "", note: "" }
  V10: { status: NOT_RUN, evidence: "", note: "" }
  V11: { status: NOT_RUN, evidence: "", note: "" }
  V12: { status: NOT_RUN, evidence: "", note: "" }
  V13: { status: NOT_RUN, evidence: "", note: "" }
  V14: { status: NOT_RUN, evidence: "", note: "" }
  V15: { status: NOT_RUN, evidence: "", note: "" }
  V16: { status: NOT_RUN, evidence: "", note: "" }
  V17: { status: NOT_RUN, evidence: "", note: "" }

summary:
  pass: 0
  fail: 0
  not_run: 17
  blocked: 0

self_verdict: G1_FAIL   # G1_PASS / G1_FAIL，自评而已，裁决权在甲方
```

---

## 3. `RESULT.md`

```markdown
# G1 验证结果 · R01

- 提交：`<SHA>`
- 设备：<型号> / Android <版本> / <ABI> / serial <xxx>
- 真机确认：`ro.kernel.qemu` = `<空或 0>`
- APK：sha256 `<前 16 位>…`，128 MB，ABI = arm64-v8a + x86_64
- 结果：**PASS 15 / FAIL 1 / NOT_RUN 1**

## 三条硬判据

| 判据 | 结论 | 证据 |
|---|---|---|
| J1 启动链路（so 加载 + FFI 初始化 + 建库） | ✅ / ❌ | `evidence/V02-logcat-boot.txt`、`json/00-before.json` |
| J2 规则来自 core（显示 core 原文错误） | ✅ / ❌ | `evidence/V05-reject.txt`、`evidence/V09-reject.txt` |
| J3 双向互操作（手机↔CLI） | ✅ / ❌ | `evidence/V16-*.txt`、`json/16..18` |

## 逐条结果

| ID | 结果 | 说明 |
|---|---|---|
| V01 | PASS | |
| V09 | FAIL | 期望 `参数错误：已达到最大层级限制（4层）`，实际 `<填实际文案>` |
| V15 | NOT_RUN | 无法确定 v1 schema 结构，未构造输入 |

<!-- 每条 FAIL / NOT_RUN 都要在这里有说明，不能只在 yaml 里写 -->

## 未验证的部分

<!-- 明确列出。写清楚比糊过去有价值 -->
- 无

## 给甲方的判断依据

<!-- 如果你觉得某条「过了但可疑」，写在这里。比如：文案一致但实现可能是巧合 -->
```

---

## 4. `QUESTION.md`（卡住时用）

````markdown
# R01 问题 Q-01

**卡在哪**：V17 推回后 App 启动即崩溃

**报错原文**（整段贴，不要摘）
```
<logcat 片段>
```

**已试过**
1. 重新 force-stop + am start
2. 确认 JSON 是合法 JSON（`python -m json.tool` 通过）
3. ...

**可选方向**
- A：可能是文件权限问题，`run-as ... chmod 600` 再试
- B：可能是合并逻辑拒绝，需要甲方看 `last_merge_report`
- C：其他

**需要甲方回答什么**：B 是否可能？若是，v1/v2 哪个字段容易触发？
````

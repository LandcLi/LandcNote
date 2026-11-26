# g1-runs · 真机验证的交换区

这个目录是**甲乙双方唯一的通信通道**，通过 git 交换。规则见仓库根目录的
[`G1-VERIFICATION.md`](../G1-VERIFICATION.md) 第 8 节，这里只放模板。

## 谁可以写哪里

| 路径 | 乙方（测试方） | 甲方（裁决方） |
|---|---|---|
| `g1-runs/R*/state.yaml` | ✅ 写 | 👀 读 |
| `g1-runs/R*/RESULT.md` | ✅ 写 | 👀 读 |
| `g1-runs/R*/result.yaml` | ✅ 写 | 👀 读 |
| `g1-runs/R*/device.txt` `env.txt` `apk.txt` | ✅ 写 | 👀 读 |
| `g1-runs/R*/evidence/` `json/` | ✅ 写 | 👀 读 |
| `g1-runs/R*/QUESTION.md` | ✅ 写 | 👀 读 |
| `g1-runs/R*/ANSWER.md` | 👀 读 | ✅ 写 |
| `g1-runs/R*/VERDICT.md` | 👀 读 | ✅ 写 |

除 `g1-runs/**` 以外，乙方不得修改仓库任何文件。

## 目录约定

```
g1-runs/
  R01/                  ← 第一轮
    state.yaml
    RESULT.md
    result.yaml
    device.txt
    env.txt
    apk.txt
    evidence/
    json/
  R02/                  ← REWORK 后的增量轮，不要覆盖 R01
  _TEMPLATE.md          ← 三个文件的填空模板
```

## 轮次生命周期

```
乙方 push test(g1): R01 ...
        ↓
甲方 fetch，读 result.yaml
        ↓
甲方写 VERDICT.md：
   ACCEPTED → G1 关闭，收工
   REWORK   → 按 Q1/Q2... 列缺口
        ↓
乙方在 R02 增量重跑失败项 + 回归，push test(g1): R02 ...
```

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

## 自动化脚本：tooling/g1.sh

`bash tooling/g1.sh --out g1-runs/R06` 会把 V00/V01/V02/V03/V14/V16/V17 的六步跑完，
产物直接落在这个目录里：

```
R06/
  apk.txt                  # sha256 / 大小 / 构建时间
  device.txt               # 型号 / Android / ABI / 序列号
  logcat-boot.txt          # 启动日志（按 pid 过滤过）
  evidence-V*.txt          # 各条命令的原始输出
  json/00-before.json …    # 每一步拉回来的库
  result.json              # 机器产物：每条断言的 PASS/FAIL/MANUAL/NOT_RUN + 原始值
  VERDICT.md               # 人写的裁决 —— 脚本**不写**这个文件
```

**脚本只给证据，不写裁决。** `result.json` 里的 PASS 不代表 G1 通过，它只代表
「这条断言在这一轮没报错」；`RESULT.md` / `VERDICT.md` 仍要人写。

两个约定值得知道：

- `MANUAL` 是「只有人能判断」（例如 V17 最后那一眼界面），`NOT_RUN` 是「这轮压根没跑到」
  （例如 V16 没读通就不许再写回手机）。两者都不算通过，区别是前者看一眼睛就能定论。
- 没有 `--manual-ok` 时，只要还有 `MANUAL` 项，脚本就返回 2 而不是 0。
  `--manual-ok` 只清 `MANUAL`，清不掉 `NOT_RUN`。

脚本自己的编排逻辑由 `bash tooling/g1-selftest.sh` 用 adb 替身回归 —— 它证明的只是
「分支走对了、护栏刹住了」，**真机行为不在其中**。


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

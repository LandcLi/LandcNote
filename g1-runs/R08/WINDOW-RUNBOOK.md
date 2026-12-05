# R08-A 真机窗口执行单

> 窗口内只有一件事要做：**装包 → 跑一条命令 → 收结果**。出包、脚本、判据都已就绪，
> 窗口里不写代码、不改脚本。一条命令约 6–7 分钟（模拟器实测 7 分 07 秒）。

## 0. 进窗口前的状态

| 项 | 状态 |
|---|---|
| APK | `build/app/outputs/flutter-apk/app-debug.apk`，sha256 `0bdb8ff7…`，基线 `1f32945` |
| 驱动脚本 | `g1-runs/R08/r08_run.py`，模拟器全流程自测 **4 PASS / 0 FAIL** |
| 交付文档 | `apk.txt` / `device.txt` / `env.txt` / `state.yaml` / `result.yaml` 已写 |
| 真机 | 未连接（正常状态）。等窗口 |

## 1. 窗口内步骤

### 1.1 连设备（约 2 分钟）

手机：开发者选项 → 无线调试 → 使用配对码配对设备，拿到 `IP:配对端口` + 6 位码。

```bash
ADB="D:/java/android/sdk/platform-tools/adb.exe"
"$ADB" pair 192.168.x.x:<配对端口> <6位码>          # 只配对一次
"$ADB" connect 192.168.x.x:<连接端口>                # 注意：连接端口 ≠ 配对端口
ADB="$ADB" bash tooling/check-real-device.sh <serial>   # 必须退出 0（arm64 物理机）
```

连接端口取「无线调试」主界面那行「IP 地址和端口」，不要用配对弹窗里的端口。

### 1.2 跑三条判据（约 7 分钟）

```bash
cd /d/LandC/projects/LandcNote
ADB="D:/java/android/sdk/platform-tools/adb.exe" \
  python g1-runs/R08/r08_run.py --serial <serial>
```

脚本自己会做：`install -r -t` → `pm clear`（清上一轮的库）→ 冷启动 →
A1 建到第 4 层文件夹 → A2 建到第 4 层任务 → A3 两个页面的搜索图标取色 → 写 `result.json`。

**不要加 `--allow-emulator`**。加了就等于允许在模拟器上出结论，本轮不允许。

### 1.3 收结果

```bash
python -c "import json;d=json.load(open('g1-runs/R08/result.json',encoding='utf-8'));[print(r['id'],r['status'],r['detail']) for r in d['results']]"
```

然后把窗口内的真机信息补进 `result.yaml` 的 `device:` 段（model/serial/fingerprint 用
`adb shell getprop` 现取），改 `state.yaml` 为 `DONE`，写 `RESULT.md` 逐条。

## 2. 三条判据的通过线（逐字/逐像素，不许改成「意思对就行」）

| ID | 通过条件 | 脚本怎么判 |
|---|---|---|
| A1 | UI 树 `content-desc` 原文 **逐字** `参数错误：已达到最大层级限制（3层）`（18 码点），且落盘 `folders` 里没有名字叫 F4 的 | 字符串 `==` 比长度 + 落盘 json 里找 `name=="F4"` |
| A2 | 原文 **逐字** `参数错误：已达到最大层级限制（4层）`（数字是 4），且落盘 `tasks` 里没有 T4 | 同上 |
| A3 | 结果行图标像素：浅色 `#3F4548`（primary），**不得** muted `#73756F`；两页各一张 | `adb exec-out screencap` raw 取主色，容差 ±6 |

A1/A2 的数字不同**不是笔误**：core 里 `MAX_FOLDER_DEPTH=3`、`MAX_TASK_DEPTH+1=4`。
若两个数字一样、或文案变成「最多支持三层」这类人话 → **BLOCKED 上报，不要改代码**。

## 3. 中途失败怎么办

| 现象 | 说明 | 处理 |
|---|---|---|
| `check-real-device.sh` 非 0 | 设备是模拟器 / ABI 不是 arm64 | 停，把输出贴给甲方 |
| 脚本报「开合 X 三次都看不到 Y」 | 新增子项后 UI 不刷新（真实现象），重试仍失败可能是真 bug | 记 BLOCKED，贴 `evidence/A*-ops.log` |
| A1/A2 文案不一致 | **核心判据失败** | 立刻停，不要重试凑，也不要顺手改代码；把 `evidence/A*-snackbar.xml` 原文贴出来 |
| A3 取到 muted 色 | 说明图标确实没上 primary | FAIL，把 detail 里的 top3 颜色抄进报告 |

## 4. 窗口内禁止

- 不许重出包（包已经好了，重出等于换基线）
- 不许改 `lib/`、`rust/`、`android/`
- 不许把模拟器的结论当真相机结论
- 拿不到设备状态就先收工，写 `WAITING_WINDOW`，不要为了凑结论重启设备或切 USB 模式

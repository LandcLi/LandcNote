# R04 · 真机接入（Q1 放行）

- 签署时间：2026-11-27 22:10（GMT+8）
- 签署人：甲方（本次由验证方按甲方指示在局域网内接入后记录，甲方口头授权「走无线吧」）
- 用途：放行 `g1-runs/R04/` 的 Q1（真机全量 V01–V17）

## 1. 设备

| 项 | 值 |
|---|---|
| 市场名 | REDMI K80 Pro（`ro.product.model` = `24122RKC7C`，`ro.product.device` = `miro`） |
| 厂商 | Xiaomi（`ro.product.manufacturer`） |
| Android | 17（API 37），`CP2A.260605.016`，HyperOS `OS4.0.3.0.XOMCNXM` |
| ABI | `arm64-v8a` |
| serial | `91f3b85f` |
| 指纹 | `Redmi/miro/miro:17/CP2A.260605.016/OS4.0.3.0.XOMCNXM:user/release-keys` |
| `ro.kernel.qemu` | **空**（不是模拟器） |
| `ro.boot.qemu` | **空** |
| `ro.hardware` / `ro.boot.hardware` | `qcom`（高通，非 ranchu/goldfish） |
| 屏幕 | 1080×2400，density 450 |

## 2. 接入方式

**无线调试（Android 11+ 的配对码流程），不是 USB。**

```
adb pair 192.168.0.101:36653 703512     → Successfully paired [guid=adb-91f3b85f-wo5M55]
# 配对后 adb 通过 mDNS 自动连上，serial = adb-91f3b85f-wo5M55._adb-tls-connect._tcp
# 设备端连接端口 192.168.0.101:44227
```

说明：本轮全部 adb 命令都带 `-s adb-91f3b85f-wo5M55._adb-tls-connect._tcp`（或 `ANDROID_SERIAL`），
模拟器 `emulator-5554` 全程在线但**不参与 Q1**；R04 第一段（Q4/Q5/Q6）的模拟器证据保持不变。

## 3. 资格判定

```
bash tooling/check-real-device.sh adb-91f3b85f-wo5M55._adb-tls-connect._tcp
   ro.kernel.qemu           = <空>
   ro.product.cpu.abi       = arm64-v8a
   ro.build.characteristics = nosdcard
   ro.hardware              = qcom
   => 合格：arm64 物理设备，可用于 Q1。
退出码 = 0
```

**Q1 放行条件成立。**

## 4. 已知的本机侧约束（不影响判据，但会影响证据采集手法）

真机是 `user` 版，`adb root` 不可用。R01/R02 在模拟器上用 `su 0 cat` 读
`/data/data/forever.landc.landcnote/files/landc_note.json` 的那条路走不通。

替代手法（debug 包 debuggable，不需要 root）：

```bash
adb -s <serial> exec-out run-as forever.landc.landcnote cat files/landc_note.json
```

已在模拟器上预演通过（读到 4001 字节、`schema_version=2`、5 条任务齐全），
真机沿用同一条命令。V15 的夹具推入同样走 `run-as ... sh -c 'cat > files/landc_note.json'`。

## 5. 拍板

- Q1：**可跑**，按 G1-VERIFICATION 第 6 节 V01–V17 全量执行
- 第二段交付仍写回 `g1-runs/R04/`（同一轮），证据放 `evidence/q1/`、`json/q1/` 子目录，
  与第一段的模拟器证据分开，不覆盖
- `self_verdict`：等 Q1 跑完后按实际结果写

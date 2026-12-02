"""UI-REFRESH 移动端实测：本地模拟器 + adb，只允许 emulator serial。"""
from __future__ import annotations

import json
import sys
import time
from pathlib import Path

from adb_ui import OUT, PKG, adb, all_text, center, dump, nodes, shot, tap_desc, tap_text, tap_xy, wait_for_text

RESULTS = []
APK = str(Path(__file__).resolve().parent.parent / "build/app/outputs/flutter-apk/app-debug.apk")


def record(cid, status, detail, evidence=""):
    RESULTS.append({"id": cid, "status": status, "detail": detail, "evidence": evidence})
    print(f"[{status}] {cid} :: {detail}", flush=True)


def clickable_region(xmin, xmax, ymin, ymax, desc_contains=None):
    hits = []
    for n in nodes():
        if not n["clickable"] or not n["enabled"]:
            continue
        if not n["bounds"]:
            continue
        x, y = center(n["bounds"])
        if not (xmin <= x <= xmax and ymin <= y <= ymax):
            continue
        if desc_contains and desc_contains not in (n["desc"] + n["text"]):
            continue
        hits.append((x, y, n))
    return hits


def tap_region(xmin, xmax, ymin, ymax, desc_contains=None):
    hits = clickable_region(xmin, xmax, ymin, ymax, desc_contains)
    if not hits:
        return False
    x, y, _ = hits[0]
    tap_xy(x, y)
    return True


def open_new_task_page():
    # 右上角 “+” IconButton：无 content-desc，按可点击区域取最右一个
    hits = clickable_region(880, 1080, 100, 260)
    if not hits:
        return False
    x, y, _ = hits[-1]
    tap_xy(x, y)
    time.sleep(0.6)
    return wait_for_text("新建任务", 8)


def type_title(title):
    # 先点标题输入框（提示文字在 content-desc 里）
    if not tap_desc("任务标题"):
        # 兜底：点击上部非顶栏的 EditText
        hits = [n for n in nodes() if "EditText" in n["cls"] and n["bounds"]]
        if not hits:
            return False
        x, y = center(hits[0]["bounds"])
        tap_xy(x, y)
    adb("shell", "input", "text", title)
    time.sleep(0.3)
    return True


def save_task():
    # 右上角保存 IconButton：仅在有改动时可点，取最右可点击节点
    hits = clickable_region(880, 1080, 100, 260)
    if not hits:
        return False
    x, y, _ = hits[-1]
    tap_xy(x, y, pause=0.8)
    return True


def create_task(title, parent=False):
    if parent:
        # 任务行尾 PopupMenuButton（三个点），取列表中最后一个可点击且靠右的节点
        hits = clickable_region(820, 1060, 240, 2200)
        if not hits:
            return False, "no-menu-button"
        x, y, _ = hits[-1]
        tap_xy(x, y)
        time.sleep(0.4)
        if not tap_text("添加子任务"):
            return False, "no-add-subtask-item"
        time.sleep(0.6)
    if not open_new_task_page() and "新建任务" not in all_text():
        return False, "no-new-task-page"
    if not type_title(title):
        return False, "no-title-field"
    save_task()
    return True, "ok"


def main():
    # 只碰模拟器，绝不碰真机
    devices = adb("devices", check=False).decode("utf-8", "replace")
    serial = "emulator-5554"
    if serial not in devices or "device" not in devices:
        print("模拟器未就绪：" + devices)
        return 2
    adb("uninstall", PKG, check=False)
    install = adb("install", "-r", APK, timeout=300).decode("utf-8", "replace")
    record("M-INSTALL", "PASS" if "Success" in install else "FAIL", install.strip()[-200:])
    adb("shell", "am", "start", "-n", f"{PKG}/.MainActivity", timeout=30)
    time.sleep(4)
    if not wait_for_text("笔记", 25):
        record("M-BOOT", "FAIL", "25s 内没看到底部导航「笔记」")
        return 1
    record("M-BOOT", "PASS", "应用启动，底部导航可见")
    shot("mobile-01-notes-light.png")

    # 设置页：核对分区标题与危险色入口存在
    tap_desc("设置")
    time.sleep(0.8)
    settings = all_text()
    record("M-SETTINGS", "PASS" if "清除所有数据" in settings else "FAIL",
           "设置页含「清除所有数据」" if "清除所有数据" in settings else settings[:300])
    shot("mobile-02-settings-light.png")

    # 待办页：创建 4 层任务
    tap_desc("待办")
    time.sleep(1.0)
    shot("mobile-03-todos-light.png")
    titles = ["UI_T1", "UI_T2", "UI_T3", "UI_T4"]
    ok = True
    for i, t in enumerate(titles):
        done, why = create_task(t, parent=(i > 0))
        if not done:
            record(f"M-CREATE-{i+1}", "FAIL", f"创建 {t} 失败：{why}")
            ok = False
            break
        if not wait_for_text(t, 10):
            record(f"M-CREATE-{i+1}", "FAIL", f"保存后界面没出现 {t}")
            ok = False
            break
        record(f"M-CREATE-{i+1}", "PASS", f"第 {i+1} 层任务 {t} 已出现")
    shot("mobile-04-todos-tree.png")

    if ok:
        # 第 4 层仍给「添加子任务」入口（不预判）
        hits = clickable_region(820, 1060, 240, 2200)
        if hits:
            x, y, _ = hits[-1]
            tap_xy(x, y)
            time.sleep(0.4)
            menu = all_text()
            entry = "添加子任务" in menu
            record("M-ENTRY-NOT-PREJUDGED", "PASS" if entry else "FAIL",
                   "第 4 层任务仍可见「添加子任务」" if entry else menu[-300:])
            if not tap_text("添加子任务"):
                record("M-ENTRY-TAPPABLE", "FAIL", "菜单项点不到")
                ok = False
            else:
                time.sleep(0.6)
                type_title("UI_T5")
                save_task()
                # SnackBar 很快消失：立即高频 dump
                found = wait_for_text("已达到最大层级限制", 6)
                txt = all_text()
                raw = next((line for line in txt.splitlines() if "已达到最大层级限制" in line), txt[-300:])
                record("M-ERROR-RAW", "PASS" if "参数错误：已达到最大层级限制（4层）" in txt else "FAIL", raw)
                shot("mobile-05-error-toast.png")
        else:
            record("M-ENTRY-NOT-PREJUDGED", "FAIL", "第 4 层找不到可点的菜单按钮")

    # 深色模式：系统 night=yes，逐页截图
    adb("shell", "cmd", "uimode", "night", "yes")
    time.sleep(1.0)
    tap_desc("笔记")
    time.sleep(0.8)
    shot("mobile-06-notes-dark.png")
    tap_desc("待办")
    time.sleep(0.8)
    shot("mobile-07-todos-dark.png")
    dark_text = all_text()
    record("M-DARK-THEME", "PASS" if "UI_T1" in dark_text else "FAIL", "深色模式下待办内容仍可见")
    adb("shell", "cmd", "uimode", "night", "no")

    # 重启持久化
    adb("shell", "am", "force-stop", PKG)
    time.sleep(1)
    adb("shell", "am", "start", "-n", f"{PKG}/.MainActivity")
    time.sleep(4)
    if wait_for_text("UI_T1", 12):
        record("M-RESTART-PERSIST", "PASS", "重启后仍看到 UI_T1")
    else:
        record("M-RESTART-PERSIST", "FAIL", "重启后 UI_T1 消失")
    shot("mobile-08-restart.png")

    (OUT / "mobile-results.json").write_text(
        json.dumps({"apk": APK, "results": RESULTS}, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    bad = [r for r in RESULTS if r["status"] == "FAIL"]
    print(f"\n移动端：{len(RESULTS)-len(bad)} PASS / {len(bad)} FAIL")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
